use axum::{
    Json, Router,
    extract::{Multipart, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_check))
        .route("/metrics", get(runtime_metrics))
        .route("/metrics/prometheus", get(prometheus_metrics))
        .route("/api/v1/system/outbox", get(list_outbox_events))
        .route("/api/v1/uploads/product-image", post(upload_product_image))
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
    pub kafka_consumed: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub outbox_pending: i64,
    pub db_connected: bool,
    pub redis_connected: bool,
    pub kafka_connected: bool,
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
        Some(pool) => match sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool).await {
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
    let (uptime_seconds, total_requests, outbox_published, kafka_consumed, cache_hits, cache_misses) =
        state.metrics.snapshot();
    let outbox_pending = match &state.db {
        Some(pool) => sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM outbox_events WHERE status = 'pending'",
        )
        .fetch_one(pool)
        .await
        .unwrap_or(0),
        None => 0,
    };

    Json(MetricsResponse {
        service: "marketplace-api",
        uptime_seconds,
        total_requests,
        outbox_published,
        kafka_consumed,
        cache_hits,
        cache_misses,
        outbox_pending,
        db_connected: state.db.is_some(),
        redis_connected: state.redis.is_some(),
        kafka_connected: state.kafka.is_some(),
    })
}

pub async fn prometheus_metrics(State(state): State<AppState>) -> impl IntoResponse {
    let (uptime, requests, outbox_pub, kafka_cons, hits, misses) = state.metrics.snapshot();
    let body = format!(
        "# HELP marketplace_uptime_seconds API uptime in seconds\n\
         # TYPE marketplace_uptime_seconds gauge\n\
         marketplace_uptime_seconds {uptime}\n\
         # HELP marketplace_http_requests_total Total HTTP requests handled\n\
         # TYPE marketplace_http_requests_total counter\n\
         marketplace_http_requests_total {requests}\n\
         # HELP marketplace_outbox_published_total Outbox events published to Kafka\n\
         # TYPE marketplace_outbox_published_total counter\n\
         marketplace_outbox_published_total {outbox_pub}\n\
         # HELP marketplace_kafka_consumed_total Kafka events consumed idempotently\n\
         # TYPE marketplace_kafka_consumed_total counter\n\
         marketplace_kafka_consumed_total {kafka_cons}\n\
         # HELP marketplace_redis_cache_hits_total Catalog Redis cache hits\n\
         # TYPE marketplace_redis_cache_hits_total counter\n\
         marketplace_redis_cache_hits_total {hits}\n\
         # HELP marketplace_redis_cache_misses_total Catalog Redis cache misses\n\
         # TYPE marketplace_redis_cache_misses_total counter\n\
         marketplace_redis_cache_misses_total {misses}\n"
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
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            let file_name = field.file_name().unwrap_or("image.bin").to_string();
            let ext = file_name.rsplit('.').next().unwrap_or("bin");
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("failed reading file: {e}")))?;

            let object_key = format!("products/{}.{}", Uuid::now_v7(), ext);
            let url = state
                .storage
                .upload_bytes(&object_key, &content_type, bytes.to_vec())
                .await
                .map_err(AppError::Internal)?;

            return Ok((StatusCode::CREATED, Json(UploadResponse { object_key, url })));
        }
    }

    Err(AppError::BadRequest(
        "multipart field 'file' is required".to_string(),
    ))
}
