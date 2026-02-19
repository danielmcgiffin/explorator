use crate::AppState;
use crate::config::{AppConfig, Signal};
use crate::models::SourceDocument;
use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SignalMatch {
    id: String,
    confidence: f64,
    evidence_snippet: String,
}

#[derive(Debug, Clone)]
struct ClassifiedLead {
    track: String,
    signals_matched: Vec<SignalMatch>,
    pain_tags: Vec<String>,
    company_name: Option<String>,
    person_name: Option<String>,
    person_role: Option<String>,
    contact_url: Option<String>,
    employee_est: Option<i32>,
    industry_hint: Option<String>,
    location_hint: Option<String>,
    why_now: String,
    score_signal: i32,
    score_fit: i32,
    score_reach: i32,
    score_recency: i32,
    signal_date: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct LlmSignal {
    id: String,
    confidence: f64,
    evidence_snippet: String,
}

#[derive(Debug, Deserialize)]
struct LlmScores {
    fit: i32,
    reach: i32,
    recency: i32,
}

#[derive(Debug, Deserialize)]
struct LlmClassification {
    track: String,
    signals_matched: Vec<LlmSignal>,
    pain_tags: Vec<String>,
    company_name: Option<String>,
    person_name: Option<String>,
    person_role: Option<String>,
    contact_url: Option<String>,
    employee_est: Option<i32>,
    industry_hint: Option<String>,
    location_hint: Option<String>,
    why_now: String,
    scores: LlmScores,
    disqualified: bool,
}

#[derive(Debug, Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicContent>,
}

#[derive(Debug, Deserialize)]
struct AnthropicContent {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

pub async fn classify_and_store(state: &AppState, doc: &SourceDocument) -> Result<Option<Uuid>> {
    let existing_lead: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM leads WHERE source_doc_id = $1 LIMIT 1")
            .bind(doc.id)
            .fetch_optional(&state.db)
            .await?;
    if existing_lead.is_some() {
        return Ok(None);
    }

    if !reserve_daily_budget(state).await {
        tracing::warn!(
            cap = state.daily_spend_cap_usd,
            estimated_cost = state.estimated_cost_per_doc_usd,
            source_doc_id = %doc.id,
            "daily classification cap reached; skipping document"
        );
        return Ok(None);
    }

    let classified = match std::env::var("ANTHROPIC_API_KEY") {
        Ok(key) if !key.is_empty() => match classify_with_anthropic(state, doc, &key).await {
            Ok(classification) => classification,
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    source_doc_id = %doc.id,
                    "anthropic classification failed; falling back to heuristic"
                );
                heuristic_classify(doc, &state.config)
            }
        },
        _ => heuristic_classify(doc, &state.config),
    };

    let Some(classified) = classified else {
        return Ok(None);
    };

    let signals_json = serde_json::to_value(&classified.signals_matched)?;

    let lead_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO leads (
            source_doc_id, track, company_name, person_name, person_role, contact_url,
            employee_est, industry_hint, location_hint, signals_matched, pain_tags, why_now,
            score_signal, score_fit, score_reach, score_recency, signal_date
        )
        VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10, $11, $12,
            $13, $14, $15, $16, $17
        )
        RETURNING id
        "#,
    )
    .bind(doc.id)
    .bind(&classified.track)
    .bind(&classified.company_name)
    .bind(&classified.person_name)
    .bind(&classified.person_role)
    .bind(&classified.contact_url)
    .bind(classified.employee_est)
    .bind(&classified.industry_hint)
    .bind(&classified.location_hint)
    .bind(signals_json)
    .bind(&classified.pain_tags)
    .bind(&classified.why_now)
    .bind(classified.score_signal)
    .bind(classified.score_fit)
    .bind(classified.score_reach)
    .bind(classified.score_recency)
    .bind(classified.signal_date)
    .fetch_one(&state.db)
    .await
    .context("failed to insert classified lead")?;

    Ok(Some(lead_id))
}

async fn reserve_daily_budget(state: &AppState) -> bool {
    let mut tracker = state.spend_tracker.lock().await;
    let today = Utc::now().date_naive();
    if tracker.day_utc != today {
        tracker.day_utc = today;
        tracker.spent_usd = 0.0;
    }
    if tracker.spent_usd + state.estimated_cost_per_doc_usd > state.daily_spend_cap_usd {
        return false;
    }
    tracker.spent_usd += state.estimated_cost_per_doc_usd;
    true
}

async fn classify_with_anthropic(
    state: &AppState,
    doc: &SourceDocument,
    api_key: &str,
) -> Result<Option<ClassifiedLead>> {
    let model = std::env::var("ANTHROPIC_MODEL")
        .ok()
        .filter(|raw| !raw.is_empty())
        .unwrap_or_else(|| "claude-3-5-haiku-latest".to_string());
    let system_prompt = build_system_prompt();
    let user_prompt = build_user_prompt(doc, &state.config)?;

    let response = state
        .http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({
            "model": model,
            "max_tokens": 1200,
            "system": system_prompt,
            "messages": [{"role": "user", "content": user_prompt}]
        }))
        .send()
        .await
        .context("failed to call anthropic api")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("anthropic http {}: {}", status, body);
    }

    let parsed: AnthropicResponse = response
        .json()
        .await
        .context("failed to parse anthropic response")?;

    let text_block = parsed
        .content
        .iter()
        .find(|block| block.kind == "text")
        .and_then(|block| block.text.as_deref())
        .ok_or_else(|| anyhow::anyhow!("anthropic response did not include text content"))?;

    let raw_json = extract_json_object(text_block)
        .ok_or_else(|| anyhow::anyhow!("could not locate JSON object in anthropic response"))?;
    let output: LlmClassification =
        serde_json::from_str(&raw_json).context("failed to parse LLM classification JSON")?;

    if output.disqualified {
        return Ok(None);
    }

    let track = match output.track.as_str() {
        "buyer" | "partner" => output.track,
        _ => return Ok(None),
    };

    let signal_lookup = signal_lookup(&state.config.signals.signals);
    let mut matches = Vec::new();
    for matched in output.signals_matched {
        let Some(signal) = signal_lookup.get(matched.id.as_str()) else {
            continue;
        };
        if signal.track != track {
            continue;
        }
        let confidence = clamp_f64(matched.confidence, 0.0, 1.0);
        if confidence <= 0.3 {
            continue;
        }
        matches.push(SignalMatch {
            id: matched.id,
            confidence,
            evidence_snippet: if matched.evidence_snippet.trim().is_empty() {
                summarize_text(&doc.raw_text)
            } else {
                matched.evidence_snippet
            },
        });
    }

    if matches.iter().all(|m| m.confidence <= 0.5) {
        return Ok(None);
    }

    let score_signal = compute_signal_score(&track, &matches, &state.config);
    let pain_tags = if output.pain_tags.is_empty() {
        infer_pain_tags(&track, &matches, &state.config)
    } else {
        dedupe_tags(output.pain_tags)
    };
    let fit = clamp_i32(output.scores.fit, 0, 30);
    let reach = clamp_i32(output.scores.reach, 0, 10);
    let recency = clamp_i32(output.scores.recency, 0, 10);
    let company_name = output.company_name.or_else(|| company_from_url(&doc.url));
    let person_name = output.person_name.or_else(|| doc.author.clone());
    let person_role = output.person_role.or_else(|| infer_role(&doc.raw_text));
    let contact_url = output.contact_url.or_else(|| Some(doc.url.clone()));
    let industry_hint = output
        .industry_hint
        .or_else(|| infer_industry(&track, &doc.raw_text, &state.config));
    let location_hint = output
        .location_hint
        .or_else(|| infer_location(&doc.raw_text));
    let why_now = if output.why_now.trim().is_empty() {
        default_why_now(&track, &matches)
    } else {
        output.why_now
    };

    Ok(Some(ClassifiedLead {
        track,
        signals_matched: matches,
        pain_tags,
        company_name,
        person_name,
        person_role,
        contact_url,
        employee_est: output.employee_est,
        industry_hint,
        location_hint,
        why_now,
        score_signal,
        score_fit: fit,
        score_reach: reach,
        score_recency: recency,
        signal_date: doc.fetched_at.date_naive(),
    }))
}

fn heuristic_classify(doc: &SourceDocument, config: &AppConfig) -> Option<ClassifiedLead> {
    let text_lower = doc.raw_text.to_lowercase();

    #[derive(Debug, Clone)]
    struct Detected<'a> {
        signal: &'a Signal,
        confidence: f64,
        evidence: String,
    }

    let mut detected = Vec::new();
    for signal in &config.signals.signals {
        if signal.track != "buyer" && signal.track != "partner" {
            continue;
        }
        if signal
            .negative_patterns
            .iter()
            .any(|pattern| text_lower.contains(&pattern.to_lowercase()))
        {
            continue;
        }

        let mut hit_count = 0;
        let mut first_pattern = None;
        for pattern in &signal.patterns {
            if text_lower.contains(&pattern.to_lowercase()) {
                hit_count += 1;
                if first_pattern.is_none() {
                    first_pattern = Some(pattern.as_str());
                }
            }
        }

        if hit_count == 0 {
            continue;
        }

        let confidence = (0.55 + ((hit_count - 1) as f64 * 0.1)).min(0.95);
        let evidence = first_pattern
            .map(|pattern| evidence_snippet(&doc.raw_text, pattern))
            .unwrap_or_else(|| summarize_text(&doc.raw_text));
        detected.push(Detected {
            signal,
            confidence,
            evidence,
        });
    }

    if detected.is_empty() {
        return None;
    }

    let buyer_weight: f64 = detected
        .iter()
        .filter(|d| d.signal.track == "buyer")
        .map(|d| d.confidence * f64::from(d.signal.weight))
        .sum();
    let partner_weight: f64 = detected
        .iter()
        .filter(|d| d.signal.track == "partner")
        .map(|d| d.confidence * f64::from(d.signal.weight))
        .sum();

    let track = if buyer_weight >= partner_weight {
        "buyer"
    } else {
        "partner"
    };

    let matched: Vec<SignalMatch> = detected
        .iter()
        .filter(|d| d.signal.track == track)
        .map(|d| SignalMatch {
            id: d.signal.id.clone(),
            confidence: d.confidence,
            evidence_snippet: d.evidence.clone(),
        })
        .collect();

    if matched.iter().all(|m| m.confidence <= 0.5) {
        return None;
    }

    if track == "buyer"
        && contains_any_phrase(
            &text_lower,
            &config
                .icp
                .buyers
                .hard_exclude
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
    {
        return None;
    }

    let score_signal = compute_signal_score(track, &matched, config);
    let score_fit = heuristic_fit_score(track, &text_lower, config, matched.len());
    if score_fit == 0 {
        return None;
    }
    let score_reach = heuristic_reach_score(doc);
    let score_recency = recency_score(doc.fetched_at.date_naive());
    let pain_tags = infer_pain_tags(track, &matched, config);

    Some(ClassifiedLead {
        track: track.to_string(),
        signals_matched: matched.clone(),
        pain_tags,
        company_name: company_from_url(&doc.url),
        person_name: doc.author.clone(),
        person_role: infer_role(&doc.raw_text),
        contact_url: Some(doc.url.clone()),
        employee_est: None,
        industry_hint: infer_industry(track, &doc.raw_text, config),
        location_hint: infer_location(&doc.raw_text),
        why_now: default_why_now(track, &matched),
        score_signal,
        score_fit,
        score_reach,
        score_recency,
        signal_date: doc.fetched_at.date_naive(),
    })
}

fn build_system_prompt() -> &'static str {
    "You are a conservative B2B lead classifier. Return strict JSON only, no markdown.
Identify buyer/partner track, matched signals, extracted fields, and scores.
If no strong signal confidence > 0.5, set track to \"none\" and disqualified true."
}

fn build_user_prompt(doc: &SourceDocument, config: &AppConfig) -> Result<String> {
    let taxonomy = serde_json::to_string(&config.signals)?;
    let icp = serde_json::to_string(&config.icp)?;
    Ok(format!(
        r#"Classify the following document.

Signal taxonomy:
{taxonomy}

ICP:
{icp}

Document:
source_type: {source_type}
url: {url}
author: {author}
fetched_at: {fetched_at}
raw_text:
{raw_text}

Return JSON exactly:
{{
  "track": "buyer|partner|none",
  "signals_matched": [{{"id":"signal_id","confidence":0.0,"evidence_snippet":"text"}}],
  "pain_tags": ["tag"],
  "company_name": "string|null",
  "person_name": "string|null",
  "person_role": "string|null",
  "contact_url": "string|null",
  "employee_est": 0,
  "industry_hint": "string|null",
  "location_hint": "string|null",
  "why_now": "text",
  "scores": {{"fit":0,"reach":0,"recency":0}},
  "disqualified": false
}}"#,
        taxonomy = taxonomy,
        icp = icp,
        source_type = doc.source_type,
        url = doc.url,
        author = doc.author.clone().unwrap_or_else(|| "null".to_string()),
        fetched_at = doc.fetched_at.to_rfc3339(),
        raw_text = doc.raw_text
    ))
}

fn compute_signal_score(track: &str, matches: &[SignalMatch], config: &AppConfig) -> i32 {
    let lookup = signal_lookup(&config.signals.signals);
    let max_weight: f64 = config
        .signals
        .signals
        .iter()
        .filter(|signal| signal.track == track)
        .map(|signal| f64::from(signal.weight))
        .sum();
    if max_weight <= 0.0 {
        return 0;
    }

    let raw: f64 = matches
        .iter()
        .filter_map(|matched| {
            lookup
                .get(matched.id.as_str())
                .map(|signal| (matched, *signal))
        })
        .filter(|(_, signal)| signal.track == track)
        .map(|(matched, signal)| clamp_f64(matched.confidence, 0.0, 1.0) * f64::from(signal.weight))
        .sum();

    clamp_i32(((raw / max_weight) * 50.0).round() as i32, 0, 50)
}

fn heuristic_fit_score(
    track: &str,
    text_lower: &str,
    config: &AppConfig,
    signal_count: usize,
) -> i32 {
    let mut score = 8;
    if track == "buyer" {
        let titles: Vec<&str> = config
            .icp
            .buyers
            .buyer_titles
            .iter()
            .map(String::as_str)
            .collect();
        if contains_any_phrase(text_lower, &titles) {
            score += 10;
        }
        let industries: Vec<&str> = config
            .icp
            .buyers
            .industries
            .iter()
            .map(String::as_str)
            .collect();
        if contains_any_phrase(text_lower, &industries) {
            score += 8;
        }
    } else {
        let partner_types: Vec<&str> = config
            .icp
            .partners
            .types
            .iter()
            .map(String::as_str)
            .collect();
        if contains_any_phrase(text_lower, &partner_types) {
            score += 10;
        }
        let proof: Vec<&str> = config
            .icp
            .partners
            .proof_of_work_patterns
            .iter()
            .map(String::as_str)
            .collect();
        if contains_any_phrase(text_lower, &proof) {
            score += 6;
        }
        let pains: Vec<&str> = config
            .icp
            .partners
            .their_pains
            .iter()
            .map(String::as_str)
            .collect();
        if contains_any_phrase(text_lower, &pains) {
            score += 4;
        }
    }

    if signal_count >= 2 {
        score += 4;
    }

    if text_lower.contains("employee") || text_lower.contains("team") {
        score += 2;
    }

    clamp_i32(score, 0, 30)
}

fn heuristic_reach_score(doc: &SourceDocument) -> i32 {
    if doc.url.contains("linkedin.com") {
        return 9;
    }
    if doc.author.is_some() {
        return 7;
    }
    if doc.url.starts_with("http://") || doc.url.starts_with("https://") {
        return 5;
    }
    2
}

fn recency_score(signal_date: NaiveDate) -> i32 {
    let now = Utc::now().date_naive();
    let age_days = (now.num_days_from_ce() - signal_date.num_days_from_ce()).max(0);
    match age_days {
        0..=7 => 10,
        8..=14 => 7,
        15..=30 => 4,
        _ => 1,
    }
}

fn infer_pain_tags(track: &str, matches: &[SignalMatch], config: &AppConfig) -> Vec<String> {
    let lookup = signal_lookup(&config.signals.signals);
    let mut tags = Vec::new();
    for matched in matches {
        let Some(signal) = lookup.get(matched.id.as_str()) else {
            continue;
        };
        match signal.id.as_str() {
            "founder_bottleneck" => {
                tags.push("shadow-ops".to_string());
                tags.push("delegation-trap".to_string());
            }
            "doc_graveyard" => tags.push("doc-graveyard".to_string()),
            "tribal_knowledge" | "key_person_departure" => tags.push("heroic-ops".to_string()),
            "frankenstein_systems" => tags.push("frankenstein-systems".to_string()),
            "onboarding_black_hole" => tags.push("onboarding-black-hole".to_string()),
            "coordination_tax" => tags.push("coordination-tax".to_string()),
            "scaling_wall" => tags.push("scaling-wall".to_string()),
            "tool_seeking_partner" => tags.push("tool-gap".to_string()),
            "scaling_delivery" | "multi_client_chaos" | "playbook_delivery" => {
                tags.push("delivery-scaling".to_string())
            }
            "productizing_offer" => tags.push("productizing".to_string()),
            _ => {}
        }
        if track == "partner" && signal.group == "delivery" {
            tags.push("delivery-scaling".to_string());
        }
    }
    dedupe_tags(tags)
}

fn infer_industry(track: &str, text: &str, config: &AppConfig) -> Option<String> {
    let text_lower = text.to_lowercase();
    if track == "buyer" {
        for industry in &config.icp.buyers.industries {
            if contains_any_phrase(&text_lower, &[industry.as_str()]) {
                return Some(industry.clone());
            }
        }
    }
    None
}

fn infer_location(text: &str) -> Option<String> {
    let text_lower = text.to_lowercase();
    if text_lower.contains("united states")
        || text_lower.contains(" usa ")
        || text_lower.ends_with(" usa")
    {
        return Some("US".to_string());
    }
    if text_lower.contains("canada") {
        return Some("Canada".to_string());
    }
    None
}

fn infer_role(text: &str) -> Option<String> {
    let text_lower = text.to_lowercase();
    let roles = [
        ("fractional coo", "Fractional COO"),
        ("eos implementer", "EOS Implementer"),
        ("ops manager", "Ops Manager"),
        ("coo", "COO"),
        ("founder", "Founder"),
        ("owner", "Owner"),
        ("consultant", "Consultant"),
    ];
    for (needle, role) in roles {
        if text_lower.contains(needle) {
            return Some(role.to_string());
        }
    }
    None
}

fn default_why_now(track: &str, matches: &[SignalMatch]) -> String {
    let top = matches.first().map(|m| m.id.as_str()).unwrap_or("signal");
    format!(
        "{} signal '{}' matched with strong confidence from recent source evidence.",
        if track == "buyer" { "Buyer" } else { "Partner" },
        top
    )
}

fn evidence_snippet(text: &str, pattern: &str) -> String {
    let text_lower = text.to_lowercase();
    let pattern_lower = pattern.to_lowercase();
    if let Some(index) = text_lower.find(&pattern_lower) {
        let start = index.saturating_sub(60);
        let end = (index + pattern_lower.len() + 60).min(text.len());
        return text[start..end].trim().to_string();
    }
    summarize_text(text)
}

fn summarize_text(text: &str) -> String {
    text.split_whitespace()
        .take(24)
        .collect::<Vec<_>>()
        .join(" ")
}

fn company_from_url(url: &str) -> Option<String> {
    let no_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = no_scheme.split('/').next().unwrap_or(no_scheme);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let name = host.split('.').next().unwrap_or(host);
    if name.is_empty() {
        return None;
    }
    let mut chars = name.chars();
    let first = chars.next()?;
    Some(format!("{}{}", first.to_ascii_uppercase(), chars.as_str()))
}

fn contains_any_phrase(text_lower: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let phrase_lower = phrase.to_lowercase();
        if text_lower.contains(&phrase_lower) {
            return true;
        }
        phrase_lower
            .split(&['/', ',', '(', ')'][..])
            .map(str::trim)
            .filter(|token| token.len() >= 4)
            .any(|token| text_lower.contains(token))
    })
}

fn extract_json_object(raw: &str) -> Option<String> {
    let without_fence = raw
        .replace("```json", "")
        .replace("```JSON", "")
        .replace("```", "");
    let start = without_fence.find('{')?;
    let end = without_fence.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(without_fence[start..=end].to_string())
}

fn dedupe_tags(tags: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for tag in tags {
        if seen.insert(tag.clone()) {
            out.push(tag);
        }
    }
    out
}

fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

fn clamp_f64(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

fn signal_lookup(signals: &[Signal]) -> HashMap<&str, &Signal> {
    signals
        .iter()
        .map(|signal| (signal.id.as_str(), signal))
        .collect()
}
