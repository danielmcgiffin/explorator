use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use sqlx::{Postgres, QueryBuilder};
use std::sync::Arc;
use uuid::Uuid;

use crate::AppState;
use crate::models::{Lead, RatingUpdate};

#[derive(Debug, Deserialize)]
pub struct LeadQuery {
    pub track: Option<String>,
    pub min_score: Option<i32>,
    pub rating: Option<String>,
    pub days: Option<i32>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/leads", get(list_leads))
        .route("/leads/{id}/rate", patch(rate_lead))
        .route("/ingest", post(trigger_ingest))
        .route("/ingest/health", get(ingest_health))
        .route("/stats", get(stats))
}

async fn trigger_ingest(State(state): State<Arc<AppState>>) -> Response {
    tokio::spawn(async move {
        if let Err(err) = crate::ingest::run_once(state).await {
            tracing::error!(error = %err, "ingest run failed");
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(json!({ "status": "accepted", "message": "ingest started" })),
    )
        .into_response()
}

async fn ingest_health(State(state): State<Arc<AppState>>) -> Response {
    let health = state.ingest_health.lock().await;
    Json(crate::ingest::health_snapshot(&health)).into_response()
}

async fn list_leads(
    State(state): State<Arc<AppState>>,
    Query(params): Query<LeadQuery>,
) -> Response {
    if let Some(rating) = &params.rating {
        if !matches!(rating.as_str(), "good" | "bad" | "meh") {
            return invalid_rating_response();
        }
    }

    let min_score = params.min_score.unwrap_or(60);
    let days = params.days.unwrap_or(30).max(1);
    let mut limit = params.limit.unwrap_or(50);
    if limit > 200 {
        limit = 200;
    }
    if limit < 1 {
        limit = 1;
    }
    let offset = params.offset.unwrap_or(0).max(0);

    let mut qb = QueryBuilder::<Postgres>::new("SELECT * FROM leads WHERE score_total >= ");
    qb.push_bind(min_score);
    qb.push(" AND created_at >= now() - make_interval(days => ");
    qb.push_bind(days);
    qb.push(")");

    if let Some(track) = &params.track {
        qb.push(" AND track = ");
        qb.push_bind(track);
    }
    if let Some(rating) = &params.rating {
        qb.push(" AND rating = ");
        qb.push_bind(rating);
    }

    qb.push(" ORDER BY score_total DESC, created_at DESC");
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    match qb.build_query_as::<Lead>().fetch_all(&state.db).await {
        Ok(leads) => Json(leads).into_response(),
        Err(err) => {
            tracing::error!(?err, "failed to list leads");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn rate_lead(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<RatingUpdate>,
) -> Response {
    let rating = match payload.rating.as_deref() {
        Some("good" | "bad" | "meh") => payload.rating.clone(),
        None => None,
        Some(_) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": "rating must be one of: good, bad, meh" })),
            )
                .into_response();
        }
    };

    let updated = sqlx::query_as::<_, Lead>(
        "UPDATE leads SET rating = $1, notes = $2 WHERE id = $3 RETURNING *",
    )
    .bind(&rating)
    .bind(&payload.notes)
    .bind(id)
    .fetch_one(&state.db)
    .await;

    let lead = match updated {
        Ok(lead) => lead,
        Err(sqlx::Error::RowNotFound) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "lead not found" })),
            )
                .into_response();
        }
        Err(err) => {
            tracing::error!(?err, "failed to rate lead");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let workflow_track = lead.track.clone();
    let workflow_company = lead.company_name.clone();
    let workflow_person = lead.person_name.clone();

    if let Some(rating) = rating.as_deref() {
        trigger_rating_workflow(
            &state,
            id,
            &workflow_track,
            rating,
            workflow_company.as_deref(),
            workflow_person.as_deref(),
        )
        .await;
    }

    (StatusCode::OK, Json(lead)).into_response()
}

#[derive(serde::Serialize)]
struct Stats {
    ingested_today: i64,
    above_threshold: i64,
    precision_7d: Option<f64>,
}

async fn stats(State(state): State<Arc<AppState>>) -> Result<Json<Stats>, StatusCode> {
    let ingested: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM source_documents WHERE fetched_at >= now() - interval '1 day'",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let above: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM leads WHERE score_total >= 60 AND created_at >= now() - interval '1 day'",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let precision: Option<(Option<f64>,)> = sqlx::query_as(
        r#"
        SELECT
            CASE WHEN count(*) > 0
            THEN count(*) FILTER (WHERE rating = 'good')::float / count(*)::float * 100
            ELSE NULL END
        FROM leads
        WHERE rating IS NOT NULL
          AND created_at >= now() - interval '7 days'
        "#,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(Stats {
        ingested_today: ingested.0,
        above_threshold: above.0,
        precision_7d: precision.and_then(|p| p.0),
    }))
}

fn invalid_rating_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "rating must be one of: good, bad, meh" })),
    )
        .into_response()
}

async fn trigger_rating_workflow(
    state: &AppState,
    lead_id: Uuid,
    track: &str,
    rating: &str,
    company_name: Option<&str>,
    person_name: Option<&str>,
) {
    let webhook = match rating {
        "bad" => state.workflow_hooks.bad.as_deref(),
        "meh" => state.workflow_hooks.meh.as_deref(),
        "good" => state.workflow_hooks.good.as_deref(),
        _ => None,
    };
    let Some(webhook) = webhook else {
        return;
    };

    let payload = json!({
        "event": "lead.rating.changed",
        "lead_id": lead_id,
        "track": track,
        "rating": rating,
        "company_name": company_name,
        "person_name": person_name,
        "changed_at": Utc::now().to_rfc3339(),
    });

    match state.http.post(webhook).json(&payload).send().await {
        Ok(response) if response.status().is_success() => {}
        Ok(response) => {
            tracing::warn!(
                status = %response.status(),
                lead_id = %lead_id,
                rating = rating,
                "workflow webhook returned non-success status"
            );
        }
        Err(err) => {
            tracing::warn!(
                error = %err,
                lead_id = %lead_id,
                rating = rating,
                "failed to trigger workflow webhook"
            );
        }
    }
}
