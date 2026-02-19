use anyhow::Context;
use axum::{Router, routing::get};
use chrono::{NaiveDate, Utc};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tracing_subscriber::EnvFilter;

mod classify;
mod config;
mod ingest;
mod models;
mod routes;

#[derive(Clone, Default)]
pub struct WorkflowHooks {
    pub bad: Option<String>,
    pub meh: Option<String>,
    pub good: Option<String>,
}

#[derive(Debug)]
pub struct SpendTracker {
    day_utc: NaiveDate,
    spent_usd: f64,
}

impl SpendTracker {
    fn new(day_utc: NaiveDate) -> Self {
        Self {
            day_utc,
            spent_usd: 0.0,
        }
    }
}

pub struct AppState {
    pub db: sqlx::PgPool,
    pub http: reqwest::Client,
    pub workflow_hooks: WorkflowHooks,
    pub config: config::AppConfig,
    pub spend_tracker: Mutex<SpendTracker>,
    pub ingest_health: Mutex<ingest::IngestHealthState>,
    pub daily_spend_cap_usd: f64,
    pub estimated_cost_per_doc_usd: f64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    let config_dir = std::env::var("CONFIG_DIR").unwrap_or_else(|_| "../config".to_string());
    let app_config = config::load_app_config(std::path::Path::new(&config_dir))
        .with_context(|| format!("failed to load config from {config_dir}"))?;

    let daily_spend_cap_usd = std::env::var("DAILY_SPEND_CAP_USD")
        .ok()
        .and_then(|raw| raw.parse::<f64>().ok())
        .unwrap_or(1.0);
    let estimated_cost_per_doc_usd = std::env::var("ESTIMATED_CLASSIFY_COST_USD")
        .ok()
        .and_then(|raw| raw.parse::<f64>().ok())
        .unwrap_or(0.002);
    let ingest_runner_enabled = parse_bool_env("INGEST_RUNNER_ENABLED", false);
    let ingest_runner_interval_secs = std::env::var("INGEST_RUNNER_INTERVAL_SECS")
        .ok()
        .and_then(|raw| raw.parse::<u64>().ok())
        .unwrap_or(60 * 60 * 24)
        .max(1);
    let ingest_run_on_startup = parse_bool_env("INGEST_RUN_ON_STARTUP", false);

    let state = Arc::new(AppState {
        db: pool,
        http: reqwest::Client::new(),
        config: app_config,
        workflow_hooks: WorkflowHooks {
            bad: std::env::var("WORKFLOW_WEBHOOK_BAD")
                .ok()
                .filter(|s| !s.is_empty()),
            meh: std::env::var("WORKFLOW_WEBHOOK_MEH")
                .ok()
                .filter(|s| !s.is_empty()),
            good: std::env::var("WORKFLOW_WEBHOOK_GOOD")
                .ok()
                .filter(|s| !s.is_empty()),
        },
        spend_tracker: Mutex::new(SpendTracker::new(Utc::now().date_naive())),
        ingest_health: Mutex::new(ingest::IngestHealthState::default()),
        daily_spend_cap_usd,
        estimated_cost_per_doc_usd,
    });

    if ingest_runner_enabled {
        tracing::info!(
            interval_secs = ingest_runner_interval_secs,
            run_on_startup = ingest_run_on_startup,
            "ingest runner enabled"
        );
        let runner_state = Arc::clone(&state);
        tokio::spawn(async move {
            let mut ticker =
                tokio::time::interval(Duration::from_secs(ingest_runner_interval_secs));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            if ingest_run_on_startup {
                if let Err(err) = ingest::run_once(Arc::clone(&runner_state)).await {
                    tracing::error!(error = %err, "scheduled ingest startup run failed");
                }
            }
            // Consume the immediate first tick so the next run happens after the configured interval.
            ticker.tick().await;

            loop {
                ticker.tick().await;
                if let Err(err) = ingest::run_once(Arc::clone(&runner_state)).await {
                    tracing::error!(error = %err, "scheduled ingest run failed");
                }
            }
        });
    } else {
        tracing::info!("ingest runner disabled");
    }

    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .nest("/api", routes::router())
        .layer(CorsLayer::permissive())
        .with_state(state);

    let port = std::env::var("PORT")
        .ok()
        .and_then(|raw| raw.parse::<u16>().ok())
        .unwrap_or(3001);
    let addr = format!("0.0.0.0:{port}");
    tracing::info!("backend listening on {addr}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn parse_bool_env(name: &str, default: bool) -> bool {
    match std::env::var(name) {
        Ok(raw) => matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => default,
    }
}
