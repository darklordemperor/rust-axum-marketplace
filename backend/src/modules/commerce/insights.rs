//! `commerce::insights` — modular handlers and DTOs.

use super::*;

pub async fn get_payment_methods_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PaymentMethodsAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (
        total_checkouts,
        paid_checkouts,
        wallet_assisted_checkouts,
        coupon_assisted_checkouts,
        total_wallet_used_cents,
        total_coupon_discount_cents,
    ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE payment_status = 'paid')::BIGINT,
            COUNT(*) FILTER (WHERE wallet_used_cents > 0)::BIGINT,
            COUNT(*) FILTER (WHERE coupon_code IS NOT NULL)::BIGINT,
            COALESCE(SUM(wallet_used_cents), 0)::BIGINT,
            COALESCE(SUM(discount_cents), 0)::BIGINT
        FROM checkouts
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(PaymentMethodsAnalyticsDto {
        total_checkouts,
        paid_checkouts,
        wallet_assisted_checkouts,
        coupon_assisted_checkouts,
        total_wallet_used_cents,
        total_coupon_discount_cents,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatBuyersAnalyticsDto {
    pub total_buyers: i64,
    pub repeat_buyers: i64,
    pub repeat_buyer_rate_pct: f64,
    pub repeat_revenue_share_pct: f64,
    pub avg_days_between_orders: f64,
}

pub async fn get_repeat_buyers_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RepeatBuyersAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_buyers, repeat_buyers, repeat_revenue_share_pct, avg_days_between_orders): (
        i64,
        i64,
        f64,
        f64,
    ) = sqlx::query_as(
        r#"
        WITH buyer_stats AS (
            SELECT
                buyer_id,
                COUNT(*)::BIGINT AS order_count,
                COALESCE(SUM(subtotal_cents), 0)::BIGINT AS total_cents,
                CASE
                    WHEN COUNT(*) >= 2 THEN
                        EXTRACT(EPOCH FROM (MAX(created_at) - MIN(created_at))) / 86400.0 / (COUNT(*) - 1)
                    ELSE NULL
                END AS avg_gap_days
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        )
        SELECT
            COUNT(*)::BIGINT AS total_buyers,
            COUNT(*) FILTER (WHERE order_count >= 2)::BIGINT AS repeat_buyers,
            COALESCE(
                ROUND(
                    100.0 * SUM(total_cents) FILTER (WHERE order_count >= 2)
                    / NULLIF(SUM(total_cents), 0),
                    2
                )::FLOAT8,
                0.0
            ) AS repeat_revenue_share_pct,
            COALESCE(ROUND(AVG(avg_gap_days)::NUMERIC, 2)::FLOAT8, 0.0) AS avg_days_between_orders
        FROM buyer_stats
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let repeat_buyer_rate_pct = if total_buyers > 0 {
        (((repeat_buyers as f64 / total_buyers as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(RepeatBuyersAnalyticsDto {
        total_buyers,
        repeat_buyers,
        repeat_buyer_rate_pct,
        repeat_revenue_share_pct,
        avg_days_between_orders,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WarrantyClaimDto {
    pub id: Uuid,
    pub warranty_id: Uuid,
    pub buyer_id: Uuid,
    pub issue_description: String,
    pub status: String,
    pub resolution_note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWarrantyClaimRequest {
    pub issue_description: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveWarrantyClaimRequest {
    pub status: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn create_warranty_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(warranty_id): Path<Uuid>,
    Json(payload): Json<CreateWarrantyClaimRequest>,
) -> Result<(StatusCode, Json<WarrantyClaimDto>), AppError> {
    let desc = payload.issue_description.trim().to_string();
    if desc.len() < 5 || desc.len() > 1000 {
        return Err(AppError::BadRequest(
            "issue_description must be 5..1000 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let w_info: Option<(Uuid, DateTime<Utc>)> =
        sqlx::query_as("SELECT user_id, expires_at FROM product_warranties WHERE id = $1")
            .bind(warranty_id)
            .fetch_optional(pool)
            .await?;
    let (owner_uid, expires_at) =
        w_info.ok_or_else(|| AppError::NotFound("warranty not found".to_string()))?;
    if owner_uid != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this warranty".to_string(),
        ));
    }
    if expires_at < Utc::now() {
        return Err(AppError::BadRequest("warranty has expired".to_string()));
    }

    let dto = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        INSERT INTO warranty_claims (id, warranty_id, buyer_id, issue_description)
        VALUES ($1, $2, $3, $4)
        RETURNING id, warranty_id, buyer_id, issue_description, status, resolution_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(warranty_id)
    .bind(auth.user_id)
    .bind(&desc)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_warranty_claims(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WarrantyClaimDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        SELECT c.id, c.warranty_id, c.buyer_id, c.issue_description, c.status, c.resolution_note, c.created_at
        FROM warranty_claims c
        JOIN product_warranties w ON w.id = c.warranty_id
        JOIN products p ON p.id = w.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE c.buyer_id = $1 OR s.owner_id = $1 OR $2 = 'admin'
        ORDER BY c.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn resolve_warranty_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(claim_id): Path<Uuid>,
    Json(payload): Json<ResolveWarrantyClaimRequest>,
) -> Result<Json<WarrantyClaimDto>, AppError> {
    auth.require_seller_or_admin()?;
    let next_status = payload.status.trim().to_lowercase();
    if !matches!(next_status.as_str(), "approved" | "rejected" | "replaced") {
        return Err(AppError::BadRequest(
            "status must be approved, rejected, or replaced".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT s.owner_id
        FROM warranty_claims c
        JOIN product_warranties w ON w.id = c.warranty_id
        JOIN products p ON p.id = w.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE c.id = $1
        "#,
    )
    .bind(claim_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("warranty claim not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this warranty claim".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        UPDATE warranty_claims
        SET status = $1, resolution_note = $2, updated_at = NOW()
        WHERE id = $3
        RETURNING id, warranty_id, buyer_id, issue_description, status, resolution_note, created_at
        "#,
    )
    .bind(&next_status)
    .bind(payload.resolution_note.trim())
    .bind(claim_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevokeUserSessionsResponse {
    pub user_id: Uuid,
    pub revoked_count: u64,
}

pub async fn admin_revoke_user_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target_user_id): Path<Uuid>,
) -> Result<Json<RevokeUserSessionsResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(target_user_id)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "security.force_revoke_sessions",
        "user",
        Some(target_user_id),
        serde_json::json!({ "revoked_count": res.rows_affected() }),
        None,
    )
    .await;

    Ok(Json(RevokeUserSessionsResponse {
        user_id: target_user_id,
        revoked_count: res.rows_affected(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopQualityScoreDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub total_orders: i64,
    pub fulfillment_rate_pct: f64,
    pub cancel_rate_pct: f64,
    pub return_rate_pct: f64,
}

pub async fn get_shop_quality_scorecard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopQualityScoreDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopQualityScoreDto>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS total_orders,
            COALESCE(
                ROUND(100.0 * COUNT(o.id) FILTER (WHERE o.status IN ('shipped', 'delivered')) / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS fulfillment_rate_pct,
            COALESCE(
                ROUND(100.0 * COUNT(o.id) FILTER (WHERE o.status = 'cancelled') / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS cancel_rate_pct,
            COALESCE(
                ROUND(100.0 * COUNT(DISTINCT r.order_id) / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS return_rate_pct
        FROM shops s
        LEFT JOIN orders o ON o.shop_id = s.id
        LEFT JOIN return_requests r ON r.order_id = o.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY s.id, s.name
        ORDER BY total_orders DESC, fulfillment_rate_pct DESC
        LIMIT 15
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct AuditLogSearchQuery {
    pub action: Option<String>,
    pub actor_role: Option<String>,
    pub resource_type: Option<String>,
    pub limit: Option<i64>,
}

pub async fn search_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AuditLogSearchQuery>,
) -> Result<Json<Vec<AuditLogDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let action_pattern = q.action.as_deref().map(|s| format!("{}%", s.trim()));
    let rows = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        WHERE ($1::TEXT IS NULL OR action ILIKE $1)
          AND ($2::TEXT IS NULL OR actor_role = $2)
          AND ($3::TEXT IS NULL OR resource_type = $3)
        ORDER BY created_at DESC
        LIMIT $4
        "#,
    )
    .bind(action_pattern)
    .bind(q.actor_role.as_deref().map(str::trim))
    .bind(q.resource_type.as_deref().map(str::trim))
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BillingMethodDto {
    pub id: Uuid,
    pub kind: String,
    pub label: String,
    pub masked_last4: String,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBillingMethodRequest {
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub masked_last4: String,
    #[serde(default)]
    pub is_default: bool,
}

pub async fn list_billing_methods(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<BillingMethodDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BillingMethodDto>(
        "SELECT id, kind, label, masked_last4, is_default, created_at FROM user_billing_methods WHERE user_id = $1 ORDER BY is_default DESC, created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_billing_method(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateBillingMethodRequest>,
) -> Result<(StatusCode, Json<BillingMethodDto>), AppError> {
    let kind = payload.kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "promptpay" | "card" | "bank_transfer") {
        return Err(AppError::BadRequest(
            "kind must be promptpay, card, or bank_transfer".to_string(),
        ));
    }
    let label = payload.label.trim().to_string();
    if label.len() < 2 || label.len() > 80 {
        return Err(AppError::BadRequest(
            "label must be 2..80 characters".to_string(),
        ));
    }
    let last4: String = payload
        .masked_last4
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(4)
        .collect();

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    if payload.is_default {
        sqlx::query("UPDATE user_billing_methods SET is_default = FALSE WHERE user_id = $1")
            .bind(auth.user_id)
            .execute(&mut *tx)
            .await?;
    }
    let dto = sqlx::query_as::<_, BillingMethodDto>(
        r#"
        INSERT INTO user_billing_methods (id, user_id, kind, label, masked_last4, is_default)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, kind, label, masked_last4, is_default, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&kind)
    .bind(&label)
    .bind(&last4)
    .bind(payload.is_default)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_billing_method(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_billing_methods WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyAovPointDto {
    pub month: String,
    pub order_count: i64,
    pub gmv_cents: i64,
    pub aov_cents: i64,
}

pub async fn get_monthly_aov_trend(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyAovPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MonthlyAovPointDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', created_at), 'YYYY-MM') AS month,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(subtotal_cents), 0)::BIGINT AS gmv_cents,
            COALESCE(AVG(subtotal_cents)::BIGINT, 0)::BIGINT AS aov_cents
        FROM orders
        WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
          AND created_at >= NOW() - INTERVAL '6 months'
        GROUP BY DATE_TRUNC('month', created_at)
        ORDER BY DATE_TRUNC('month', created_at) DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminUserActivityDto {
    pub user_id: Uuid,
    pub email: String,
    pub role: String,
    pub is_suspended: bool,
    pub totp_enabled: bool,
    pub total_orders: i64,
    pub total_disputes: i64,
    pub total_tickets: i64,
    pub recent_logins_count: i64,
}

pub async fn admin_user_activity_snapshot(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target_id): Path<Uuid>,
) -> Result<Json<AdminUserActivityDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let user_row: Option<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT email, role, is_suspended, totp_enabled FROM users WHERE id = $1",
    )
    .bind(target_id)
    .fetch_optional(&pool)
    .await?;
    let (email, role, is_suspended, totp_enabled) =
        user_row.ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    let (total_orders, total_disputes, total_tickets, recent_logins_count): (i64, i64, i64, i64) =
        sqlx::query_as(
            r#"
            SELECT
                (SELECT COUNT(*)::BIGINT FROM orders WHERE buyer_id = $1),
                (SELECT COUNT(*)::BIGINT FROM order_disputes WHERE buyer_id = $1),
                (SELECT COUNT(*)::BIGINT FROM support_tickets WHERE user_id = $1),
                (SELECT COUNT(*)::BIGINT FROM login_history WHERE user_id = $1 AND created_at >= NOW() - INTERVAL '30 days')
            "#,
        )
        .bind(target_id)
        .fetch_one(&pool)
        .await?;

    Ok(Json(AdminUserActivityDto {
        user_id: target_id,
        email,
        role,
        is_suspended,
        totp_enabled,
        total_orders,
        total_disputes,
        total_tickets,
        recent_logins_count,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GeoSalesCityDto {
    pub city: String,
    pub order_count: i64,
    pub gmv_cents: i64,
}

pub async fn get_geo_sales_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GeoSalesCityDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GeoSalesCityDto>(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(a.city), ''), 'Unspecified') AS city,
            COUNT(DISTINCT o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_cents
        FROM orders o
        LEFT JOIN LATERAL (
            SELECT city FROM addresses WHERE user_id = o.buyer_id ORDER BY is_default DESC, created_at DESC LIMIT 1
        ) a ON TRUE
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
        GROUP BY COALESCE(NULLIF(TRIM(a.city), ''), 'Unspecified')
        ORDER BY gmv_cents DESC, order_count DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountHygieneDto {
    pub total_users: i64,
    pub unverified_accounts: i64,
    pub suspended_accounts: i64,
    pub totp_enabled_accounts: i64,
    pub totp_adoption_pct: f64,
    pub admin_count: i64,
}

pub async fn admin_account_hygiene(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AccountHygieneDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_users, unverified_accounts, suspended_accounts, totp_enabled_accounts, admin_count): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(email_verified, FALSE) = FALSE)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(is_suspended, FALSE) = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(totp_enabled, FALSE) = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE role = 'admin')::BIGINT
        FROM users
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let totp_adoption_pct = if total_users > 0 {
        (((totp_enabled_accounts as f64 / total_users as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(AccountHygieneDto {
        total_users,
        unverified_accounts,
        suspended_accounts,
        totp_enabled_accounts,
        totp_adoption_pct,
        admin_count,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecurityIncidentsDigestDto {
    pub suspended_users_count: i64,
    pub recent_security_events_count: i64,
    pub recent_events: Vec<AuditLogDto>,
}

pub async fn admin_security_incidents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecurityIncidentsDigestDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let suspended_users_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM users WHERE COALESCE(is_suspended, FALSE) = TRUE",
    )
    .fetch_one(&pool)
    .await?;

    let recent_events = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        WHERE action LIKE 'security.%' OR action LIKE 'infra.%'
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(SecurityIncidentsDigestDto {
        suspended_users_count,
        recent_security_events_count: recent_events.len() as i64,
        recent_events,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryStockoutRiskDto {
    pub category_id: Uuid,
    pub category_name: String,
    pub total_products: i64,
    pub out_of_stock_count: i64,
    pub low_stock_count: i64,
    pub out_of_stock_pct: f64,
}

pub async fn get_category_stockout_risk(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CategoryStockoutRiskDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CategoryStockoutRiskDto>(
        r#"
        SELECT
            c.id AS category_id,
            c.name AS category_name,
            COUNT(p.id)::BIGINT AS total_products,
            COUNT(p.id) FILTER (WHERE p.stock = 0)::BIGINT AS out_of_stock_count,
            COUNT(p.id) FILTER (WHERE p.stock > 0 AND p.stock <= p.min_stock_threshold)::BIGINT AS low_stock_count,
            COALESCE(
                ROUND(100.0 * COUNT(p.id) FILTER (WHERE p.stock = 0) / NULLIF(COUNT(p.id), 0), 2)::FLOAT8,
                0.0
            ) AS out_of_stock_pct
        FROM categories c
        LEFT JOIN products p ON p.category_id = c.id AND p.is_active = TRUE
        GROUP BY c.id, c.name
        ORDER BY out_of_stock_pct DESC, low_stock_count DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WebhooksAuditDto {
    pub total_webhooks: i64,
    pub active_webhooks: i64,
    pub disabled_webhooks: i64,
    pub non_https_webhooks: i64,
}

pub async fn admin_webhooks_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WebhooksAuditDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_webhooks, active_webhooks, disabled_webhooks, non_https_webhooks): (
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE is_active = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE is_active = FALSE)::BIGINT,
            COUNT(*) FILTER (WHERE target_url NOT ILIKE 'https://%')::BIGINT
        FROM shop_webhooks
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(WebhooksAuditDto {
        total_webhooks,
        active_webhooks,
        disabled_webhooks,
        non_https_webhooks,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevenueSplitDto {
    pub new_buyer_orders_30d: i64,
    pub new_buyer_gmv_30d_cents: i64,
    pub returning_buyer_orders_30d: i64,
    pub returning_buyer_gmv_30d_cents: i64,
    pub returning_revenue_pct: f64,
}

pub async fn get_revenue_split_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RevenueSplitDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (
        new_buyer_orders_30d,
        new_buyer_gmv_30d_cents,
        returning_buyer_orders_30d,
        returning_buyer_gmv_30d_cents,
    ): (i64, i64, i64, i64) = sqlx::query_as(
        r#"
        WITH first_orders AS (
            SELECT buyer_id, MIN(created_at) AS first_at
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        ),
        recent AS (
            SELECT
                o.subtotal_cents,
                (o.created_at = f.first_at) AS is_first
            FROM orders o
            JOIN first_orders f ON f.buyer_id = o.buyer_id
            WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
              AND o.created_at >= NOW() - INTERVAL '30 days'
        )
        SELECT
            COUNT(*) FILTER (WHERE is_first)::BIGINT,
            COALESCE(SUM(subtotal_cents) FILTER (WHERE is_first), 0)::BIGINT,
            COUNT(*) FILTER (WHERE NOT is_first)::BIGINT,
            COALESCE(SUM(subtotal_cents) FILTER (WHERE NOT is_first), 0)::BIGINT
        FROM recent
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let total_gmv = new_buyer_gmv_30d_cents + returning_buyer_gmv_30d_cents;
    let returning_revenue_pct = if total_gmv > 0 {
        (((returning_buyer_gmv_30d_cents as f64 / total_gmv as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(RevenueSplitDto {
        new_buyer_orders_30d,
        new_buyer_gmv_30d_cents,
        returning_buyer_orders_30d,
        returning_buyer_gmv_30d_cents,
        returning_revenue_pct,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RefreshTokensSummaryDto {
    pub active_tokens: i64,
    pub revoked_tokens: i64,
    pub expired_tokens: i64,
}

pub async fn admin_refresh_tokens_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RefreshTokensSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_tokens, revoked_tokens, expired_tokens): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE revoked_at IS NULL AND expires_at > NOW())::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NULL AND expires_at <= NOW())::BIGINT
        FROM refresh_tokens
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(RefreshTokensSummaryDto {
        active_tokens,
        revoked_tokens,
        expired_tokens,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderStatusFunnelItemDto {
    pub status: String,
    pub order_count: i64,
    pub total_cents: i64,
}

pub async fn get_order_status_funnel(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderStatusFunnelItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderStatusFunnelItemDto>(
        r#"
        SELECT
            o.status,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS total_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY o.status
        ORDER BY order_count DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RoleCountDto {
    pub role: String,
    pub count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoleDistributionDto {
    pub roles: Vec<RoleCountDto>,
    pub role_changes_30d: i64,
}

pub async fn admin_role_distribution(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RoleDistributionDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let roles = sqlx::query_as::<_, RoleCountDto>(
        "SELECT role, COUNT(*)::BIGINT AS count FROM users GROUP BY role ORDER BY count DESC",
    )
    .fetch_all(&pool)
    .await?;

    let role_changes_30d: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM audit_logs WHERE action ILIKE '%role%' AND created_at >= NOW() - INTERVAL '30 days'",
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(RoleDistributionDto {
        roles,
        role_changes_30d,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TopShopGmvDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub order_count: i64,
    pub gmv_30d_cents: i64,
}

pub async fn get_top_shops_gmv_leaderboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TopShopGmvDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TopShopGmvDto>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_30d_cents
        FROM shops s
        JOIN orders o ON o.shop_id = s.id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND o.created_at >= NOW() - INTERVAL '30 days'
        GROUP BY s.id, s.name
        ORDER BY gmv_30d_cents DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
