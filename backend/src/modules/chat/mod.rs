use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::IntoResponse,
    routing::get,
};
use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{AuthUser, decode_access_token},
    error::AppError,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/orders/{id}/messages",
            get(list_order_messages).post(post_order_message),
        )
        .route("/ws/orders/{id}/chat", get(order_chat_ws))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderMessageDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub sender_id: Uuid,
    pub sender_name: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PostMessageRequest {
    pub body: String,
}

#[derive(Debug, Deserialize)]
pub struct WsAuthQuery {
    pub token: String,
}

async fn ensure_order_participant(
    pool: &sqlx::PgPool,
    order_id: Uuid,
    user_id: Uuid,
    role: &str,
) -> Result<(), AppError> {
    let info: Option<(Uuid, Uuid)> = sqlx::query_as(
        r#"
        SELECT o.buyer_id, s.owner_id
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;

    let (buyer_id, seller_id) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;

    if user_id != buyer_id && user_id != seller_id && role != "admin" {
        return Err(AppError::Forbidden(
            "only the buyer or shop owner may access this order chat".to_string(),
        ));
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/v1/orders/{id}/messages",
    tag = "Chat",
    params(("id" = Uuid, Path, description = "Order ID")),
    responses((status = 200, description = "Order chat message history", body = [OrderMessageDto]))
)]
pub async fn list_order_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<Vec<OrderMessageDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    ensure_order_participant(pool, order_id, auth.user_id, &auth.role).await?;

    let msgs = sqlx::query_as::<_, OrderMessageDto>(
        r#"
        SELECT m.id, m.order_id, m.sender_id, u.display_name AS sender_name, m.body, m.created_at
        FROM order_messages m
        JOIN users u ON u.id = m.sender_id
        WHERE m.order_id = $1
        ORDER BY m.created_at ASC
        LIMIT 100
        "#,
    )
    .bind(order_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(msgs))
}

#[utoipa::path(
    post,
    path = "/api/v1/orders/{id}/messages",
    tag = "Chat",
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = PostMessageRequest,
    responses((status = 201, description = "Chat message sent", body = OrderMessageDto))
)]
pub async fn post_order_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<PostMessageRequest>,
) -> Result<(StatusCode, Json<OrderMessageDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let body = payload.body.trim().to_string();
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "message body cannot be empty".to_string(),
        ));
    }

    ensure_order_participant(pool, order_id, auth.user_id, &auth.role).await?;

    let msg_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO order_messages (id, order_id, sender_id, body) VALUES ($1, $2, $3, $4)",
    )
    .bind(msg_id)
    .bind(order_id)
    .bind(auth.user_id)
    .bind(&body)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, OrderMessageDto>(
        r#"
        SELECT m.id, m.order_id, m.sender_id, u.display_name AS sender_name, m.body, m.created_at
        FROM order_messages m
        JOIN users u ON u.id = m.sender_id
        WHERE m.id = $1
        "#,
    )
    .bind(msg_id)
    .fetch_one(pool)
    .await?;

    if let Ok(json_str) = serde_json::to_string(&dto) {
        let _ = state.chat_hub.sender_for(order_id).send(json_str);
    }

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn order_chat_ws(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(order_id): Path<Uuid>,
    Query(query): Query<WsAuthQuery>,
) -> Result<impl IntoResponse, AppError> {
    let claims = decode_access_token(&query.token, &state.config.jwt_secret)?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    ensure_order_participant(pool, order_id, claims.sub, &claims.role).await?;

    Ok(ws.on_upgrade(move |socket| handle_ws(socket, state, order_id, claims.sub)))
}

async fn handle_ws(socket: WebSocket, state: AppState, order_id: Uuid, user_id: Uuid) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let tx = state.chat_hub.sender_for(order_id);
    let mut rx = tx.subscribe();

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if ws_tx.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(Message::Text(text))) = ws_rx.next().await {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(pool) = &state.db {
            let msg_id = Uuid::now_v7();
            if sqlx::query(
                "INSERT INTO order_messages (id, order_id, sender_id, body) VALUES ($1, $2, $3, $4)",
            )
            .bind(msg_id)
            .bind(order_id)
            .bind(user_id)
            .bind(trimmed)
            .execute(pool)
            .await
            .is_ok()
                && let Ok(dto) = sqlx::query_as::<_, OrderMessageDto>(
                    r#"
                    SELECT m.id, m.order_id, m.sender_id, u.display_name AS sender_name, m.body, m.created_at
                    FROM order_messages m
                    JOIN users u ON u.id = m.sender_id
                    WHERE m.id = $1
                    "#,
                )
                .bind(msg_id)
                .fetch_one(pool)
                .await
                && let Ok(json_str) = serde_json::to_string(&dto)
            {
                let _ = tx.send(json_str);
            }
        }
    }

    send_task.abort();
}
