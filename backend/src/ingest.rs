use crate::AppState;
use crate::classify;
use crate::models::SourceDocument;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct SourceRunSummary {
    pub attempted: usize,
    pub inserted_documents: usize,
    pub inserted_leads: usize,
    pub skipped_duplicates: usize,
    pub failures: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct IngestSummary {
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub inserted_documents: usize,
    pub inserted_leads: usize,
    pub skipped_duplicates: usize,
    pub source: HashMap<String, SourceRunSummary>,
}

impl IngestSummary {
    fn new(started_at: DateTime<Utc>) -> Self {
        Self {
            started_at,
            completed_at: started_at,
            inserted_documents: 0,
            inserted_leads: 0,
            skipped_duplicates: 0,
            source: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SourceHealthMetrics {
    pub attempts_total: usize,
    pub inserted_documents_total: usize,
    pub inserted_leads_total: usize,
    pub skipped_duplicates_total: usize,
    pub failures_total: usize,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub last_success_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default)]
pub struct IngestHealthState {
    pub runs_total: usize,
    pub last_run_started_at: Option<DateTime<Utc>>,
    pub last_run_completed_at: Option<DateTime<Utc>>,
    pub last_run_error: Option<String>,
    pub sources: HashMap<String, SourceHealthMetrics>,
}

impl IngestHealthState {
    pub fn apply_summary(&mut self, summary: &IngestSummary) {
        self.runs_total += 1;
        self.last_run_started_at = Some(summary.started_at);
        self.last_run_completed_at = Some(summary.completed_at);
        self.last_run_error = None;

        for (source_name, source_summary) in &summary.source {
            let entry = self.sources.entry(source_name.clone()).or_default();
            entry.attempts_total += source_summary.attempted;
            entry.inserted_documents_total += source_summary.inserted_documents;
            entry.inserted_leads_total += source_summary.inserted_leads;
            entry.skipped_duplicates_total += source_summary.skipped_duplicates;
            entry.failures_total += source_summary.failures;
            entry.last_attempt_at = Some(summary.completed_at);

            if source_summary.failures < source_summary.attempted {
                entry.last_success_at = Some(summary.completed_at);
            }

            if source_summary.failures > 0 {
                entry.last_error = source_summary.last_error.clone();
            } else {
                entry.last_error = None;
            }
        }
    }
}

#[derive(Debug, Serialize)]
pub struct IngestHealthResponse {
    pub runs_total: usize,
    pub last_run_started_at: Option<DateTime<Utc>>,
    pub last_run_completed_at: Option<DateTime<Utc>>,
    pub last_run_error: Option<String>,
    pub sources: Vec<SourceHealthResponse>,
}

#[derive(Debug, Serialize)]
pub struct SourceHealthResponse {
    pub source: String,
    pub status: String,
    pub attempts_total: usize,
    pub inserted_documents_total: usize,
    pub inserted_leads_total: usize,
    pub skipped_duplicates_total: usize,
    pub failures_total: usize,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub last_success_at: Option<DateTime<Utc>>,
}

pub fn health_snapshot(health: &IngestHealthState) -> IngestHealthResponse {
    let mut sources = health
        .sources
        .iter()
        .map(|(source_name, metrics)| SourceHealthResponse {
            source: source_name.clone(),
            status: source_status(metrics).to_string(),
            attempts_total: metrics.attempts_total,
            inserted_documents_total: metrics.inserted_documents_total,
            inserted_leads_total: metrics.inserted_leads_total,
            skipped_duplicates_total: metrics.skipped_duplicates_total,
            failures_total: metrics.failures_total,
            last_error: metrics.last_error.clone(),
            last_attempt_at: metrics.last_attempt_at,
            last_success_at: metrics.last_success_at,
        })
        .collect::<Vec<_>>();
    sources.sort_by(|a, b| a.source.cmp(&b.source));

    IngestHealthResponse {
        runs_total: health.runs_total,
        last_run_started_at: health.last_run_started_at,
        last_run_completed_at: health.last_run_completed_at,
        last_run_error: health.last_run_error.clone(),
        sources,
    }
}

fn source_status(metrics: &SourceHealthMetrics) -> &'static str {
    if metrics.last_attempt_at.is_none() {
        return "down";
    }
    if metrics.failures_total == 0 {
        return "healthy";
    }
    if let Some(last_success) = metrics.last_success_at {
        let age_hours = (Utc::now() - last_success).num_hours();
        if age_hours <= 24 {
            return "degraded";
        }
    }
    "down"
}

struct SeedDocument {
    source_type: &'static str,
    url: &'static str,
    author: Option<&'static str>,
    raw_text: &'static str,
}

const SEED_DOCUMENTS: &[SeedDocument] = &[
    SeedDocument {
        source_type: "reddit",
        url: "https://www.reddit.com/r/smallbusiness/comments/explorator_founder_bottleneck/",
        author: Some("Mike Owner"),
        raw_text: "Everything runs through me and I can't delegate. We doubled to 24 employees this year and quality drops every time we grow.",
    },
    SeedDocument {
        source_type: "linkedin",
        url: "https://www.linkedin.com/posts/sarahops_fractional-coo-client-onboarding-chaos-activity-1/",
        author: Some("Sarah Ops"),
        raw_text: "Fractional COO here. Client onboarding chaos across engagements and docs rot after I leave. Looking for a tool I can leave behind.",
    },
    SeedDocument {
        source_type: "blog",
        url: "https://acme-landscaping.example.com/ops-journal/scaling-wall",
        author: Some("Acme Landscaping"),
        raw_text: "Our office manager quit and now everyone does things differently. We cannot take more clients until we document a standard process.",
    },
];

pub async fn run_once(state: Arc<AppState>) -> Result<IngestSummary> {
    let started_at = Utc::now();
    let mut summary = IngestSummary::new(started_at);

    for candidate in SEED_DOCUMENTS {
        process_candidate(state.as_ref(), candidate, &mut summary).await;
    }

    summary.completed_at = Utc::now();

    {
        let mut health = state.ingest_health.lock().await;
        health.apply_summary(&summary);
    }

    tracing::info!(
        started_at = %summary.started_at,
        completed_at = %summary.completed_at,
        inserted_documents = summary.inserted_documents,
        inserted_leads = summary.inserted_leads,
        skipped_duplicates = summary.skipped_duplicates,
        total_sources = summary.source.len(),
        "ingest run finished"
    );
    for (source_name, source_summary) in &summary.source {
        let status = if source_summary.failures == 0 {
            "healthy"
        } else if source_summary.failures < source_summary.attempted {
            "degraded"
        } else {
            "down"
        };
        let maybe_error = source_summary.last_error.as_deref().unwrap_or("none");
        tracing::info!(
            source = source_name,
            status = status,
            attempted = source_summary.attempted,
            inserted_documents = source_summary.inserted_documents,
            inserted_leads = source_summary.inserted_leads,
            skipped_duplicates = source_summary.skipped_duplicates,
            failures = source_summary.failures,
            last_error = maybe_error,
            "ingest source summary"
        );
    }

    Ok(summary)
}

async fn process_candidate(
    state: &AppState,
    candidate: &SeedDocument,
    summary: &mut IngestSummary,
) {
    let source_summary = summary
        .source
        .entry(candidate.source_type.to_string())
        .or_default();
    source_summary.attempted += 1;

    let content_hash = content_hash(candidate.raw_text, candidate.url);
    let inserted_id: Option<Uuid> = match sqlx::query_scalar(
        r#"
        INSERT INTO source_documents (source_type, url, author, raw_text, content_hash, metadata)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (content_hash) DO NOTHING
        RETURNING id
        "#,
    )
    .bind(candidate.source_type)
    .bind(candidate.url)
    .bind(candidate.author)
    .bind(candidate.raw_text)
    .bind(content_hash)
    .bind(json!({ "ingest": "seed", "version": "it9" }))
    .fetch_optional(&state.db)
    .await
    {
        Ok(inserted_id) => inserted_id,
        Err(err) => {
            source_summary.failures += 1;
            source_summary.last_error = Some(format!("insert source_document failed: {err}"));
            return;
        }
    };

    let Some(source_doc_id) = inserted_id else {
        source_summary.skipped_duplicates += 1;
        summary.skipped_duplicates += 1;
        return;
    };

    source_summary.inserted_documents += 1;
    summary.inserted_documents += 1;

    let source_doc =
        match sqlx::query_as::<_, SourceDocument>("SELECT * FROM source_documents WHERE id = $1")
            .bind(source_doc_id)
            .fetch_one(&state.db)
            .await
        {
            Ok(source_doc) => source_doc,
            Err(err) => {
                source_summary.failures += 1;
                source_summary.last_error = Some(format!(
                    "fetch source_document failed for {source_doc_id}: {err}"
                ));
                return;
            }
        };

    match classify::classify_and_store(state, &source_doc).await {
        Ok(Some(_)) => {
            source_summary.inserted_leads += 1;
            summary.inserted_leads += 1;
        }
        Ok(None) => {}
        Err(err) => {
            source_summary.failures += 1;
            source_summary.last_error =
                Some(format!("classify/store failed for {source_doc_id}: {err}"));
        }
    }
}

fn content_hash(raw_text: &str, url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_text.as_bytes());
    hasher.update(b"::");
    hasher.update(url.as_bytes());
    format!("{:x}", hasher.finalize())
}
