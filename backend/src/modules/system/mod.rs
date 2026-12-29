use axum::{
    Json, Router,
    extract::{Multipart, Path, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::AuthUser, error::AppError, modules::commerce::record_audit_log, state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_check))
        .route("/health/live", get(liveness_probe))
        .route("/health/ready", get(readiness_probe))
        .route("/metrics", get(runtime_metrics))
        .route("/metrics/prometheus", get(prometheus_metrics))
        .route("/api/v1/currency/rates", get(get_currency_rates))
        .route("/api/v1/system/outbox", get(list_outbox_events))
        .route("/api/v1/admin/outbox/dead-letter", get(list_dead_letter_outbox))
        .route("/api/v1/admin/outbox/replay", post(replay_dead_letter_outbox))
        .route("/api/v1/admin/outbox/{id}/retry", post(retry_outbox_event))
        .route("/api/v1/admin/db/status", get(admin_db_status))
        .route("/api/v1/admin/db/indexes-health", get(admin_db_indexes_health))
        .route(
            "/api/v1/admin/system/maintenance",
            get(get_maintenance_mode).post(set_maintenance_mode),
        )
        .route("/api/v1/admin/cache/stats", get(admin_cache_stats))
        .route("/api/v1/admin/cache/invalidate", post(admin_cache_invalidate))
        .route("/api/v1/admin/system/dependencies", get(admin_dependencies_health))
        .route("/api/v1/admin/security/summary", get(admin_security_summary))
        .route(
            "/api/v1/admin/security/api-keys-audit",
            get(admin_api_keys_audit),
        )
        .route("/api/v1/admin/db/vacuum-stats", get(admin_db_vacuum_stats))
        .route("/api/v1/admin/db/table-sizes", get(admin_db_table_sizes))
        .route("/api/v1/admin/db/active-queries", get(admin_db_active_queries))
        .route(
            "/api/v1/admin/db/connections-summary",
            get(admin_db_connections_summary),
        )
        .route(
            "/api/v1/admin/infra/circuit-breakers",
            get(admin_list_circuit_breakers),
        )
        .route(
            "/api/v1/admin/infra/circuit-breakers/{name}/reset",
            post(admin_reset_circuit_breaker),
        )
        .route(
            "/api/v1/admin/infra/slow-endpoints",
            get(admin_list_slow_endpoints),
        )
        .route(
            "/api/v1/admin/infra/route-stats",
            get(admin_list_route_stats),
        )
        .route(
            "/api/v1/admin/infra/outbox-health",
            get(admin_outbox_health),
        )
        .route(
            "/api/v1/admin/infra/config-summary",
            get(admin_config_summary),
        )
        .route(
            "/api/v1/admin/infra/slo-status",
            get(admin_slo_status),
        )
        .route(
            "/api/v1/admin/infra/latency-percentiles",
            get(admin_latency_percentiles),
        )
        .route(
            "/api/v1/admin/infra/pool-health",
            get(admin_pool_health),
        )
        .route(
            "/api/v1/admin/infra/error-routes",
            get(admin_error_routes),
        )
        .route(
            "/api/v1/admin/infra/cache-efficiency",
            get(admin_app_cache_efficiency),
        )
        .route(
            "/api/v1/admin/infra/reset-route-stats",
            post(admin_reset_route_stats),
        )
        .route(
            "/api/v1/admin/infra/health-digest",
            get(admin_infra_health_digest),
        )
        .route(
            "/api/v1/admin/infra/db-autovacuum-pressure",
            get(admin_db_autovacuum_pressure),
        )
        .route(
            "/api/v1/admin/infra/db-seq-scan-audit",
            get(admin_db_seq_scan_audit),
        )
        .route(
            "/api/v1/admin/security/rate-limit-policy",
            get(admin_rate_limit_policy),
        )
        .route(
            "/api/v1/admin/db/cache-efficiency",
            get(admin_db_cache_efficiency),
        )
        .route(
            "/api/v1/admin/db/idle-transactions",
            get(admin_db_idle_transactions),
        )
        .route(
            "/api/v1/admin/db/wal-stats",
            get(admin_db_wal_stats),
        )
        .route(
            "/api/v1/admin/db/analyze-freshness",
            get(admin_db_analyze_freshness),
        )
        .route(
            "/api/v1/admin/db/lock-summary",
            get(admin_db_lock_summary),
        )
        .route(
            "/api/v1/admin/db/tx-stats",
            get(admin_db_tx_stats),
        )
        .route(
            "/api/v1/admin/db/index-coverage",
            get(admin_db_index_coverage),
        )
        .route(
            "/api/v1/admin/db/storage-summary",
            get(admin_db_storage_summary),
        )
        .route(
            "/api/v1/admin/db/top-bloat-candidates",
            get(admin_db_top_bloat_candidates),
        )
        .route(
            "/api/v1/admin/db/long-queries",
            get(admin_db_long_queries),
        )
        .route(
            "/api/v1/admin/db/migration-history",
            get(admin_db_migration_history),
        )
        .route("/api/v1/admin/system/runtime", get(admin_runtime_info))
        .route(
            "/api/v1/admin/system/traffic-summary",
            get(admin_traffic_summary),
        )
        .route("/api/v1/uploads/product-image", post(upload_product_image))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CurrencyRatesResponse {
    pub base: String,
    pub rates: std::collections::BTreeMap<String, f64>,
    pub cached: bool,
}

#[derive(Serialize, ToSchema)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub architecture: &'static str,
    pub database: &'static str,
    pub redis: &'static str,
    pub kafka: &'static str,
    pub storage: &'static str,
}

#[derive(Serialize, ToSchema)]
pub struct MetricsResponse {
    pub service: &'static str,
    pub uptime_seconds: u64,
    pub total_requests: u64,
    pub outbox_published: u64,
    pub outbox_retries: u64,
    pub outbox_dead_letter: u64,
    pub kafka_consumed: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_coalesced: u64,
    pub load_shed_total: u64,
    pub timeouts_total: u64,
    pub slow_queries_total: u64,
    pub outbox_pending: i64,
    pub db_connected: bool,
    pub db_pool_size: u32,
    pub db_pool_idle: usize,
    pub redis_connected: bool,
    pub kafka_connected: bool,
    pub kafka_circuit: &'static str,
    pub storage_circuit: &'static str,
    pub mailer_circuit: &'static str,
}

#[derive(Serialize, ToSchema)]
pub struct ProbeResponse {
    pub status: &'static str,
    pub database: &'static str,
    pub draining: bool,
    pub pool_size: u32,
    pub pool_idle: usize,
}

pub async fn liveness_probe() -> (StatusCode, Json<ProbeResponse>) {
    (
        StatusCode::OK,
        Json(ProbeResponse {
            status: "alive",
            database: "n/a",
            draining: false,
            pool_size: 0,
            pool_idle: 0,
        }),
    )
}

pub async fn readiness_probe(State(state): State<AppState>) -> (StatusCode, Json<ProbeResponse>) {
    let draining = state.metrics.is_draining();
    let (pool_size, pool_idle, db_up) = match &state.db {
        Some(pool) => {
            let ok = sqlx::query_scalar::<_, i32>("SELECT 1")
                .fetch_one(pool)
                .await
                .is_ok();
            (pool.size(), pool.num_idle(), ok)
        }
        None => (0, 0, false),
    };

    if draining || !db_up {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ProbeResponse {
                status: if draining { "draining" } else { "not_ready" },
                database: if db_up { "up" } else { "down" },
                draining,
                pool_size,
                pool_idle,
            }),
        );
    }

    (
        StatusCode::OK,
        Json(ProbeResponse {
            status: "ready",
            database: "up",
            draining: false,
            pool_size,
            pool_idle,
        }),
    )
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OutboxEventDto {
    pub id: Uuid,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub topic: String,
    pub event_type: String,
    pub status: String,
    pub attempts: i32,
    pub created_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub struct UploadResponse {
    pub object_key: String,
    pub url: String,
}

#[utoipa::path(
    get,
    path = "/health",
    tag = "System",
    responses((status = 200, description = "Modular monolith infrastructure health", body = HealthResponse))
)]
pub async fn health_check(State(state): State<AppState>) -> Json<HealthResponse> {
    let database = match &state.db {
        Some(pool) => match sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(pool)
            .await
        {
            Ok(_) => "up",
            Err(_) => "down",
        },
        None => "disconnected",
    };

    let redis = match &state.redis {
        Some(cache) if cache.ping().await => "up",
        Some(_) => "down",
        None => "disconnected",
    };

    let kafka = match &state.kafka {
        Some(pub_client) if pub_client.ping().await => "up",
        Some(_) => "down",
        None => "disconnected",
    };

    let storage = if state.storage.ping().await {
        "up"
    } else {
        "down"
    };

    Json(HealthResponse {
        status: "ok",
        service: "marketplace-api",
        architecture: "modular-monolith",
        database,
        redis,
        kafka,
        storage,
    })
}

#[utoipa::path(
    get,
    path = "/metrics",
    tag = "System",
    responses((status = 200, description = "Runtime service and outbox metrics", body = MetricsResponse))
)]
pub async fn runtime_metrics(State(state): State<AppState>) -> Json<MetricsResponse> {
    let (
        uptime_seconds,
        total_requests,
        outbox_published,
        kafka_consumed,
        cache_hits,
        cache_misses,
    ) = state.metrics.snapshot();
    let outbox_pending = match &state.db {
        Some(pool) => sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM outbox_events WHERE status = 'pending'",
        )
        .fetch_one(pool)
        .await
        .unwrap_or(0),
        None => 0,
    };

    let (db_pool_size, db_pool_idle) = match &state.db {
        Some(pool) => (pool.size(), pool.num_idle()),
        None => (0, 0),
    };
    let ord = std::sync::atomic::Ordering::Relaxed;

    Json(MetricsResponse {
        service: "marketplace-api",
        uptime_seconds,
        total_requests,
        outbox_published,
        outbox_retries: state.metrics.outbox_retries.load(ord),
        outbox_dead_letter: state.metrics.outbox_dead_letter.load(ord),
        kafka_consumed,
        cache_hits,
        cache_misses,
        cache_coalesced: state.metrics.cache_coalesced.load(ord),
        load_shed_total: state.metrics.load_shed_total.load(ord),
        timeouts_total: state.metrics.timeouts_total.load(ord),
        slow_queries_total: state.metrics.slow_queries_total.load(ord),
        outbox_pending,
        db_connected: state.db.is_some(),
        db_pool_size,
        db_pool_idle,
        redis_connected: state.redis.is_some(),
        kafka_connected: state.kafka.is_some(),
        kafka_circuit: state.metrics.kafka_cb.state_label(),
        storage_circuit: state.metrics.storage_cb.state_label(),
        mailer_circuit: state.metrics.mailer_cb.state_label(),
    })
}

pub async fn prometheus_metrics(State(state): State<AppState>) -> impl IntoResponse {
    let (uptime, requests, outbox_pub, kafka_cons, hits, misses) = state.metrics.snapshot();
    let (s2xx, s4xx, s5xx, buckets, latency_sum, latency_count) = state.metrics.http_snapshot();
    let ord = std::sync::atomic::Ordering::Relaxed;
    let outbox_retries = state.metrics.outbox_retries.load(ord);
    let outbox_dlq = state.metrics.outbox_dead_letter.load(ord);
    let cache_coalesced = state.metrics.cache_coalesced.load(ord);
    let load_shed = state.metrics.load_shed_total.load(ord);
    let timeouts = state.metrics.timeouts_total.load(ord);
    let slow_queries = state.metrics.slow_queries_total.load(ord);
    let auth_lockouts = state.metrics.auth_lockouts_total.load(ord);
    let refresh_reuse = state.metrics.refresh_reuse_detected_total.load(ord);
    let webhook_replays = state.metrics.webhook_replays_blocked_total.load(ord);
    let high_risk = state.metrics.high_risk_checkouts_total.load(ord);
    let (pool_size, pool_idle) = match &state.db {
        Some(pool) => (pool.size(), pool.num_idle()),
        None => (0, 0),
    };
    let (outbox_pending_gauge, outbox_oldest_age_secs): (i64, i64) = match &state.db {
        Some(pool) => sqlx::query_as(
            "SELECT COUNT(*)::BIGINT, COALESCE(EXTRACT(EPOCH FROM (NOW() - MIN(created_at)))::BIGINT, 0) FROM outbox_events WHERE status = 'pending'",
        )
        .fetch_one(pool)
        .await
        .unwrap_or((0, 0)),
        None => (0, 0),
    };
    let pool_active = (pool_size as usize).saturating_sub(pool_idle);
    let body = format!(
        "# HELP marketplace_uptime_seconds API uptime in seconds\n\
         # TYPE marketplace_uptime_seconds gauge\n\
         marketplace_uptime_seconds {uptime}\n\
         # HELP marketplace_http_requests_total Total HTTP requests handled\n\
         # TYPE marketplace_http_requests_total counter\n\
         marketplace_http_requests_total {requests}\n\
         # HELP marketplace_http_responses_total HTTP responses grouped by status class\n\
         # TYPE marketplace_http_responses_total counter\n\
         marketplace_http_responses_total{{status_class=\"2xx\"}} {s2xx}\n\
         marketplace_http_responses_total{{status_class=\"4xx\"}} {s4xx}\n\
         marketplace_http_responses_total{{status_class=\"5xx\"}} {s5xx}\n\
         # HELP marketplace_http_request_duration_seconds HTTP request latency histogram\n\
         # TYPE marketplace_http_request_duration_seconds histogram\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"0.005\"}} {b0}\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"0.025\"}} {b1}\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"0.1\"}} {b2}\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"0.25\"}} {b3}\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"1\"}} {b4}\n\
         marketplace_http_request_duration_seconds_bucket{{le=\"+Inf\"}} {b5}\n\
         marketplace_http_request_duration_seconds_sum {latency_sum:.6}\n\
         marketplace_http_request_duration_seconds_count {latency_count}\n\
         # HELP marketplace_outbox_published_total Outbox events published to Kafka\n\
         # TYPE marketplace_outbox_published_total counter\n\
         marketplace_outbox_published_total {outbox_pub}\n\
         # HELP marketplace_outbox_retries_total Outbox publish retry attempts\n\
         # TYPE marketplace_outbox_retries_total counter\n\
         marketplace_outbox_retries_total {outbox_retries}\n\
         # HELP marketplace_outbox_dead_letter_total Outbox events moved to dead_letter\n\
         # TYPE marketplace_outbox_dead_letter_total counter\n\
         marketplace_outbox_dead_letter_total {outbox_dlq}\n\
         # HELP marketplace_kafka_consumed_total Kafka events consumed idempotently\n\
         # TYPE marketplace_kafka_consumed_total counter\n\
         marketplace_kafka_consumed_total {kafka_cons}\n\
         # HELP marketplace_redis_cache_hits_total Catalog Redis cache hits\n\
         # TYPE marketplace_redis_cache_hits_total counter\n\
         marketplace_redis_cache_hits_total {hits}\n\
         # HELP marketplace_redis_cache_misses_total Catalog Redis cache misses\n\
         # TYPE marketplace_redis_cache_misses_total counter\n\
         marketplace_redis_cache_misses_total {misses}\n\
         # HELP marketplace_cache_singleflight_coalesced_total Requests coalesced via singleflight\n\
         # TYPE marketplace_cache_singleflight_coalesced_total counter\n\
         marketplace_cache_singleflight_coalesced_total {cache_coalesced}\n\
         # HELP marketplace_load_shed_total Requests rejected due to max concurrency limit\n\
         # TYPE marketplace_load_shed_total counter\n\
         marketplace_load_shed_total {load_shed}\n\
         # HELP marketplace_http_timeouts_total Requests aborted due to server timeout\n\
         # TYPE marketplace_http_timeouts_total counter\n\
         marketplace_http_timeouts_total {timeouts}\n\
         # HELP marketplace_slow_requests_total Requests exceeding 250ms threshold\n\
         # TYPE marketplace_slow_requests_total counter\n\
         marketplace_slow_requests_total {slow_queries}\n\
         # HELP marketplace_db_pool_connections PostgreSQL connection pool state\n\
         # TYPE marketplace_db_pool_connections gauge\n\
         marketplace_db_pool_connections{{state=\"size\"}} {pool_size}\n\
         marketplace_db_pool_connections{{state=\"idle\"}} {pool_idle}\n\
         marketplace_db_pool_connections{{state=\"active\"}} {pool_active}\n\
         # HELP marketplace_auth_lockouts_total Accounts temporarily locked due to brute-force login attempts\n\
         # TYPE marketplace_auth_lockouts_total counter\n\
         marketplace_auth_lockouts_total {auth_lockouts}\n\
         # HELP marketplace_refresh_reuse_detected_total Refresh token reuse detections triggering family revocation\n\
         # TYPE marketplace_refresh_reuse_detected_total counter\n\
         marketplace_refresh_reuse_detected_total {refresh_reuse}\n\
         # HELP marketplace_webhook_replays_blocked_total Payment webhook replay attempts blocked\n\
         # TYPE marketplace_webhook_replays_blocked_total counter\n\
         marketplace_webhook_replays_blocked_total {webhook_replays}\n\
         # HELP marketplace_high_risk_checkouts_total High-risk checkouts flagged by anti-fraud scoring\n\
         # TYPE marketplace_high_risk_checkouts_total counter\n\
         marketplace_high_risk_checkouts_total {high_risk}\n\
         # HELP marketplace_outbox_pending_gauge Current pending outbox events awaiting Kafka relay\n\
         # TYPE marketplace_outbox_pending_gauge gauge\n\
         marketplace_outbox_pending_gauge {outbox_pending_gauge}\n\
         # HELP marketplace_outbox_oldest_pending_age_seconds Age in seconds of oldest pending outbox event\n\
         # TYPE marketplace_outbox_oldest_pending_age_seconds gauge\n\
         marketplace_outbox_oldest_pending_age_seconds {outbox_oldest_age_secs}\n",
        b0 = buckets[0],
        b1 = buckets[1],
        b2 = buckets[2],
        b3 = buckets[3],
        b4 = buckets[4],
        b5 = buckets[5],
    );

    (
        [(CONTENT_TYPE, "text/plain; version=0.0.4; charset=utf-8")],
        body,
    )
}

#[utoipa::path(
    get,
    path = "/api/v1/system/outbox",
    tag = "System",
    responses((status = 200, description = "Recent transactional outbox events relayed to Kafka", body = [OutboxEventDto]))
)]
pub async fn list_outbox_events(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OutboxEventDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OutboxEventDto>(
        r#"
        SELECT id, aggregate_type, aggregate_id, topic, event_type, status, attempts, created_at, published_at
        FROM outbox_events
        ORDER BY created_at DESC
        LIMIT 25
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminDbStatusDto {
    pub applied_migrations: i64,
    pub latest_migration_version: i64,
    pub database_size_mb: f64,
    pub active_connections: i64,
}

pub async fn admin_db_status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AdminDbStatusDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (applied_migrations, latest_migration_version): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(MAX(version), 0)::BIGINT FROM _sqlx_migrations WHERE success = TRUE",
    )
    .fetch_one(pool)
    .await?;

    let db_bytes: i64 = sqlx::query_scalar("SELECT pg_database_size(current_database())::BIGINT")
        .fetch_one(pool)
        .await?;

    let active_connections: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM pg_stat_activity WHERE datname = current_database()",
    )
    .fetch_one(pool)
    .await?;

    Ok(Json(AdminDbStatusDto {
        applied_migrations,
        latest_migration_version,
        database_size_mb: ((db_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
        active_connections,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/currency/rates",
    tag = "System",
    responses((status = 200, description = "Redis-cached multi-currency display rates (THB base)", body = CurrencyRatesResponse))
)]
pub async fn get_currency_rates(
    State(state): State<AppState>,
) -> Result<Json<CurrencyRatesResponse>, AppError> {
    const CACHE_KEY: &str = "system:currency:rates";
    if let Some(redis) = &state.redis
        && let Some(mut cached) = redis.get_json::<CurrencyRatesResponse>(CACHE_KEY).await
    {
        cached.cached = true;
        return Ok(Json(cached));
    }

    let mut rates = std::collections::BTreeMap::new();
    rates.insert("THB".to_string(), 1.0);
    rates.insert("USD".to_string(), 0.029);
    rates.insert("JPY".to_string(), 4.45);
    rates.insert("EUR".to_string(), 0.027);

    let resp = CurrencyRatesResponse {
        base: "THB".to_string(),
        rates,
        cached: false,
    };

    if let Some(redis) = &state.redis {
        redis.set_json_ex(CACHE_KEY, &resp, 300).await;
    }

    Ok(Json(resp))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/outbox/{id}/retry",
    tag = "System",
    params(("id" = Uuid, Path, description = "Outbox event ID")),
    responses((status = 200, description = "Outbox event reset to pending for Kafka replay", body = OutboxEventDto))
)]
pub async fn retry_outbox_event(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(event_id): Path<Uuid>,
) -> Result<Json<OutboxEventDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, OutboxEventDto>(
        r#"
        UPDATE outbox_events
        SET status = 'pending', attempts = 0, published_at = NULL, last_error = NULL
        WHERE id = $1
        RETURNING id, aggregate_type, aggregate_id, topic, event_type, status, attempts, created_at, published_at
        "#,
    )
    .bind(event_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("outbox event not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "outbox.replayed",
        "outbox_event",
        Some(event_id),
        serde_json::json!({ "topic": row.topic, "event_type": row.event_type }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DeadLetterOutboxDto {
    pub id: Uuid,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub topic: String,
    pub event_type: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Admin Outbox Dead-Letter Inspector: lists failed outbox events waiting for operator intervention.
pub async fn list_dead_letter_outbox(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DeadLetterOutboxDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DeadLetterOutboxDto>(
        r#"
        SELECT id, aggregate_type, aggregate_id, topic, event_type, attempts, last_error, created_at
        FROM outbox_events
        WHERE status = 'dead_letter'
        ORDER BY created_at DESC
        LIMIT 100
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplayOutboxRequest {
    pub ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReplayOutboxResponse {
    pub replayed_count: u64,
}

/// Admin Outbox Bulk Replay: resets dead_letter events back to pending with attempts = 0.
pub async fn replay_dead_letter_outbox(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<ReplayOutboxRequest>,
) -> Result<Json<ReplayOutboxResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = if let Some(ids) = payload.ids.filter(|v| !v.is_empty()) {
        sqlx::query(
            r#"
            UPDATE outbox_events
            SET status = 'pending', attempts = 0, next_attempt_at = NOW(), last_error = NULL
            WHERE status = 'dead_letter' AND id = ANY($1)
            "#,
        )
        .bind(&ids)
        .execute(pool)
        .await?
    } else {
        sqlx::query(
            r#"
            UPDATE outbox_events
            SET status = 'pending', attempts = 0, next_attempt_at = NOW(), last_error = NULL
            WHERE status = 'dead_letter'
            "#,
        )
        .execute(pool)
        .await?
    };

    let replayed_count = res.rows_affected();
    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "outbox.bulk_replayed",
        "outbox_event",
        None,
        serde_json::json!({ "replayed_count": replayed_count }),
        None,
    )
    .await;

    Ok(Json(ReplayOutboxResponse { replayed_count }))
}

const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

/// Detects allowed image formats strictly by magic bytes so spoofed MIME headers or extensions are rejected.
pub fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("png", "image/png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("gif", "image/gif"));
    }
    None
}

#[utoipa::path(
    post,
    path = "/api/v1/uploads/product-image",
    tag = "System",
    responses((status = 201, description = "Uploaded image to SeaweedFS S3", body = UploadResponse))
)]
pub async fn upload_product_image(
    State(state): State<AppState>,
    auth: AuthUser,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<UploadResponse>), AppError> {
    auth.require_seller_or_admin()?;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("invalid multipart form: {e}")))?
    {
        if field.name() == Some("file") {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("failed reading file: {e}")))?;

            if bytes.is_empty() {
                return Err(AppError::BadRequest("uploaded file is empty".to_string()));
            }
            if bytes.len() > MAX_IMAGE_BYTES {
                return Err(AppError::BadRequest(format!(
                    "image exceeds maximum allowed size of {} bytes",
                    MAX_IMAGE_BYTES
                )));
            }

            let (ext, content_type) = detect_image_format(&bytes).ok_or_else(|| {
                AppError::BadRequest(
                    "unsupported file format; only JPEG, PNG, WEBP, and GIF images are allowed"
                        .to_string(),
                )
            })?;

            let object_key = format!("products/{}.{}", Uuid::now_v7(), ext);
            let url = state
                .storage
                .upload_bytes(&object_key, content_type, bytes.to_vec())
                .await
                .map_err(AppError::Internal)?;

            return Ok((
                StatusCode::CREATED,
                Json(UploadResponse { object_key, url }),
            ));
        }
    }

    Err(AppError::BadRequest(
        "multipart field 'file' is required".to_string(),
    ))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UnusedIndexDto {
    pub table_name: String,
    pub index_name: String,
    pub index_size_kb: i64,
    pub idx_scan: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbIndexesHealthResponse {
    pub cache_hit_ratio_pct: f64,
    pub unused_indexes: Vec<UnusedIndexDto>,
}

/// Admin PostgreSQL Buffer Cache Hit Ratio & Unused Index diagnostics.
pub async fn admin_db_indexes_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbIndexesHealthResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let ratio: f64 = sqlx::query_scalar(
        r#"
        SELECT COALESCE(
            ROUND(
                100.0 * SUM(heap_blks_hit) / NULLIF(SUM(heap_blks_hit + heap_blks_read), 0),
                2
            )::FLOAT8,
            100.0
        )
        FROM pg_statio_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let unused_indexes = sqlx::query_as::<_, UnusedIndexDto>(
        r#"
        SELECT
            relname::text AS table_name,
            indexrelname::text AS index_name,
            (pg_relation_size(indexrelid) / 1024)::BIGINT AS index_size_kb,
            idx_scan::BIGINT AS idx_scan
        FROM pg_stat_user_indexes
        WHERE idx_scan = 0
          AND indexrelname NOT LIKE '%_pkey'
        ORDER BY pg_relation_size(indexrelid) DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(DbIndexesHealthResponse {
        cache_hit_ratio_pct: ratio,
        unused_indexes,
    }))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MaintenanceModeDto {
    pub enabled: bool,
}

pub async fn get_maintenance_mode(
    State(state): State<AppState>,
) -> Json<MaintenanceModeDto> {
    Json(MaintenanceModeDto {
        enabled: state.metrics.is_maintenance_mode(),
    })
}

pub async fn set_maintenance_mode(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<MaintenanceModeDto>,
) -> Result<Json<MaintenanceModeDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    state.metrics.set_maintenance_mode(payload.enabled);
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "system.maintenance_toggled",
            "system",
            None,
            serde_json::json!({ "enabled": payload.enabled }),
            None,
        )
        .await;
    }
    Ok(Json(MaintenanceModeDto {
        enabled: payload.enabled,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheStatsDto {
    pub redis_connected: bool,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_coalesced: u64,
    pub hit_ratio_pct: f64,
}

pub async fn admin_cache_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CacheStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let hits = state.metrics.cache_hits.load(std::sync::atomic::Ordering::Relaxed);
    let misses = state.metrics.cache_misses.load(std::sync::atomic::Ordering::Relaxed);
    let coalesced = state.metrics.cache_coalesced.load(std::sync::atomic::Ordering::Relaxed);
    let total = hits + misses;
    let hit_ratio_pct = if total > 0 {
        ((hits as f64 / total as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(CacheStatsDto {
        redis_connected: state.redis.is_some(),
        cache_hits: hits,
        cache_misses: misses,
        cache_coalesced: coalesced,
        hit_ratio_pct,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InvalidateCacheRequest {
    pub prefix: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvalidateCacheResponse {
    pub prefix: String,
    pub invalidated: bool,
}

pub async fn admin_cache_invalidate(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<InvalidateCacheRequest>,
) -> Result<Json<InvalidateCacheResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let prefix = payload.prefix.trim().to_string();
    if prefix.len() < 2 || prefix.len() > 64 {
        return Err(AppError::BadRequest(
            "prefix must be 2..64 characters".to_string(),
        ));
    }
    let invalidated = if let Some(redis) = &state.redis {
        redis.invalidate_prefix(&prefix).await;
        true
    } else {
        false
    };
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "cache.invalidated",
            "redis",
            None,
            serde_json::json!({ "prefix": prefix }),
            None,
        )
        .await;
    }

    Ok(Json(InvalidateCacheResponse {
        prefix,
        invalidated,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DependenciesHealthDto {
    pub uptime_seconds: u64,
    pub postgres_up: bool,
    pub postgres_latency_ms: i64,
    pub redis_configured: bool,
    pub kafka_circuit: &'static str,
    pub storage_circuit: &'static str,
    pub mailer_circuit: &'static str,
    pub maintenance_mode: bool,
}

pub async fn admin_dependencies_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DependenciesHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let started = std::time::Instant::now();
    let postgres_up = match &state.db {
        Some(pool) => sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(pool)
            .await
            .is_ok(),
        None => false,
    };
    let postgres_latency_ms = started.elapsed().as_millis().min(i64::MAX as u128) as i64;

    Ok(Json(DependenciesHealthDto {
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        postgres_up,
        postgres_latency_ms,
        redis_configured: state.redis.is_some(),
        kafka_circuit: state.metrics.kafka_cb.state_label(),
        storage_circuit: state.metrics.storage_cb.state_label(),
        mailer_circuit: state.metrics.mailer_cb.state_label(),
        maintenance_mode: state.metrics.is_maintenance_mode(),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecuritySummaryDto {
    pub auth_lockouts_total: u64,
    pub refresh_reuse_detected_total: u64,
    pub webhook_replays_blocked_total: u64,
    pub high_risk_checkouts_total: u64,
    pub blocked_ips_count: i64,
    pub failed_logins_24h: i64,
}

pub async fn admin_security_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecuritySummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let blocked_ips_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM ip_rules WHERE action = 'block'")
            .fetch_one(&pool)
            .await?;
    let failed_logins_24h: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM login_history WHERE outcome = 'failed' AND created_at >= NOW() - INTERVAL '24 hours'",
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(SecuritySummaryDto {
        auth_lockouts_total: state
            .metrics
            .auth_lockouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        refresh_reuse_detected_total: state
            .metrics
            .refresh_reuse_detected_total
            .load(std::sync::atomic::Ordering::Relaxed),
        webhook_replays_blocked_total: state
            .metrics
            .webhook_replays_blocked_total
            .load(std::sync::atomic::Ordering::Relaxed),
        high_risk_checkouts_total: state
            .metrics
            .high_risk_checkouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        blocked_ips_count,
        failed_logins_24h,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableVacuumStatDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub dead_tuples: i64,
    pub dead_tuple_pct: f64,
    pub last_autovacuum: Option<DateTime<Utc>>,
}

pub async fn admin_db_vacuum_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableVacuumStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableVacuumStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_dead_tup, 0)::BIGINT AS dead_tuples,
            COALESCE(
                ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8,
                0.0
            ) AS dead_tuple_pct,
            last_autovacuum
        FROM pg_stat_user_tables
        ORDER BY n_dead_tup DESC, n_live_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RuntimeInfoDto {
    pub app_env: String,
    pub crate_version: &'static str,
    pub uptime_seconds: u64,
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
    pub error_rate_5xx_pct: f64,
}

pub async fn admin_runtime_info(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RuntimeInfoDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let err_pct = if total > 0 {
        ((s5 as f64 / total as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(RuntimeInfoDto {
        app_env: state.config.app_env.clone(),
        crate_version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        status_2xx: s2,
        status_4xx: s4,
        status_5xx: s5,
        error_rate_5xx_pct: err_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSizeStatDto {
    pub table_name: String,
    pub table_size_kb: i64,
    pub index_size_kb: i64,
    pub total_size_kb: i64,
}

pub async fn admin_db_table_sizes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableSizeStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableSizeStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            (pg_table_size(relid) / 1024)::BIGINT AS table_size_kb,
            (pg_indexes_size(relid) / 1024)::BIGINT AS index_size_kb,
            (pg_total_relation_size(relid) / 1024)::BIGINT AS total_size_kb
        FROM pg_stat_user_tables
        ORDER BY pg_total_relation_size(relid) DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrafficSummaryDto {
    pub total_requests: u64,
    pub avg_latency_ms: f64,
    pub slow_queries_total: u64,
    pub load_shed_total: u64,
    pub timeouts_total: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
}

pub async fn admin_traffic_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TrafficSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let lat_count = state
        .metrics
        .latency_count
        .load(std::sync::atomic::Ordering::Relaxed);
    let lat_sum = state
        .metrics
        .latency_sum_micros
        .load(std::sync::atomic::Ordering::Relaxed);
    let avg_latency_ms = if lat_count > 0 {
        (((lat_sum as f64 / lat_count as f64) / 1000.0) * 100.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(TrafficSummaryDto {
        total_requests: state
            .metrics
            .total_requests
            .load(std::sync::atomic::Ordering::Relaxed),
        avg_latency_ms,
        slow_queries_total: state
            .metrics
            .slow_queries_total
            .load(std::sync::atomic::Ordering::Relaxed),
        load_shed_total: state
            .metrics
            .load_shed_total
            .load(std::sync::atomic::Ordering::Relaxed),
        timeouts_total: state
            .metrics
            .timeouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        status_2xx: state
            .metrics
            .status_2xx
            .load(std::sync::atomic::Ordering::Relaxed),
        status_4xx: state
            .metrics
            .status_4xx
            .load(std::sync::atomic::Ordering::Relaxed),
        status_5xx: state
            .metrics
            .status_5xx
            .load(std::sync::atomic::Ordering::Relaxed),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiKeysAuditDto {
    pub active_keys: i64,
    pub revoked_keys: i64,
    pub stale_30d_keys: i64,
}

pub async fn admin_api_keys_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ApiKeysAuditDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_keys, revoked_keys, stale_30d_keys): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE revoked_at IS NULL)::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::BIGINT,
            COUNT(*) FILTER (
                WHERE revoked_at IS NULL
                  AND (last_used_at IS NULL OR last_used_at < NOW() - INTERVAL '30 days')
                  AND created_at < NOW() - INTERVAL '30 days'
            )::BIGINT
        FROM api_keys
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(ApiKeysAuditDto {
        active_keys,
        revoked_keys,
        stale_30d_keys,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ActiveDbQueriesDto {
    pub active_queries: i64,
    pub waiting_locks: i64,
    pub longest_running_secs: f64,
}

pub async fn admin_db_active_queries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ActiveDbQueriesDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_queries, waiting_locks, longest_running_secs): (i64, i64, f64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE state = 'active')::BIGINT,
            COUNT(*) FILTER (WHERE wait_event_type = 'Lock')::BIGINT,
            COALESCE(MAX(EXTRACT(EPOCH FROM (NOW() - query_start))) FILTER (WHERE state = 'active'), 0.0)::FLOAT8
        FROM pg_stat_activity
        WHERE datname = current_database()
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(ActiveDbQueriesDto {
        active_queries,
        waiting_locks,
        longest_running_secs: (longest_running_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CircuitBreakerStatusDto {
    pub name: &'static str,
    pub state: &'static str,
    pub consecutive_failures: u32,
    pub failure_threshold: u32,
}

pub async fn admin_list_circuit_breakers(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CircuitBreakerStatusDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let list = [&state.metrics.kafka_cb, &state.metrics.storage_cb, &state.metrics.mailer_cb]
        .into_iter()
        .map(|cb| CircuitBreakerStatusDto {
            name: cb.name(),
            state: cb.state_label(),
            consecutive_failures: cb.consecutive_failures(),
            failure_threshold: cb.failure_threshold(),
        })
        .collect();
    Ok(Json(list))
}

pub async fn admin_reset_circuit_breaker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(name): Path<String>,
) -> Result<Json<CircuitBreakerStatusDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let cb = match name.trim().to_lowercase().as_str() {
        "kafka" => &state.metrics.kafka_cb,
        "storage" => &state.metrics.storage_cb,
        "mailer" => &state.metrics.mailer_cb,
        _ => {
            return Err(AppError::NotFound(
                "circuit breaker must be kafka, storage, or mailer".to_string(),
            ));
        }
    };
    cb.reset();
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "infra.circuit_breaker_reset",
            "circuit_breaker",
            None,
            serde_json::json!({ "name": cb.name() }),
            None,
        )
        .await;
    }
    Ok(Json(CircuitBreakerStatusDto {
        name: cb.name(),
        state: cb.state_label(),
        consecutive_failures: cb.consecutive_failures(),
        failure_threshold: cb.failure_threshold(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DbConnectionStateDto {
    pub state: String,
    pub count: i64,
}

pub async fn admin_db_connections_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DbConnectionStateDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DbConnectionStateDto>(
        r#"
        SELECT COALESCE(state, 'background') AS state, COUNT(*)::BIGINT AS count
        FROM pg_stat_activity
        WHERE datname = current_database()
        GROUP BY COALESCE(state, 'background')
        ORDER BY count DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize)]
pub struct SlowEndpointsReportDto {
    pub budget_ms: u64,
    pub total_slow_requests: u64,
    pub recent: Vec<crate::state::SlowEndpointSample>,
}

pub async fn admin_list_slow_endpoints(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SlowEndpointsReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(SlowEndpointsReportDto {
        budget_ms: crate::state::SLOW_ENDPOINT_BUDGET_MS,
        total_slow_requests: state
            .metrics
            .slow_queries_total
            .load(std::sync::atomic::Ordering::Relaxed),
        recent: state.metrics.recent_slow_endpoints(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSeqScanStatDto {
    pub table_name: String,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub live_tuples: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbCacheEfficiencyDto {
    pub table_cache_hit_pct: f64,
    pub index_cache_hit_pct: f64,
    pub top_seq_scan_tables: Vec<TableSeqScanStatDto>,
}

pub async fn admin_db_cache_efficiency(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbCacheEfficiencyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (table_cache_hit_pct, index_cache_hit_pct): (f64, f64) = sqlx::query_as(
        r#"
        SELECT
            COALESCE(
                ROUND(100.0 * SUM(heap_blks_hit) / NULLIF(SUM(heap_blks_hit) + SUM(heap_blks_read), 0), 2)::FLOAT8,
                100.0
            ),
            COALESCE(
                ROUND(100.0 * SUM(idx_blks_hit) / NULLIF(SUM(idx_blks_hit) + SUM(idx_blks_read), 0), 2)::FLOAT8,
                100.0
            )
        FROM pg_statio_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let top_seq_scan_tables = sqlx::query_as::<_, TableSeqScanStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples
        FROM pg_stat_user_tables
        ORDER BY seq_scan DESC, n_live_tup DESC
        LIMIT 8
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(DbCacheEfficiencyDto {
        table_cache_hit_pct,
        index_cache_hit_pct,
        top_seq_scan_tables,
    }))
}

pub async fn admin_list_route_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<crate::state::RouteStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(state.metrics.top_route_stats(20)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdleTransactionsReportDto {
    pub idle_in_tx_count: i64,
    pub long_idle_over_5s_count: i64,
    pub max_idle_secs: f64,
}

pub async fn admin_db_idle_transactions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<IdleTransactionsReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (idle_in_tx_count, long_idle_over_5s_count, max_idle_secs): (i64, i64, f64) =
        sqlx::query_as(
            r#"
            SELECT
                COUNT(*) FILTER (WHERE state = 'idle in transaction')::BIGINT,
                COUNT(*) FILTER (
                    WHERE state = 'idle in transaction'
                      AND state_change < NOW() - INTERVAL '5 seconds'
                )::BIGINT,
                COALESCE(
                    MAX(EXTRACT(EPOCH FROM (NOW() - state_change)))
                        FILTER (WHERE state = 'idle in transaction'),
                    0.0
                )::FLOAT8
            FROM pg_stat_activity
            WHERE datname = current_database()
            "#,
        )
        .fetch_one(&pool)
        .await?;

    Ok(Json(IdleTransactionsReportDto {
        idle_in_tx_count,
        long_idle_over_5s_count,
        max_idle_secs: (max_idle_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxHealthDto {
    pub pending_count: i64,
    pub failed_count: i64,
    pub published_last_hour: i64,
    pub oldest_pending_age_secs: f64,
}

pub async fn admin_outbox_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<OutboxHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (pending_count, failed_count, published_last_hour, oldest_pending_age_secs): (
        i64,
        i64,
        i64,
        f64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status = 'pending')::BIGINT,
            COUNT(*) FILTER (WHERE status = 'failed')::BIGINT,
            COUNT(*) FILTER (
                WHERE status = 'published' AND published_at >= NOW() - INTERVAL '1 hour'
            )::BIGINT,
            COALESCE(
                MAX(EXTRACT(EPOCH FROM (NOW() - created_at))) FILTER (WHERE status = 'pending'),
                0.0
            )::FLOAT8
        FROM outbox_events
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(OutboxHealthDto {
        pending_count,
        failed_count,
        published_last_hour,
        oldest_pending_age_secs: (oldest_pending_age_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbWalStatsDto {
    pub current_wal_lsn: String,
    pub buffers_clean: i64,
    pub buffers_alloc: i64,
}

pub async fn admin_db_wal_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbWalStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (current_wal_lsn, buffers_clean, buffers_alloc): (String, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            pg_current_wal_lsn()::text,
            COALESCE(buffers_clean, 0)::BIGINT,
            COALESCE(buffers_alloc, 0)::BIGINT
        FROM pg_stat_bgwriter
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(DbWalStatsDto {
        current_wal_lsn,
        buffers_clean,
        buffers_alloc,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfigSummaryDto {
    pub app_env: String,
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub cors_origins_count: usize,
    pub read_replica_configured: bool,
    pub redis_configured: bool,
    pub kafka_configured: bool,
    pub loki_configured: bool,
    pub otlp_configured: bool,
}

pub async fn admin_config_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ConfigSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let read_replica_configured = state
        .metrics
        .read_db
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);
    let loki_configured = state
        .metrics
        .loki
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);
    let otlp_configured = state
        .metrics
        .otlp
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);

    Ok(Json(ConfigSummaryDto {
        app_env: state.config.app_env.clone(),
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        cors_origins_count: state.config.cors_allowed_origins.len(),
        read_replica_configured,
        redis_configured: state.redis.is_some(),
        kafka_configured: state.kafka.is_some(),
        loki_configured,
        otlp_configured,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AnalyzeFreshnessDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub mod_since_analyze: i64,
    pub last_autoanalyze: Option<DateTime<Utc>>,
}

pub async fn admin_db_analyze_freshness(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<AnalyzeFreshnessDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, AnalyzeFreshnessDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_mod_since_analyze, 0)::BIGINT AS mod_since_analyze,
            last_autoanalyze
        FROM pg_stat_user_tables
        ORDER BY n_mod_since_analyze DESC, n_live_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SloStatusDto {
    pub target_availability_pct: f64,
    pub availability_pct: f64,
    pub error_budget_remaining_pct: f64,
    pub total_responses: u64,
    pub errors_5xx: u64,
    pub avg_latency_ms: f64,
    pub slo_breached: bool,
}

pub async fn admin_slo_status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SloStatusDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let target = 99.9_f64;
    let availability_pct = if total > 0 {
        ((((total - s5) as f64 / total as f64) * 100_000.0).round()) / 1000.0
    } else {
        100.0
    };
    let error_pct = 100.0 - availability_pct;
    let allowed_error_pct = 100.0 - target;
    let error_budget_remaining_pct =
        (((1.0 - (error_pct / allowed_error_pct)).clamp(0.0, 1.0)) * 10_000.0).round() / 100.0;

    let lat_count = state.metrics.latency_count.load(std::sync::atomic::Ordering::Relaxed);
    let lat_sum = state.metrics.latency_sum_micros.load(std::sync::atomic::Ordering::Relaxed);
    let avg_latency_ms = if lat_count > 0 {
        (((lat_sum as f64 / lat_count as f64) / 1000.0) * 100.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(SloStatusDto {
        target_availability_pct: target,
        availability_pct,
        error_budget_remaining_pct,
        total_responses: total,
        errors_5xx: s5,
        avg_latency_ms,
        slo_breached: availability_pct < target,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DbLockSummaryDto {
    pub mode: String,
    pub granted: bool,
    pub count: i64,
}

pub async fn admin_db_lock_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DbLockSummaryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DbLockSummaryDto>(
        r#"
        SELECT mode::text AS mode, granted, COUNT(*)::BIGINT AS count
        FROM pg_locks
        WHERE database = (SELECT oid FROM pg_database WHERE datname = current_database())
        GROUP BY mode, granted
        ORDER BY granted ASC, count DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LatencyPercentilesDto {
    pub sample_count: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub buckets_le_5_25_100_250_1000_inf: [u64; 6],
}

fn estimate_histogram_quantile_ms(counts: &[u64; 6], q: f64) -> f64 {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return 0.0;
    }
    let target = (total as f64 * q).ceil().max(1.0) as u64;
    let upper_ms: [f64; 6] = [5.0, 25.0, 100.0, 250.0, 1000.0, 2500.0];
    let mut cumulative = 0u64;
    for (idx, &c) in counts.iter().enumerate() {
        cumulative += c;
        if cumulative >= target {
            return upper_ms[idx];
        }
    }
    2500.0
}

pub async fn admin_latency_percentiles(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<LatencyPercentilesDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let mut counts = [0u64; 6];
    for (i, b) in state.metrics.latency_buckets.iter().enumerate() {
        counts[i] = b.load(std::sync::atomic::Ordering::Relaxed);
    }
    let total: u64 = counts.iter().sum();

    Ok(Json(LatencyPercentilesDto {
        sample_count: total,
        p50_ms: estimate_histogram_quantile_ms(&counts, 0.50),
        p95_ms: estimate_histogram_quantile_ms(&counts, 0.95),
        p99_ms: estimate_histogram_quantile_ms(&counts, 0.99),
        buckets_le_5_25_100_250_1000_inf: counts,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbTxStatsDto {
    pub xact_commit: i64,
    pub xact_rollback: i64,
    pub rollback_ratio_pct: f64,
    pub deadlocks: i64,
    pub temp_files: i64,
}

pub async fn admin_db_tx_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbTxStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (xact_commit, xact_rollback, deadlocks, temp_files): (i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COALESCE(xact_commit, 0)::BIGINT,
            COALESCE(xact_rollback, 0)::BIGINT,
            COALESCE(deadlocks, 0)::BIGINT,
            COALESCE(temp_files, 0)::BIGINT
        FROM pg_stat_database
        WHERE datname = current_database()
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let total = xact_commit + xact_rollback;
    let rollback_ratio_pct = if total > 0 {
        (((xact_rollback as f64 / total as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(DbTxStatsDto {
        xact_commit,
        xact_rollback,
        rollback_ratio_pct,
        deadlocks,
        temp_files,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PoolHealthDto {
    pub db_connected: bool,
    pub pool_size: u32,
    pub pool_idle: usize,
    pub pool_active: usize,
    pub pool_utilization_pct: f64,
    pub read_replica_connected: bool,
    pub draining: bool,
}

pub async fn admin_pool_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PoolHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let (db_connected, pool_size, pool_idle) = match &state.db {
        Some(p) => (true, p.size(), p.num_idle()),
        None => (false, 0, 0),
    };
    let pool_active = (pool_size as usize).saturating_sub(pool_idle);
    let pool_utilization_pct = if pool_size > 0 {
        (((pool_active as f64 / pool_size as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };
    let read_replica_connected = state
        .metrics
        .read_db
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);

    Ok(Json(PoolHealthDto {
        db_connected,
        pool_size,
        pool_idle,
        pool_active,
        pool_utilization_pct,
        read_replica_connected,
        draining: state.metrics.is_draining(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableIndexCoverageDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub index_usage_pct: f64,
}

pub async fn admin_db_index_coverage(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableIndexCoverageDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableIndexCoverageDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(
                ROUND(100.0 * idx_scan / NULLIF(seq_scan + idx_scan, 0), 2)::FLOAT8,
                100.0
            ) AS index_usage_pct
        FROM pg_stat_user_tables
        WHERE (seq_scan + idx_scan) > 0
        ORDER BY index_usage_pct ASC, n_live_tup DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorRouteDto {
    pub route: String,
    pub requests: u64,
    pub errors_4xx: u64,
    pub errors_5xx: u64,
    pub error_rate_pct: f64,
}

pub async fn admin_error_routes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ErrorRouteDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let mut rows: Vec<ErrorRouteDto> = state
        .metrics
        .top_route_stats(100)
        .into_iter()
        .filter(|r| r.errors_4xx > 0 || r.errors_5xx > 0)
        .map(|r| {
            let errs = r.errors_4xx + r.errors_5xx;
            let error_rate_pct = if r.requests > 0 {
                (((errs as f64 / r.requests as f64) * 10_000.0).round()) / 100.0
            } else {
                0.0
            };
            ErrorRouteDto {
                route: r.route,
                requests: r.requests,
                errors_4xx: r.errors_4xx,
                errors_5xx: r.errors_5xx,
                error_rate_pct,
            }
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.errors_5xx * 1000 + r.errors_4xx));
    rows.truncate(15);
    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbStorageSummaryDto {
    pub total_db_mb: f64,
    pub tables_mb: f64,
    pub indexes_mb: f64,
    pub index_to_table_pct: f64,
}

pub async fn admin_db_storage_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbStorageSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_bytes, tables_bytes, indexes_bytes): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            pg_database_size(current_database())::BIGINT,
            COALESCE(SUM(pg_table_size(relid)), 0)::BIGINT,
            COALESCE(SUM(pg_indexes_size(relid)), 0)::BIGINT
        FROM pg_stat_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let to_mb = |b: i64| ((b as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
    let index_to_table_pct = if tables_bytes > 0 {
        (((indexes_bytes as f64 / tables_bytes as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(DbStorageSummaryDto {
        total_db_mb: to_mb(total_bytes),
        tables_mb: to_mb(tables_bytes),
        indexes_mb: to_mb(indexes_bytes),
        index_to_table_pct,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AppCacheEfficiencyDto {
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_coalesced: u64,
    pub hit_rate_pct: f64,
}

pub async fn admin_app_cache_efficiency(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AppCacheEfficiencyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let hits = state.metrics.cache_hits.load(std::sync::atomic::Ordering::Relaxed);
    let misses = state.metrics.cache_misses.load(std::sync::atomic::Ordering::Relaxed);
    let coalesced = state.metrics.cache_coalesced.load(std::sync::atomic::Ordering::Relaxed);
    let total = hits + misses;
    let hit_rate_pct = if total > 0 {
        (((hits as f64 / total as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };
    Ok(Json(AppCacheEfficiencyDto {
        cache_hits: hits,
        cache_misses: misses,
        cache_coalesced: coalesced,
        hit_rate_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BloatCandidateDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub dead_tuples: i64,
    pub dead_ratio_pct: f64,
}

pub async fn admin_db_top_bloat_candidates(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<BloatCandidateDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BloatCandidateDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_dead_tup, 0)::BIGINT AS dead_tuples,
            COALESCE(
                ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8,
                0.0
            ) AS dead_ratio_pct
        FROM pg_stat_user_tables
        ORDER BY dead_ratio_pct DESC, n_dead_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResetRouteStatsResponse {
    pub cleared_routes: usize,
    pub cleared_slow_samples: usize,
}

pub async fn admin_reset_route_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ResetRouteStatsResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let (cleared_routes, cleared_slow_samples) =
        state.metrics.reset_route_stats_and_slow_endpoints();
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "infra.reset_route_stats",
            "metrics",
            None,
            serde_json::json!({
                "cleared_routes": cleared_routes,
                "cleared_slow_samples": cleared_slow_samples
            }),
            None,
        )
        .await;
    }
    Ok(Json(ResetRouteStatsResponse {
        cleared_routes,
        cleared_slow_samples,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct LongQueryDto {
    pub pid: i32,
    pub state: String,
    pub duration_secs: f64,
    pub query_preview: String,
}

pub async fn admin_db_long_queries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<LongQueryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, LongQueryDto>(
        r#"
        SELECT
            pid,
            COALESCE(state, 'unknown') AS state,
            COALESCE(ROUND(EXTRACT(EPOCH FROM (NOW() - query_start))::NUMERIC, 2)::FLOAT8, 0.0) AS duration_secs,
            LEFT(COALESCE(query, ''), 120) AS query_preview
        FROM pg_stat_activity
        WHERE datname = current_database()
          AND state = 'active'
          AND pid <> pg_backend_pid()
          AND query_start < NOW() - INTERVAL '1 second'
        ORDER BY duration_secs DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SreHealthDigestDto {
    pub status: &'static str,
    pub uptime_seconds: u64,
    pub availability_pct: f64,
    pub pool_utilization_pct: f64,
    pub outbox_pending: i64,
    pub maintenance_mode: bool,
    pub kafka_circuit: &'static str,
    pub storage_circuit: &'static str,
    pub mailer_circuit: &'static str,
}

pub async fn admin_infra_health_digest(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SreHealthDigestDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let availability_pct = if total > 0 {
        ((((total - s5) as f64 / total as f64) * 100_000.0).round()) / 1000.0
    } else {
        100.0
    };
    let (pool_size, pool_utilization_pct, outbox_pending) = match &state.db {
        Some(p) => {
            let sz = p.size();
            let active = (sz as usize).saturating_sub(p.num_idle());
            let util = if sz > 0 {
                (((active as f64 / sz as f64) * 10_000.0).round()) / 100.0
            } else {
                0.0
            };
            let pend: i64 =
                sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM outbox_events WHERE status = 'pending'")
                    .fetch_one(p)
                    .await
                    .unwrap_or(0);
            (sz, util, pend)
        }
        None => (0, 0.0, 0),
    };
    let maintenance = state.metrics.is_maintenance_mode();
    let status = if maintenance {
        "maintenance"
    } else if availability_pct < 99.9 || (pool_size >= 4 && pool_utilization_pct > 90.0) {
        "degraded"
    } else {
        "healthy"
    };

    Ok(Json(SreHealthDigestDto {
        status,
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        availability_pct,
        pool_utilization_pct,
        outbox_pending,
        maintenance_mode: maintenance,
        kafka_circuit: state.metrics.kafka_cb.state_label(),
        storage_circuit: state.metrics.storage_cb.state_label(),
        mailer_circuit: state.metrics.mailer_cb.state_label(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MigrationHistoryDto {
    pub version: i64,
    pub description: String,
    pub success: bool,
    pub execution_time_ms: i64,
    pub installed_on: DateTime<Utc>,
}

pub async fn admin_db_migration_history(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MigrationHistoryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MigrationHistoryDto>(
        r#"
        SELECT
            version,
            description,
            success,
            (execution_time / 1000000)::BIGINT AS execution_time_ms,
            installed_on
        FROM _sqlx_migrations
        ORDER BY version DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RateLimitPolicyDto {
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub max_body_limit_bytes: usize,
    pub slow_budget_ms: u64,
    pub login_lockout_window_secs: u64,
    pub webhook_replay_window_secs: u64,
}

pub async fn admin_rate_limit_policy(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RateLimitPolicyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(RateLimitPolicyDto {
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        max_body_limit_bytes: 5 * 1024 * 1024,
        slow_budget_ms: crate::state::SLOW_ENDPOINT_BUDGET_MS,
        login_lockout_window_secs: 900,
        webhook_replay_window_secs: 600,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableAutovacuumPressureDto {
    pub table_name: String,
    pub n_live_tup: i64,
    pub n_dead_tup: i64,
    pub dead_tuple_pct: f64,
    pub autovacuum_count: i64,
    pub last_autovacuum: Option<DateTime<Utc>>,
}

pub async fn admin_db_autovacuum_pressure(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableAutovacuumPressureDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableAutovacuumPressureDto>(
        r#"
        SELECT
            relname::TEXT AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS n_live_tup,
            COALESCE(n_dead_tup, 0)::BIGINT AS n_dead_tup,
            COALESCE(ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8, 0.0) AS dead_tuple_pct,
            COALESCE(autovacuum_count, 0)::BIGINT AS autovacuum_count,
            last_autovacuum
        FROM pg_stat_user_tables
        ORDER BY n_dead_tup DESC, n_live_tup DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSeqScanAuditDto {
    pub table_name: String,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub seq_scan_pct: f64,
    pub seq_tup_read: i64,
    pub n_live_tup: i64,
}

pub async fn admin_db_seq_scan_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableSeqScanAuditDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableSeqScanAuditDto>(
        r#"
        SELECT
            relname::TEXT AS table_name,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(ROUND(100.0 * seq_scan / NULLIF(seq_scan + idx_scan, 0), 2)::FLOAT8, 0.0) AS seq_scan_pct,
            COALESCE(seq_tup_read, 0)::BIGINT AS seq_tup_read,
            COALESCE(n_live_tup, 0)::BIGINT AS n_live_tup
        FROM pg_stat_user_tables
        ORDER BY seq_tup_read DESC, seq_scan DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
