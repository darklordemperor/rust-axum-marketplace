//! `commerce::integrations` — modular handlers and DTOs.

use super::*;

/// Replay a failed or past webhook delivery on demand.
pub async fn retry_webhook_delivery(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(delivery_id): Path<Uuid>,
) -> Result<Json<WebhookDeliveryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        r#"
        SELECT d.webhook_id, s.owner_id, d.event_type, w.target_url, w.signing_secret
        FROM webhook_deliveries d
        JOIN shop_webhooks w ON w.id = d.webhook_id
        JOIN shops s ON s.id = w.shop_id
        WHERE d.id = $1
        "#,
    )
    .bind(delivery_id)
    .fetch_optional(pool)
    .await?;

    let (webhook_id, owner_id, event_type, target_url, secret) =
        row.ok_or_else(|| AppError::NotFound("webhook delivery not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this webhook delivery".to_string(),
        ));
    }

    let body = serde_json::json!({
        "event": event_type,
        "replayed_from_delivery_id": delivery_id,
        "timestamp": Utc::now().to_rfc3339()
    })
    .to_string();
    let sig = sign_outbound_webhook(&secret, body.as_bytes());
    let started = std::time::Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_default();

    let (status_code, error_message) = match client
        .post(&target_url)
        .header("Content-Type", "application/json")
        .header("X-Marketplace-Event", &event_type)
        .header("X-Marketplace-Signature", sig)
        .body(body)
        .send()
        .await
    {
        Ok(resp) => (Some(i32::from(resp.status().as_u16())), None),
        Err(err) => (None, Some(err.to_string())),
    };
    let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;

    let delivery = sqlx::query_as::<_, WebhookDeliveryDto>(
        r#"
        INSERT INTO webhook_deliveries (id, webhook_id, event_type, status_code, latency_ms, error_message)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, webhook_id, event_type, status_code, latency_ms, error_message, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(webhook_id)
    .bind(&event_type)
    .bind(status_code)
    .bind(latency_ms)
    .bind(&error_message)
    .fetch_one(pool)
    .await?;

    let succeeded = status_code.is_some_and(|c| (200..300).contains(&c));
    record_webhook_delivery_outcome(pool, webhook_id, succeeded).await;

    Ok(Json(delivery))
}

pub(super) async fn record_webhook_delivery_outcome(pool: &sqlx::PgPool, webhook_id: Uuid, succeeded: bool) {
    if succeeded {
        let _ = sqlx::query("UPDATE shop_webhooks SET consecutive_failures = 0 WHERE id = $1")
            .bind(webhook_id)
            .execute(pool)
            .await;
    } else {
        let _ = sqlx::query(
            r#"
            UPDATE shop_webhooks
            SET consecutive_failures = consecutive_failures + 1,
                is_active = CASE WHEN consecutive_failures + 1 >= 5 THEN FALSE ELSE is_active END
            WHERE id = $1
            "#,
        )
        .bind(webhook_id)
        .execute(pool)
        .await;
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftCardRequest {
    pub amount_cents: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftCardDto {
    pub code: String,
    pub initial_cents: i64,
    pub remaining_cents: i64,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RedeemGiftCardRequest {
    pub code: String,
}

pub async fn create_gift_card(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftCardRequest>,
) -> Result<(StatusCode, Json<GiftCardDto>), AppError> {
    if payload.amount_cents < 10_000 || payload.amount_cents > 5_000_000 {
        return Err(AppError::BadRequest(
            "amount_cents must be between 10,000 (100 THB) and 5,000,000 (50,000 THB)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let raw = Uuid::now_v7().simple().to_string().to_uppercase();
    let code = format!("GIFT-{}-{}", &raw[raw.len() - 8..raw.len() - 4], &raw[raw.len() - 4..]);
    let expires_at = Utc::now() + chrono::Duration::days(365);

    let dto = sqlx::query_as::<_, GiftCardDto>(
        r#"
        INSERT INTO gift_cards (code, initial_cents, remaining_cents, created_by, expires_at)
        VALUES ($1, $2, $2, $3, $4)
        RETURNING code, initial_cents, remaining_cents, expires_at, created_at
        "#,
    )
    .bind(&code)
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn redeem_gift_card(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RedeemGiftCardRequest>,
) -> Result<Json<WalletResponse>, AppError> {
    let code = payload.code.trim().to_uppercase();
    if code.len() < 6 {
        return Err(AppError::BadRequest("invalid gift card code".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i64, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT remaining_cents, expires_at, redeemed_at FROM gift_cards WHERE UPPER(code) = $1 FOR UPDATE",
    )
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;

    let (remaining_cents, expires_at, redeemed_at) =
        row.ok_or_else(|| AppError::NotFound("gift card not found".to_string()))?;
    if redeemed_at.is_some() || remaining_cents <= 0 {
        return Err(AppError::Conflict(
            "gift card has already been redeemed".to_string(),
        ));
    }
    if expires_at < Utc::now() {
        return Err(AppError::BadRequest("gift card has expired".to_string()));
    }

    sqlx::query(
        "UPDATE gift_cards SET remaining_cents = 0, redeemed_by = $2, redeemed_at = NOW() WHERE UPPER(code) = $1",
    )
    .bind(&code)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, $2, 0)
        ON CONFLICT (user_id)
        DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(remaining_cents)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'gift_card_redeem')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(remaining_cents)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "gift_card.redeemed",
        "gift_card",
        None,
        serde_json::json!({ "code": code, "amount_cents": remaining_cents }),
        None,
    )
    .await;

    get_my_wallet(State(state), auth).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ApiKeyDto {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub scopes: Option<Vec<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedApiKeyResponse {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub raw_key: String,
    pub scopes: Vec<String>,
}

pub async fn list_api_keys(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ApiKeyDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ApiKeyDto>(
        "SELECT id, name, key_prefix, scopes, last_used_at, created_at FROM api_keys WHERE user_id = $1 AND revoked_at IS NULL ORDER BY created_at DESC",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_api_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateApiKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKeyResponse>), AppError> {
    auth.require_seller_or_admin()?;
    let name = payload.name.trim().to_string();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "API key name must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let raw_key = format!(
        "mk_live_{}{}",
        Uuid::now_v7().simple(),
        Uuid::now_v7().simple()
    );
    let key_prefix = raw_key[..16].to_string();
    let key_hash = crate::auth::hash_refresh_token(&raw_key);
    let scopes = payload
        .scopes
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| vec!["read:orders".to_string(), "write:products".to_string()]);
    let id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO api_keys (id, user_id, name, key_prefix, key_hash, scopes) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&name)
    .bind(&key_prefix)
    .bind(&key_hash)
    .bind(&scopes)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "api_key.created",
        "api_key",
        Some(id),
        serde_json::json!({ "name": name, "prefix": key_prefix }),
        None,
    )
    .await;

    Ok((
        StatusCode::CREATED,
        Json(CreatedApiKeyResponse {
            id,
            name,
            key_prefix,
            raw_key,
            scopes,
        }),
    ))
}

pub async fn revoke_api_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(key_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE id = $1 AND user_id = $2")
        .bind(key_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Non-blocking HMAC-SHA256 outbound webhook dispatcher for real shop events (`order.created`, `order.shipped`).
pub fn dispatch_shop_webhooks(
    pool: sqlx::PgPool,
    shop_id: Uuid,
    event_type: &'static str,
    payload: serde_json::Value,
) {
    tokio::spawn(async move {
        let rows: Vec<(Uuid, String, String)> = match sqlx::query_as(
            "SELECT id, target_url, signing_secret FROM shop_webhooks WHERE shop_id = $1 AND is_active = TRUE AND $2 = ANY(events)",
        )
        .bind(shop_id)
        .bind(event_type)
        .fetch_all(&pool)
        .await
        {
            Ok(r) => r,
            Err(_) => return,
        };
        if rows.is_empty() {
            return;
        }
        let body = serde_json::json!({
            "event": event_type,
            "shop_id": shop_id,
            "timestamp": Utc::now().to_rfc3339(),
            "data": payload
        })
        .to_string();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap_or_default();

        for (wh_id, target_url, secret) in rows {
            let sig = sign_outbound_webhook(&secret, body.as_bytes());
            let started = std::time::Instant::now();
            let (status_code, error_message) = match client
                .post(&target_url)
                .header("Content-Type", "application/json")
                .header("X-Marketplace-Event", event_type)
                .header("X-Marketplace-Signature", sig)
                .body(body.clone())
                .send()
                .await
            {
                Ok(resp) => (Some(i32::from(resp.status().as_u16())), None),
                Err(err) => (None, Some(err.to_string())),
            };
            let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
            let _ = sqlx::query(
                "INSERT INTO webhook_deliveries (id, webhook_id, event_type, status_code, latency_ms, error_message) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::now_v7())
            .bind(wh_id)
            .bind(event_type)
            .bind(status_code)
            .bind(latency_ms)
            .bind(error_message)
            .execute(&pool)
            .await;

            let succeeded = status_code.is_some_and(|c| (200..300).contains(&c));
            record_webhook_delivery_outcome(&pool, wh_id, succeeded).await;
        }
    });
}

/// Auto-expires ended flash sales/coupons and prunes expired shared carts & stale refresh tokens.
pub async fn run_hygiene_cleanup_once(pool: &sqlx::PgPool) -> Result<(u64, u64, u64), AppError> {
    let expired_promos = sqlx::query(
        "UPDATE flash_sales SET is_active = FALSE WHERE is_active = TRUE AND ends_at < NOW()",
    )
    .execute(pool)
    .await?
    .rows_affected()
        + sqlx::query(
            "UPDATE coupons SET is_active = FALSE WHERE is_active = TRUE AND expires_at IS NOT NULL AND expires_at < NOW()",
        )
        .execute(pool)
        .await?
        .rows_affected();

    let pruned_carts = sqlx::query("DELETE FROM shared_carts WHERE expires_at < NOW()")
        .execute(pool)
        .await?
        .rows_affected();

    let pruned_tokens = sqlx::query(
        "DELETE FROM refresh_tokens WHERE (revoked_at IS NOT NULL AND revoked_at < NOW() - INTERVAL '7 days') OR expires_at < NOW() - INTERVAL '7 days'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    Ok((expired_promos, pruned_carts, pruned_tokens))
}

pub fn spawn_hygiene_worker(
    state: AppState,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("hygiene worker stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {}
            }
            let Some(pool) = &state.db else {
                continue;
            };
            if let Ok((p, c, t)) = run_hygiene_cleanup_once(pool).await
                && (p + c + t) > 0
            {
                tracing::info!(
                    expired_promos = p,
                    pruned_carts = c,
                    pruned_tokens = t,
                    "hygiene cleanup completed"
                );
            }
        }
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    tag = "Commerce",
    params(AdminUsersQuery),
    responses((status = 200, description = "Paginated admin user directory", body = AdminUserListResponse))
)]
pub async fn admin_list_users(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AdminUsersQuery>,
) -> Result<Json<AdminUserListResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let q_like = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let role_filter = query
        .role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let items = sqlx::query_as::<_, AdminUserDto>(
        r#"
        SELECT id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        FROM users
        WHERE ($1::text IS NULL OR email ILIKE $1 OR display_name ILIKE $1)
          AND ($2::text IS NULL OR role = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&q_like)
    .bind(&role_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM users
        WHERE ($1::text IS NULL OR email ILIKE $1 OR display_name ILIKE $1)
          AND ($2::text IS NULL OR role = $2)
        "#,
    )
    .bind(&q_like)
    .bind(&role_filter)
    .fetch_one(pool)
    .await?;

    Ok(Json(AdminUserListResponse {
        items,
        page,
        page_size,
        total,
    }))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{id}/role",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "User ID")),
    request_body = UpdateUserRoleRequest,
    responses((status = 200, description = "User role updated", body = AdminUserDto))
)]
pub async fn admin_update_user_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
    Json(payload): Json<UpdateUserRoleRequest>,
) -> Result<Json<AdminUserDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let role = payload.role.trim().to_lowercase();
    if role != "buyer" && role != "seller" && role != "admin" {
        return Err(AppError::BadRequest(
            "role must be buyer, seller, or admin".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, AdminUserDto>(
        r#"
        UPDATE users SET role = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        "#,
    )
    .bind(&role)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "user.role_updated",
        "user",
        Some(user_id),
        serde_json::json!({ "role": role }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{id}/suspend",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "User ID")),
    request_body = UpdateUserSuspensionRequest,
    responses((status = 200, description = "User suspension status updated", body = AdminUserDto))
)]
pub async fn admin_update_user_suspension(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
    Json(payload): Json<UpdateUserSuspensionRequest>,
) -> Result<Json<AdminUserDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    if user_id == auth.user_id && payload.is_suspended {
        return Err(AppError::BadRequest(
            "admins cannot suspend their own account".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, AdminUserDto>(
        r#"
        UPDATE users SET is_suspended = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        "#,
    )
    .bind(payload.is_suspended)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    if payload.is_suspended {
        let _ = sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(pool)
        .await;
    }

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        if payload.is_suspended {
            "user.suspended"
        } else {
            "user.unsuspended"
        },
        "user",
        Some(user_id),
        serde_json::json!({ "is_suspended": payload.is_suspended }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/shops/{id}/verify",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Shop ID")),
    request_body = VerifyShopRequest,
    responses((status = 200, description = "Shop verification badge updated", body = AdminShopDto))
)]
pub async fn admin_verify_shop(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<VerifyShopRequest>,
) -> Result<Json<AdminShopDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, AdminShopDto>(
        r#"
        UPDATE shops SET is_verified = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, owner_id, name, slug, status, is_verified, created_at
        "#,
    )
    .bind(payload.is_verified)
    .bind(shop_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        if payload.is_verified {
            "shop.verified"
        } else {
            "shop.unverified"
        },
        "shop",
        Some(shop_id),
        serde_json::json!({ "is_verified": payload.is_verified }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordAnalyticsEventRequest {
    pub session_id: String,
    /// `"view_product" | "add_to_cart" | "checkout_started" | "order_paid"`
    pub event_type: String,
    pub product_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    #[serde(default)]
    pub value_cents: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryGmvDto {
    pub category_name: String,
    pub orders_count: i64,
    pub gmv_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FunnelAnalyticsDto {
    pub views: i64,
    pub add_to_carts: i64,
    pub checkouts_started: i64,
    pub orders_paid: i64,
    pub conversion_rate_pct: f64,
    pub average_order_value_cents: i64,
    pub repeat_buyer_rate_pct: f64,
    pub top_categories: Vec<CategoryGmvDto>,
}

pub async fn record_analytics_event(
    State(state): State<AppState>,
    Json(payload): Json<RecordAnalyticsEventRequest>,
) -> Result<StatusCode, AppError> {
    let ev = payload.event_type.trim().to_lowercase();
    if !matches!(
        ev.as_str(),
        "view_product" | "add_to_cart" | "checkout_started" | "order_paid"
    ) {
        return Err(AppError::BadRequest(
            "event_type must be view_product, add_to_cart, checkout_started, or order_paid"
                .to_string(),
        ));
    }
    let session = payload.session_id.trim();
    if session.is_empty() || session.len() > 128 {
        return Err(AppError::BadRequest(
            "session_id is required (1..128 chars)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO analytics_events (id, session_id, event_type, product_id, order_id, value_cents)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(session)
    .bind(&ev)
    .bind(payload.product_id)
    .bind(payload.order_id)
    .bind(payload.value_cents.max(0))
    .execute(pool)
    .await?;

    Ok(StatusCode::CREATED)
}

#[derive(Debug, Deserialize)]
pub struct FunnelQuery {
    pub days: Option<i64>,
}

pub async fn get_analytics_funnel(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<FunnelQuery>,
) -> Result<Json<FunnelAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let days = query.days.unwrap_or(30).clamp(1, 365);

    let views: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'view_product' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let add_to_carts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'add_to_cart' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let checkouts_started: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'checkout_started' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let orders_paid: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;

    let average_order_value_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(AVG(subtotal_cents)::BIGINT, 0) FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;

    let total_buyers: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT buyer_id) FROM orders WHERE status NOT IN ('cancelled', 'refunded')",
    )
    .fetch_one(&pool)
    .await?;
    let repeat_buyers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT buyer_id FROM orders WHERE status NOT IN ('cancelled', 'refunded') GROUP BY buyer_id HAVING COUNT(*) >= 2) sub",
    )
    .fetch_one(&pool)
    .await?;

    let top_categories = sqlx::query_as::<_, CategoryGmvDto>(
        r#"
        SELECT COALESCE(c.name, 'Uncategorized') AS category_name,
               COUNT(DISTINCT oi.order_id) AS orders_count,
               COALESCE(SUM(oi.unit_price_cents * oi.quantity), 0)::BIGINT AS gmv_cents
        FROM order_items oi
        JOIN orders o ON o.id = oi.order_id
        JOIN products p ON p.id = oi.product_id
        LEFT JOIN categories c ON c.id = p.category_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
        GROUP BY COALESCE(c.name, 'Uncategorized')
        ORDER BY gmv_cents DESC
        LIMIT 6
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let conversion_rate_pct = if views > 0 {
        ((orders_paid as f64 / views as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };
    let repeat_buyer_rate_pct = if total_buyers > 0 {
        ((repeat_buyers as f64 / total_buyers as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(FunnelAnalyticsDto {
        views,
        add_to_carts,
        checkouts_started,
        orders_paid,
        conversion_rate_pct,
        average_order_value_cents,
        repeat_buyer_rate_pct,
        top_categories,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoyaltyTierDto {
    pub tier: &'static str,
    pub cashback_pct: i32,
    pub lifetime_spend_cents: i64,
    pub next_tier: Option<&'static str>,
    pub cents_to_next_tier: i64,
}

/// Computes Buyer Loyalty Tier (Bronze / Silver / Gold / Platinum) from lifetime completed spend.
pub async fn get_my_loyalty_tier(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<LoyaltyTierDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let lifetime_spend_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(subtotal_cents), 0)::BIGINT FROM orders WHERE buyer_id = $1 AND status IN ('paid', 'processing', 'shipped', 'delivered')",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let (tier, cashback_pct, next_tier, threshold) = if lifetime_spend_cents >= 5_000_000 {
        ("Platinum", 5, None, 5_000_000i64)
    } else if lifetime_spend_cents >= 1_500_000 {
        ("Gold", 3, Some("Platinum"), 5_000_000i64)
    } else if lifetime_spend_cents >= 300_000 {
        ("Silver", 2, Some("Gold"), 1_500_000i64)
    } else {
        ("Bronze", 1, Some("Silver"), 300_000i64)
    };

    let cents_to_next_tier = if next_tier.is_some() {
        (threshold - lifetime_spend_cents).max(0)
    } else {
        0
    };

    Ok(Json(LoyaltyTierDto {
        tier,
        cashback_pct,
        lifetime_spend_cents,
        next_tier,
        cents_to_next_tier,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyCohortDto {
    pub cohort_month: String,
    pub new_buyers: i64,
    pub repeat_buyers: i64,
    pub retention_pct: f64,
    pub monthly_gmv_cents: i64,
}

/// Monthly Buyer Cohort Retention & GMV analytics.
pub async fn get_monthly_cohorts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyCohortDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawCohort {
        cohort_month: String,
        new_buyers: i64,
        repeat_buyers: i64,
        monthly_gmv_cents: i64,
    }

    let rows = sqlx::query_as::<_, RawCohort>(
        r#"
        WITH buyer_stats AS (
            SELECT
                buyer_id,
                TO_CHAR(DATE_TRUNC('month', MIN(created_at)), 'YYYY-MM') AS cohort_month,
                COUNT(*) AS order_cnt,
                COALESCE(SUM(subtotal_cents), 0)::BIGINT AS total_cents
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        )
        SELECT
            cohort_month,
            COUNT(*)::BIGINT AS new_buyers,
            COUNT(*) FILTER (WHERE order_cnt >= 2)::BIGINT AS repeat_buyers,
            COALESCE(SUM(total_cents), 0)::BIGINT AS monthly_gmv_cents
        FROM buyer_stats
        GROUP BY cohort_month
        ORDER BY cohort_month DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let retention_pct = if r.new_buyers > 0 {
                ((r.repeat_buyers as f64 / r.new_buyers as f64) * 10_000.0).round() / 100.0
            } else {
                0.0
            };
            MonthlyCohortDto {
                cohort_month: r.cohort_month,
                new_buyers: r.new_buyers,
                repeat_buyers: r.repeat_buyers,
                retention_pct,
                monthly_gmv_cents: r.monthly_gmv_cents,
            }
        })
        .collect();

    Ok(Json(out))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct IpRuleDto {
    pub id: Uuid,
    pub ip_address: String,
    pub action: String,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateIpRuleRequest {
    pub ip_address: String,
    #[serde(default = "default_ip_action")]
    pub action: String,
    #[serde(default)]
    pub reason: String,
}

pub(super) fn default_ip_action() -> String {
    "block".to_string()
}

pub async fn list_ip_rules(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<IpRuleDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, IpRuleDto>(
        "SELECT id, ip_address, action, reason, created_at FROM ip_rules ORDER BY created_at DESC LIMIT 100",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_ip_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateIpRuleRequest>,
) -> Result<(StatusCode, Json<IpRuleDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let ip = payload.ip_address.trim().to_string();
    if ip.is_empty() || ip.len() > 64 {
        return Err(AppError::BadRequest("invalid ip_address".to_string()));
    }
    let action = payload.action.trim().to_lowercase();
    if action != "block" && action != "allow" {
        return Err(AppError::BadRequest(
            "action must be 'block' or 'allow'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, IpRuleDto>(
        r#"
        INSERT INTO ip_rules (id, ip_address, action, reason, created_by)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (ip_address)
        DO UPDATE SET action = EXCLUDED.action, reason = EXCLUDED.reason
        RETURNING id, ip_address, action, reason, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&ip)
    .bind(&action)
    .bind(payload.reason.trim())
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    state.metrics.set_ip_blocked(ip.clone(), action == "block");

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "security.ip_rule_upserted",
        "ip_rule",
        Some(dto.id),
        serde_json::json!({ "ip_address": ip, "action": action }),
        None,
    )
    .await;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_ip_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(rule_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    if let Some(ip) = sqlx::query_scalar::<_, String>(
        "DELETE FROM ip_rules WHERE id = $1 RETURNING ip_address",
    )
    .bind(rule_id)
    .fetch_optional(pool)
    .await?
    {
        state.metrics.set_ip_blocked(ip, false);
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderDisputeDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub buyer_id: Uuid,
    pub reason: String,
    pub status: String,
    pub resolution_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenDisputeRequest {
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveDisputeRequest {
    pub decision: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn open_order_dispute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<OpenDisputeRequest>,
) -> Result<(StatusCode, Json<OrderDisputeDto>), AppError> {
    let reason = payload.reason.trim().to_string();
    if reason.len() < 5 {
        return Err(AppError::BadRequest(
            "dispute reason must be at least 5 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id {
        return Err(AppError::Forbidden(
            "you can only dispute your own orders".to_string(),
        ));
    }
    if !matches!(status.as_str(), "paid" | "processing" | "shipped" | "delivered") {
        return Err(AppError::BadRequest(format!(
            "cannot open dispute for order in status '{status}'"
        )));
    }

    let dto = sqlx::query_as::<_, OrderDisputeDto>(
        r#"
        INSERT INTO order_disputes (id, order_id, buyer_id, reason, status)
        VALUES ($1, $2, $3, $4, 'open')
        ON CONFLICT (order_id) DO NOTHING
        RETURNING id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(auth.user_id)
    .bind(&reason)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Conflict("a dispute already exists for this order".to_string()))?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_disputes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderDisputeDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderDisputeDto>(
        "SELECT id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at FROM order_disputes ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_resolve_dispute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(dispute_id): Path<Uuid>,
    Json(payload): Json<ResolveDisputeRequest>,
) -> Result<Json<OrderDisputeDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let decision = payload.decision.trim().to_lowercase();
    if decision != "refund_buyer" && decision != "release_seller" {
        return Err(AppError::BadRequest(
            "decision must be 'refund_buyer' or 'release_seller'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let existing: Option<(Uuid, Uuid, String, i64)> = sqlx::query_as(
        r#"
        SELECT d.order_id, d.buyer_id, d.status, o.subtotal_cents
        FROM order_disputes d
        JOIN orders o ON o.id = d.order_id
        WHERE d.id = $1
        FOR UPDATE
        "#,
    )
    .bind(dispute_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (order_id, buyer_id, cur_status, subtotal_cents) =
        existing.ok_or_else(|| AppError::NotFound("dispute not found".to_string()))?;
    if cur_status != "open" {
        return Err(AppError::Conflict("dispute already resolved".to_string()));
    }

    let dto = sqlx::query_as::<_, OrderDisputeDto>(
        r#"
        UPDATE order_disputes
        SET status = $1, resolution_note = $2, resolved_by = $3, resolved_at = NOW()
        WHERE id = $4
        RETURNING id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at
        "#,
    )
    .bind(&decision)
    .bind(payload.resolution_note.trim())
    .bind(auth.user_id)
    .bind(dispute_id)
    .fetch_one(&mut *tx)
    .await?;

    if decision == "refund_buyer" && subtotal_cents > 0 {
        sqlx::query("UPDATE orders SET status = 'refunded', updated_at = NOW() WHERE id = $1")
            .bind(order_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            r#"
            INSERT INTO wallet_accounts (user_id, balance_cents, points)
            VALUES ($1, $2, 0)
            ON CONFLICT (user_id)
            DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
            "#,
        )
        .bind(buyer_id)
        .bind(subtotal_cents)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'dispute_refund')",
        )
        .bind(Uuid::now_v7())
        .bind(buyer_id)
        .bind(subtotal_cents)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "dispute.resolved",
        "order_dispute",
        Some(dispute_id),
        serde_json::json!({ "order_id": order_id, "decision": decision }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopRefundRateDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub total_orders: i64,
    pub refunded_or_cancelled: i64,
    pub refund_rate_pct: f64,
    pub refunded_cents: i64,
}

pub async fn get_refund_rate_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopRefundRateDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawRefund {
        shop_id: Uuid,
        shop_name: String,
        total_orders: i64,
        refunded_or_cancelled: i64,
        refunded_cents: i64,
    }

    let rows = sqlx::query_as::<_, RawRefund>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS total_orders,
            COUNT(o.id) FILTER (WHERE o.status IN ('cancelled', 'refunded'))::BIGINT AS refunded_or_cancelled,
            COALESCE(SUM(CASE WHEN o.status IN ('cancelled', 'refunded') THEN o.subtotal_cents ELSE 0 END), 0)::BIGINT AS refunded_cents
        FROM shops s
        LEFT JOIN orders o ON o.shop_id = s.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY s.id, s.name
        HAVING COUNT(o.id) > 0
        ORDER BY refunded_or_cancelled DESC, total_orders DESC
        LIMIT 20
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let refund_rate_pct = if r.total_orders > 0 {
                ((r.refunded_or_cancelled as f64 / r.total_orders as f64) * 10_000.0).round()
                    / 100.0
            } else {
                0.0
            };
            ShopRefundRateDto {
                shop_id: r.shop_id,
                shop_name: r.shop_name,
                total_orders: r.total_orders,
                refunded_or_cancelled: r.refunded_or_cancelled,
                refund_rate_pct,
                refunded_cents: r.refunded_cents,
            }
        })
        .collect();

    Ok(Json(out))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SearchTermStatDto {
    pub query: String,
    pub search_count: i64,
    pub avg_results: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TopSearchAnalyticsDto {
    pub top_queries: Vec<SearchTermStatDto>,
    pub zero_result_gaps: Vec<SearchTermStatDto>,
}

