use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, FromRow, Serialize, Deserialize)]
pub struct SourceDocument {
    pub id: Uuid,
    pub source_type: String,
    pub url: String,
    pub author: Option<String>,
    pub raw_text: String,
    pub content_hash: String,
    pub metadata: serde_json::Value,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, FromRow, Serialize, Deserialize)]
pub struct Lead {
    pub id: Uuid,
    pub source_doc_id: Option<Uuid>,
    pub track: String,

    // extracted
    pub company_name: Option<String>,
    pub person_name: Option<String>,
    pub person_role: Option<String>,
    pub contact_url: Option<String>,
    pub employee_est: Option<i32>,
    pub industry_hint: Option<String>,
    pub location_hint: Option<String>,

    // classified
    pub signals_matched: serde_json::Value,
    pub pain_tags: Vec<String>,
    pub why_now: String,

    // scored
    pub score_signal: i32,
    pub score_fit: i32,
    pub score_reach: i32,
    pub score_recency: i32,
    pub score_total: i32,

    // review
    pub rating: Option<String>,
    pub notes: Option<String>,
    pub outcome: Option<String>,

    pub signal_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct RatingUpdate {
    pub rating: Option<String>,
    pub notes: Option<String>,
}
