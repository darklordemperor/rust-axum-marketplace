//! `commerce::analytics` — modular handlers and DTOs.

use super::*;

pub async fn get_top_search_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TopSearchAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let top_queries = sqlx::query_as::<_, SearchTermStatDto>(
        r#"
        SELECT query, COUNT(*)::BIGINT AS search_count, COALESCE(AVG(result_count)::BIGINT, 0) AS avg_results
        FROM search_logs
        GROUP BY query
        ORDER BY search_count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let zero_result_gaps = sqlx::query_as::<_, SearchTermStatDto>(
        r#"
        SELECT query, COUNT(*)::BIGINT AS search_count, 0::BIGINT AS avg_results
        FROM search_logs
        WHERE result_count = 0
        GROUP BY query
        ORDER BY search_count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(TopSearchAnalyticsDto {
        top_queries,
        zero_result_gaps,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct FeatureFlagDto {
    pub key: String,
    pub enabled: bool,
    pub description: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFeatureFlagRequest {
    pub enabled: bool,
}

pub async fn list_feature_flags(
    State(state): State<AppState>,
) -> Result<Json<Vec<FeatureFlagDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, FeatureFlagDto>(
        "SELECT key, enabled, description, updated_at FROM feature_flags ORDER BY key ASC",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn update_feature_flag(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(key): Path<String>,
    Json(payload): Json<UpdateFeatureFlagRequest>,
) -> Result<Json<FeatureFlagDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, FeatureFlagDto>(
        "UPDATE feature_flags SET enabled = $1, updated_at = NOW() WHERE key = $2 RETURNING key, enabled, description, updated_at",
    )
    .bind(payload.enabled)
    .bind(key.trim())
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("feature flag not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "feature_flag.updated",
        "feature_flag",
        None,
        serde_json::json!({ "key": row.key, "enabled": row.enabled }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SupportTicketDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub subject: String,
    pub category: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTicketRequest {
    pub subject: String,
    #[serde(default = "default_ticket_category")]
    pub category: String,
    pub message: String,
}

pub(super) fn default_ticket_category() -> String {
    "general".to_string()
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TicketMessageDto {
    pub id: Uuid,
    pub ticket_id: Uuid,
    pub sender_id: Uuid,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddTicketMessageRequest {
    pub body: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTicketStatusRequest {
    pub status: String,
}

pub async fn list_tickets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SupportTicketDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = if auth.role == "admin" {
        sqlx::query_as::<_, SupportTicketDto>(
            "SELECT id, user_id, subject, category, status, created_at, updated_at FROM support_tickets ORDER BY updated_at DESC LIMIT 50",
        )
        .fetch_all(&pool)
        .await?
    } else {
        sqlx::query_as::<_, SupportTicketDto>(
            "SELECT id, user_id, subject, category, status, created_at, updated_at FROM support_tickets WHERE user_id = $1 ORDER BY updated_at DESC LIMIT 50",
        )
        .bind(auth.user_id)
        .fetch_all(&pool)
        .await?
    };

    Ok(Json(rows))
}

pub async fn create_ticket(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<SupportTicketDto>), AppError> {
    let subject = payload.subject.trim().to_string();
    let msg = payload.message.trim().to_string();
    if subject.len() < 3 || msg.len() < 3 {
        return Err(AppError::BadRequest(
            "subject and initial message must be at least 3 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let ticket_id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    let dto = sqlx::query_as::<_, SupportTicketDto>(
        r#"
        INSERT INTO support_tickets (id, user_id, subject, category, status)
        VALUES ($1, $2, $3, $4, 'open')
        RETURNING id, user_id, subject, category, status, created_at, updated_at
        "#,
    )
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&subject)
    .bind(payload.category.trim())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO ticket_messages (id, ticket_id, sender_id, body) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&msg)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_ticket_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
) -> Result<Json<Vec<TicketMessageDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM support_tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&pool)
            .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("cannot view this ticket".to_string()));
    }

    let rows = sqlx::query_as::<_, TicketMessageDto>(
        "SELECT id, ticket_id, sender_id, body, created_at FROM ticket_messages WHERE ticket_id = $1 ORDER BY created_at ASC",
    )
    .bind(ticket_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_ticket_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(payload): Json<AddTicketMessageRequest>,
) -> Result<(StatusCode, Json<TicketMessageDto>), AppError> {
    let body = payload.body.trim().to_string();
    if body.is_empty() {
        return Err(AppError::BadRequest("message body is required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM support_tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(pool)
            .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("cannot reply to this ticket".to_string()));
    }

    let dto = sqlx::query_as::<_, TicketMessageDto>(
        "INSERT INTO ticket_messages (id, ticket_id, sender_id, body) VALUES ($1, $2, $3, $4) RETURNING id, ticket_id, sender_id, body, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&body)
    .fetch_one(pool)
    .await?;

    let _ = sqlx::query("UPDATE support_tickets SET updated_at = NOW() WHERE id = $1")
        .bind(ticket_id)
        .execute(pool)
        .await;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_update_ticket_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(payload): Json<UpdateTicketStatusRequest>,
) -> Result<Json<SupportTicketDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if !matches!(st.as_str(), "open" | "in_progress" | "resolved" | "closed") {
        return Err(AppError::BadRequest(
            "status must be open, in_progress, resolved, or closed".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SupportTicketDto>(
        "UPDATE support_tickets SET status = $1, updated_at = NOW() WHERE id = $2 RETURNING id, user_id, subject, category, status, created_at, updated_at",
    )
    .bind(&st)
    .bind(ticket_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WebhookHealthSummaryDto {
    pub active_webhooks: i64,
    pub disabled_webhooks: i64,
    pub total_deliveries: i64,
    pub success_rate_pct: f64,
    pub avg_latency_ms: i64,
    pub supported_events: Vec<&'static str>,
}

pub async fn get_webhook_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WebhookHealthSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_webhooks, disabled_webhooks): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE w.is_active = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE w.is_active = FALSE)::BIGINT
        FROM shop_webhooks w
        JOIN shops s ON s.id = w.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let (total_deliveries, succeeded, avg_latency_ms): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(d.id)::BIGINT,
            COUNT(d.id) FILTER (WHERE d.status_code BETWEEN 200 AND 299)::BIGINT,
            COALESCE(AVG(d.latency_ms)::BIGINT, 0)
        FROM webhook_deliveries d
        JOIN shop_webhooks w ON w.id = d.webhook_id
        JOIN shops s ON s.id = w.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let success_rate_pct = if total_deliveries > 0 {
        ((succeeded as f64 / total_deliveries as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(WebhookHealthSummaryDto {
        active_webhooks,
        disabled_webhooks,
        total_deliveries,
        success_rate_pct,
        avg_latency_ms,
        supported_events: vec![
            "order.created",
            "order.shipped",
            "order.cancelled",
            "webhook.test",
        ],
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct StorefrontBannerDto {
    pub id: Uuid,
    pub title: String,
    pub subtitle: String,
    pub cta_label: String,
    pub cta_url: String,
    pub position: i32,
    pub is_active: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBannerRequest {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_cta_label")]
    pub cta_label: String,
    #[serde(default = "default_cta_url")]
    pub cta_url: String,
    #[serde(default)]
    pub position: i32,
}

pub(super) fn default_cta_label() -> String {
    "Shop Now".to_string()
}

pub(super) fn default_cta_url() -> String {
    "/".to_string()
}

pub async fn list_active_banners(
    State(state): State<AppState>,
) -> Result<Json<Vec<StorefrontBannerDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, StorefrontBannerDto>(
        "SELECT id, title, subtitle, cta_label, cta_url, position, is_active FROM storefront_banners WHERE is_active = TRUE ORDER BY position ASC, created_at DESC LIMIT 10",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_banner(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateBannerRequest>,
) -> Result<(StatusCode, Json<StorefrontBannerDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let title = payload.title.trim().to_string();
    if title.len() < 3 {
        return Err(AppError::BadRequest(
            "banner title must be at least 3 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, StorefrontBannerDto>(
        r#"
        INSERT INTO storefront_banners (id, title, subtitle, cta_label, cta_url, position, is_active)
        VALUES ($1, $2, $3, $4, $5, $6, TRUE)
        RETURNING id, title, subtitle, cta_label, cta_url, position, is_active
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&title)
    .bind(payload.subtitle.trim())
    .bind(payload.cta_label.trim())
    .bind(payload.cta_url.trim())
    .bind(payload.position)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_banner(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(banner_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM storefront_banners WHERE id = $1")
        .bind(banner_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MyVoucherDto {
    pub id: Uuid,
    pub code: String,
    pub discount_type: String,
    pub discount_percent: i16,
    pub fixed_discount_cents: i64,
    pub is_private: bool,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn list_my_vouchers(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MyVoucherDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MyVoucherDto>(
        r#"
        SELECT
            id,
            code,
            discount_type,
            discount_percent,
            fixed_discount_cents,
            (assigned_user_id IS NOT NULL) AS is_private,
            expires_at
        FROM coupons
        WHERE is_active = TRUE
          AND (expires_at IS NULL OR expires_at > NOW())
          AND (assigned_user_id IS NULL OR assigned_user_id = $1)
        ORDER BY is_private DESC, created_at DESC
        LIMIT 25
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ContentReportDto {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_type: String,
    pub target_id: Uuid,
    pub reason: String,
    pub status: String,
    pub resolution_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateContentReportRequest {
    pub target_type: String,
    pub target_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveContentReportRequest {
    pub status: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn create_content_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateContentReportRequest>,
) -> Result<(StatusCode, Json<ContentReportDto>), AppError> {
    let target_type = payload.target_type.trim().to_lowercase();
    if target_type != "product" && target_type != "review" {
        return Err(AppError::BadRequest(
            "target_type must be 'product' or 'review'".to_string(),
        ));
    }
    let reason = payload.reason.trim().to_string();
    if reason.len() < 4 {
        return Err(AppError::BadRequest(
            "reason must be at least 4 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ContentReportDto>(
        r#"
        INSERT INTO content_reports (id, reporter_id, target_type, target_id, reason, status)
        VALUES ($1, $2, $3, $4, $5, 'open')
        RETURNING id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&target_type)
    .bind(payload.target_id)
    .bind(&reason)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_content_reports(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ContentReportDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ContentReportDto>(
        "SELECT id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at FROM content_reports ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_resolve_content_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(report_id): Path<Uuid>,
    Json(payload): Json<ResolveContentReportRequest>,
) -> Result<Json<ContentReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let status = payload.status.trim().to_lowercase();
    if status != "dismissed" && status != "action_taken" {
        return Err(AppError::BadRequest(
            "status must be 'dismissed' or 'action_taken'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ContentReportDto>(
        r#"
        UPDATE content_reports
        SET status = $1, resolution_note = $2, resolved_by = $3, resolved_at = NOW()
        WHERE id = $4
        RETURNING id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at
        "#,
    )
    .bind(&status)
    .bind(payload.resolution_note.trim())
    .bind(auth.user_id)
    .bind(report_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("content report not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "moderation.report_resolved",
        "content_report",
        Some(report_id),
        serde_json::json!({ "status": status }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExecutiveSummaryDto {
    pub total_users: i64,
    pub active_shops: i64,
    pub active_products: i64,
    pub gmv_30d_cents: i64,
    pub open_disputes: i64,
    pub open_tickets: i64,
    pub open_reports: i64,
}

pub async fn get_executive_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ExecutiveSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let total_users: i64 = sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM users")
        .fetch_one(&pool)
        .await?;
    let active_shops: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM shops WHERE status = 'active'")
            .fetch_one(&pool)
            .await?;
    let active_products: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM products WHERE is_active = TRUE")
            .fetch_one(&pool)
            .await?;
    let gmv_30d_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(subtotal_cents), 0)::BIGINT FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - INTERVAL '30 days'",
    )
    .fetch_one(&pool)
    .await?;
    let open_disputes: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM order_disputes WHERE status = 'open'")
            .fetch_one(&pool)
            .await?;
    let open_tickets: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM support_tickets WHERE status IN ('open', 'in_progress')",
    )
    .fetch_one(&pool)
    .await?;
    let open_reports: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM content_reports WHERE status = 'open'")
            .fetch_one(&pool)
            .await?;

    Ok(Json(ExecutiveSummaryDto {
        total_users,
        active_shops,
        active_products,
        gmv_30d_cents,
        open_disputes,
        open_tickets,
        open_reports,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductAuctionDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub start_price_cents: i64,
    pub current_price_cents: i64,
    pub min_increment_cents: i64,
    pub highest_bidder_id: Option<Uuid>,
    pub ends_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAuctionRequest {
    pub product_id: Uuid,
    pub start_price_cents: i64,
    #[serde(default = "default_bid_inc")]
    pub min_increment_cents: i64,
    #[serde(default = "default_auction_hours")]
    pub duration_hours: i64,
}

pub(super) fn default_bid_inc() -> i64 {
    1000
}

pub(super) fn default_auction_hours() -> i64 {
    24
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PlaceBidRequest {
    pub amount_cents: i64,
}

pub async fn list_auctions(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProductAuctionDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductAuctionDto>(
        r#"
        SELECT a.id, a.shop_id, a.product_id, p.title AS product_title,
               a.start_price_cents, a.current_price_cents, a.min_increment_cents,
               a.highest_bidder_id, a.ends_at, a.status
        FROM product_auctions a
        JOIN products p ON p.id = a.product_id
        WHERE a.status = 'active' AND a.ends_at > NOW()
        ORDER BY a.ends_at ASC
        LIMIT 25
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_auction(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAuctionRequest>,
) -> Result<(StatusCode, Json<ProductAuctionDto>), AppError> {
    auth.require_seller_or_admin()?;
    if payload.start_price_cents <= 0 || payload.min_increment_cents <= 0 {
        return Err(AppError::BadRequest(
            "start_price_cents and min_increment_cents must be positive".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let prod: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT p.shop_id, s.owner_id, p.title FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(payload.product_id)
    .fetch_optional(pool)
    .await?;
    let (shop_id, owner_id, product_title) =
        prod.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let id = Uuid::now_v7();
    let ends_at = Utc::now() + chrono::Duration::hours(payload.duration_hours.clamp(1, 168));
    sqlx::query(
        r#"
        INSERT INTO product_auctions (id, shop_id, product_id, start_price_cents, current_price_cents, min_increment_cents, ends_at, status)
        VALUES ($1, $2, $3, $4, $4, $5, $6, 'active')
        "#,
    )
    .bind(id)
    .bind(shop_id)
    .bind(payload.product_id)
    .bind(payload.start_price_cents)
    .bind(payload.min_increment_cents)
    .bind(ends_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProductAuctionDto {
            id,
            shop_id,
            product_id: payload.product_id,
            product_title,
            start_price_cents: payload.start_price_cents,
            current_price_cents: payload.start_price_cents,
            min_increment_cents: payload.min_increment_cents,
            highest_bidder_id: None,
            ends_at,
            status: "active".to_string(),
        }),
    ))
}

pub async fn place_auction_bid(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(auction_id): Path<Uuid>,
    Json(payload): Json<PlaceBidRequest>,
) -> Result<Json<ProductAuctionDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT current_price_cents, min_increment_cents, ends_at, status FROM product_auctions WHERE id = $1 FOR UPDATE",
    )
    .bind(auction_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (cur_price, min_inc, ends_at, status) =
        row.ok_or_else(|| AppError::NotFound("auction not found".to_string()))?;
    if status != "active" || ends_at <= Utc::now() {
        return Err(AppError::Conflict("auction has already ended".to_string()));
    }
    let min_allowed = cur_price + min_inc;
    if payload.amount_cents < min_allowed {
        return Err(AppError::BadRequest(format!(
            "bid must be at least {min_allowed} cents"
        )));
    }

    sqlx::query(
        "INSERT INTO auction_bids (id, auction_id, bidder_id, amount_cents) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(auction_id)
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE product_auctions SET current_price_cents = $1, highest_bidder_id = $2 WHERE id = $3",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .bind(auction_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let dto = sqlx::query_as::<_, ProductAuctionDto>(
        r#"
        SELECT a.id, a.shop_id, a.product_id, p.title AS product_title,
               a.start_price_cents, a.current_price_cents, a.min_increment_cents,
               a.highest_bidder_id, a.ends_at, a.status
        FROM product_auctions a
        JOIN products p ON p.id = a.product_id
        WHERE a.id = $1
        "#,
    )
    .bind(auction_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SubscriptionDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub quantity: i32,
    pub interval_days: i32,
    pub status: String,
    pub next_run_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSubscriptionRequest {
    pub product_id: Uuid,
    #[serde(default = "default_sub_qty")]
    pub quantity: i32,
    #[serde(default = "default_sub_days")]
    pub interval_days: i32,
}

pub(super) fn default_sub_qty() -> i32 {
    1
}

pub(super) fn default_sub_days() -> i32 {
    30
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSubscriptionRequest {
    pub status: String,
}

pub async fn list_my_subscriptions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SubscriptionDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SubscriptionDto>(
        r#"
        SELECT s.id, s.product_id, p.title AS product_title, s.quantity, s.interval_days, s.status, s.next_run_at
        FROM product_subscriptions s
        JOIN products p ON p.id = s.product_id
        WHERE s.user_id = $1
        ORDER BY s.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_subscription(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSubscriptionRequest>,
) -> Result<(StatusCode, Json<SubscriptionDto>), AppError> {
    if payload.quantity <= 0 || !(7..=180).contains(&payload.interval_days) {
        return Err(AppError::BadRequest(
            "quantity must be positive and interval_days between 7 and 180".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let title: Option<String> = sqlx::query_scalar("SELECT title FROM products WHERE id = $1")
        .bind(payload.product_id)
        .fetch_optional(pool)
        .await?;
    let product_title = title.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let id = Uuid::now_v7();
    let next_run_at = Utc::now() + chrono::Duration::days(i64::from(payload.interval_days));
    sqlx::query(
        "INSERT INTO product_subscriptions (id, user_id, product_id, quantity, interval_days, status, next_run_at) VALUES ($1, $2, $3, $4, $5, 'active', $6)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.product_id)
    .bind(payload.quantity)
    .bind(payload.interval_days)
    .bind(next_run_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(SubscriptionDto {
            id,
            product_id: payload.product_id,
            product_title,
            quantity: payload.quantity,
            interval_days: payload.interval_days,
            status: "active".to_string(),
            next_run_at,
        }),
    ))
}

