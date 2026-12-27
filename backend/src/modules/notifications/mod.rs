use std::{convert::Infallible, time::Duration};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
    routing::{get, patch, post},
};
use chrono::{DateTime, Utc};
use futures_util::stream::{self, Stream};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    auth::{AuthUser, decode_access_token},
    error::AppError,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/notifications", get(list_notifications))
        .route("/api/v1/notifications/stream", get(stream_notifications))
        .route("/api/v1/notifications/read-all", post(mark_all_read))
        .route("/api/v1/notifications/{id}/read", patch(mark_read))
        .route(
            "/api/v1/notifications/preferences",
            get(get_notification_prefs).put(update_notification_prefs),
        )
        .route(
            "/api/v1/admin/notifications/broadcast",
            post(admin_broadcast_notification),
        )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct NotificationQuery {
    pub limit: Option<i64>,
    pub cursor: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    pub token: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct NotificationDto {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub kind: String,
    pub is_read: bool,
    pub created_at: DateTime<Utc>,
}

#[utoipa::path(
    get,
    path = "/api/v1/notifications",
    tag = "Notifications",
    params(NotificationQuery),
    responses((status = 200, description = "Cursor-paginated user notifications fed by outbox/Kafka", body = [NotificationDto]))
)]
pub async fn list_notifications(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<NotificationQuery>,
) -> Result<(HeaderMap, Json<Vec<NotificationDto>>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = query.limit.unwrap_or(30).clamp(1, 100);
    let mut items = sqlx::query_as::<_, NotificationDto>(
        r#"
        SELECT id, title, body, kind, is_read, created_at
        FROM notifications
        WHERE user_id = $1
          AND ($2::uuid IS NULL OR id < $2)
        ORDER BY id DESC
        LIMIT $3
        "#,
    )
    .bind(auth.user_id)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(pool)
    .await?;

    let mut headers = HeaderMap::new();
    if items.len() as i64 > limit {
        items.truncate(limit as usize);
        if let Some(last) = items.last()
            && let Ok(val) = HeaderValue::from_str(&last.id.to_string())
        {
            headers.insert("x-next-cursor", val);
        }
    }

    Ok((headers, Json(items)))
}

pub async fn stream_notifications(
    State(state): State<AppState>,
    Query(query): Query<StreamQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, AppError> {
    let claims = decode_access_token(&query.token, &state.config.jwt_secret)?;
    if let Some(redis) = &state.redis
        && redis.is_jti_revoked(&claims.jti.to_string()).await
    {
        return Err(AppError::Unauthorized("token has been revoked".to_string()));
    }

    let rx = state.notification_hub.sender_for(claims.sub).subscribe();
    let stream = stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(payload) => {
                    let event = Event::default().event("notification").data(payload);
                    return Some((Ok(event), rx));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    Ok(Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    ))
}

#[utoipa::path(
    patch,
    path = "/api/v1/notifications/{id}/read",
    tag = "Notifications",
    params(("id" = Uuid, Path, description = "Notification ID")),
    responses((status = 204, description = "Marked as read"))
)]
pub async fn mark_read(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("UPDATE notifications SET is_read = TRUE WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/notifications/read-all",
    tag = "Notifications",
    responses((status = 204, description = "All notifications marked read"))
)]
pub async fn mark_all_read(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("UPDATE notifications SET is_read = TRUE WHERE user_id = $1")
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct NotificationPrefsDto {
    pub order_updates: bool,
    pub price_drops: bool,
    pub back_in_stock: bool,
    pub promotions: bool,
}

pub async fn get_notification_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<NotificationPrefsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, NotificationPrefsDto>(
        "SELECT order_updates, price_drops, back_in_stock, promotions FROM user_notification_prefs WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(NotificationPrefsDto {
        order_updates: true,
        price_drops: true,
        back_in_stock: true,
        promotions: true,
    });

    Ok(Json(row))
}

pub async fn update_notification_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<NotificationPrefsDto>,
) -> Result<Json<NotificationPrefsDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, NotificationPrefsDto>(
        r#"
        INSERT INTO user_notification_prefs (user_id, order_updates, price_drops, back_in_stock, promotions, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            order_updates = EXCLUDED.order_updates,
            price_drops = EXCLUDED.price_drops,
            back_in_stock = EXCLUDED.back_in_stock,
            promotions = EXCLUDED.promotions,
            updated_at = NOW()
        RETURNING order_updates, price_drops, back_in_stock, promotions
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.order_updates)
    .bind(payload.price_drops)
    .bind(payload.back_in_stock)
    .bind(payload.promotions)
    .fetch_one(pool)
    .await?;

    Ok(Json(row))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BroadcastNotificationRequest {
    #[serde(default = "default_broadcast_role")]
    pub target_role: String,
    pub title: String,
    pub body: String,
}

fn default_broadcast_role() -> String {
    "all".to_string()
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BroadcastNotificationResponse {
    pub recipients_count: u64,
}

pub async fn admin_broadcast_notification(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BroadcastNotificationRequest>,
) -> Result<Json<BroadcastNotificationResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let title = payload.title.trim().to_string();
    let body = payload.body.trim().to_string();
    if title.len() < 2 || body.len() < 2 {
        return Err(AppError::BadRequest(
            "title and body are required".to_string(),
        ));
    }
    let role_filter = payload.target_role.trim().to_lowercase();
    if !matches!(role_filter.as_str(), "all" | "buyer" | "seller") {
        return Err(AppError::BadRequest(
            "target_role must be all, buyer, or seller".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let user_ids: Vec<Uuid> = if role_filter == "all" {
        sqlx::query_scalar("SELECT id FROM users WHERE is_suspended = FALSE LIMIT 1000")
            .fetch_all(pool)
            .await?
    } else {
        sqlx::query_scalar(
            "SELECT id FROM users WHERE role = $1 AND is_suspended = FALSE LIMIT 1000",
        )
        .bind(&role_filter)
        .fetch_all(pool)
        .await?
    };

    let mut inserted = 0u64;
    for uid in &user_ids {
        if sqlx::query(
            "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'broadcast')",
        )
        .bind(Uuid::now_v7())
        .bind(uid)
        .bind(&title)
        .bind(&body)
        .execute(pool)
        .await
        .is_ok()
        {
            inserted += 1;
        }
    }

    crate::modules::commerce::record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "notifications.broadcast",
        "notification",
        None,
        serde_json::json!({ "target_role": role_filter, "recipients": inserted }),
        None,
    )
    .await;

    Ok(Json(BroadcastNotificationResponse {
        recipients_count: inserted,
    }))
}
