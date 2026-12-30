//! `auth::security` — modular handlers and DTOs.

use super::*;

#[utoipa::path(
    get,
    path = "/api/v1/auth/me",
    tag = "Auth",
    responses((status = 200, description = "Authenticated user profile", body = UserDto))
)]
pub async fn me(State(state): State<AppState>, auth: AuthUser) -> Result<Json<UserDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let suspended: Option<bool> =
        sqlx::query_scalar("SELECT is_suspended FROM users WHERE id = $1")
            .bind(auth.user_id)
            .fetch_optional(pool)
            .await?;
    if suspended == Some(true) {
        return Err(AppError::Forbidden("account is suspended".to_string()));
    }

    let user = sqlx::query_as::<_, UserDto>(
        "SELECT id, email, display_name, role, created_at FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    Ok(Json(user))
}

/// PDPA / GDPR self-service personal data export (profile, addresses, orders, reviews, wallet).
pub async fn export_my_data(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl axum::response::IntoResponse, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let user = sqlx::query_as::<_, UserDto>(
        "SELECT id, email, display_name, role, created_at FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    let addresses = sqlx::query_as::<_, AddressDto>(
        "SELECT id, label, recipient_name, phone, line1, city, postal_code, is_default, created_at FROM addresses WHERE user_id = $1 ORDER BY created_at DESC",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    let order_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE buyer_id = $1")
            .bind(auth.user_id)
            .fetch_one(&pool)
            .await?;

    let review_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM reviews WHERE buyer_id = $1")
            .bind(auth.user_id)
            .fetch_one(&pool)
            .await?;

    let wallet_balance_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT balance_cents FROM wallet_accounts WHERE user_id = $1), 0)",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    if let Some(write_pool) = &state.db {
        crate::modules::commerce::record_audit_log(
            write_pool,
            auth.user_id,
            &auth.role,
            "auth.pdpa_data_exported",
            "user",
            Some(auth.user_id),
            serde_json::json!({ "order_count": order_count, "review_count": review_count }),
            None,
        )
        .await;
    }

    let payload = serde_json::json!({
        "exported_at": Utc::now().to_rfc3339(),
        "compliance": "PDPA / GDPR Self-Service Export",
        "user": user,
        "addresses": addresses,
        "summary": {
            "order_count": order_count,
            "review_count": review_count,
            "wallet_balance_cents": wallet_balance_cents
        }
    });

    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/json; charset=utf-8",
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"my-marketplace-data.json\"",
            ),
        ],
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string()),
    ))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReferralSummaryDto {
    pub referral_code: String,
    pub total_referrals: i64,
    pub total_earned_cents: i64,
}

pub async fn get_my_referrals(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ReferralSummaryDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let code: Option<String> =
        sqlx::query_scalar("SELECT referral_code FROM users WHERE id = $1")
            .bind(auth.user_id)
            .fetch_optional(&pool)
            .await?
            .flatten();
    let referral_code =
        code.unwrap_or_else(|| auth.user_id.simple().to_string()[..8].to_uppercase());

    let (total_referrals, total_earned_cents): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(SUM(reward_cents), 0)::BIGINT FROM referral_redemptions WHERE referrer_id = $1",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(ReferralSummaryDto {
        referral_code,
        total_referrals,
        total_earned_cents,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/addresses",
    tag = "Auth",
    responses((status = 200, description = "User shipping addresses", body = [AddressDto]))
)]
pub async fn list_addresses(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<AddressDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, AddressDto>(
        r#"
        SELECT id, label, recipient_name, phone, line1, city, postal_code, is_default, created_at
        FROM addresses
        WHERE user_id = $1
        ORDER BY is_default DESC, created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[utoipa::path(
    post,
    path = "/api/v1/addresses",
    tag = "Auth",
    request_body = CreateAddressRequest,
    responses((status = 201, description = "Shipping address added", body = AddressDto))
)]
pub async fn create_address(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAddressRequest>,
) -> Result<(StatusCode, Json<AddressDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    if payload.recipient_name.trim().is_empty() || payload.line1.trim().is_empty() {
        return Err(AppError::BadRequest(
            "recipient_name and line1 are required".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    if payload.is_default {
        sqlx::query("UPDATE addresses SET is_default = FALSE WHERE user_id = $1")
            .bind(auth.user_id)
            .execute(&mut *tx)
            .await?;
    }

    let addr = sqlx::query_as::<_, AddressDto>(
        r#"
        INSERT INTO addresses (id, user_id, label, recipient_name, phone, line1, city, postal_code, is_default)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id, label, recipient_name, phone, line1, city, postal_code, is_default, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(payload.label.trim())
    .bind(payload.recipient_name.trim())
    .bind(payload.phone.trim())
    .bind(payload.line1.trim())
    .bind(payload.city.trim())
    .bind(payload.postal_code.trim())
    .bind(payload.is_default)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(addr)))
}

#[utoipa::path(
    delete,
    path = "/api/v1/addresses/{id}",
    tag = "Auth",
    params(("id" = Uuid, Path, description = "Address ID")),
    responses((status = 204, description = "Address removed"))
)]
pub async fn delete_address(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query("DELETE FROM addresses WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("address not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/2fa/setup",
    tag = "Auth",
    responses((status = 200, description = "Generated TOTP secret and otpauth URI", body = TwoFaSetupResponse))
)]
pub async fn setup_2fa(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TwoFaSetupResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let secret = Uuid::now_v7().simple().to_string().to_uppercase();
    sqlx::query("UPDATE users SET totp_secret = $1, updated_at = NOW() WHERE id = $2")
        .bind(&secret)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    let now = Utc::now().timestamp().max(0) as u64;
    let current_dev_code = compute_totp_code(&secret, now);
    let otpauth_uri = format!(
        "otpauth://totp/RustMarketplace:{}?secret={secret}&issuer=RustMarketplace",
        auth.email
    );

    Ok(Json(TwoFaSetupResponse {
        secret,
        otpauth_uri,
        current_dev_code,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/2fa/verify",
    tag = "Auth",
    request_body = VerifyTwoFaRequest,
    responses((status = 200, description = "2FA TOTP verified and enabled", body = TwoFaStatusResponse))
)]
pub async fn verify_2fa(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<VerifyTwoFaRequest>,
) -> Result<Json<TwoFaStatusResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let secret: Option<String> = sqlx::query_scalar("SELECT totp_secret FROM users WHERE id = $1")
        .bind(auth.user_id)
        .fetch_optional(pool)
        .await?
        .flatten();

    let secret =
        secret.ok_or_else(|| AppError::BadRequest("run /auth/2fa/setup first".to_string()))?;

    let now = Utc::now().timestamp().max(0) as u64;
    let code = payload.code.trim();
    let valid = [now.saturating_sub(30), now, now + 30]
        .iter()
        .any(|t| compute_totp_code(&secret, *t) == code);

    if !valid {
        return Err(AppError::Unauthorized("invalid 2FA TOTP code".to_string()));
    }

    sqlx::query("UPDATE users SET totp_enabled = TRUE, updated_at = NOW() WHERE id = $1")
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(Json(TwoFaStatusResponse { totp_enabled: true }))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/2fa/disable",
    tag = "Auth",
    responses((status = 200, description = "2FA TOTP disabled", body = TwoFaStatusResponse))
)]
pub async fn disable_2fa(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TwoFaStatusResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "UPDATE users SET totp_enabled = FALSE, totp_secret = NULL, updated_at = NOW() WHERE id = $1",
    )
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    Ok(Json(TwoFaStatusResponse {
        totp_enabled: false,
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/auth/sessions",
    tag = "Auth",
    responses((status = 200, description = "Active refresh-token sessions for current user", body = [ActiveSessionDto]))
)]
pub async fn list_active_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ActiveSessionDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ActiveSessionDto>(
        r#"
        SELECT id, created_at, expires_at
        FROM refresh_tokens
        WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    delete,
    path = "/api/v1/auth/sessions/{id}",
    tag = "Auth",
    params(("id" = Uuid, Path, description = "Session ID")),
    responses((status = 204, description = "Session revoked"))
)]
pub async fn revoke_session(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(session_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(session_id)
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("active session not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LogoutAllResponse {
    pub revoked_count: u64,
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout-all",
    tag = "Auth",
    responses((status = 200, description = "Revoked all active refresh-token sessions for current user", body = LogoutAllResponse))
)]
pub async fn logout_all_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<LogoutAllResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    Ok(Json(LogoutAllResponse {
        revoked_count: res.rows_affected(),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangePasswordResponse {
    pub message: &'static str,
    pub revoked_sessions: u64,
}

/// Authenticated password change that verifies current password and atomically revokes all refresh sessions.
pub async fn change_password(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<ChangePasswordResponse>, AppError> {
    if payload.new_password.len() < 8 {
        return Err(AppError::BadRequest(
            "new_password must be at least 8 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let current_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(auth.user_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    if !verify_password(&payload.current_password, &current_hash)? {
        return Err(AppError::Unauthorized(
            "current password is incorrect".to_string(),
        ));
    }

    let new_hash = hash_password(&payload.new_password)?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
        .bind(&new_hash)
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;

    let revoked = sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    tx.commit().await?;

    Ok(Json(ChangePasswordResponse {
        message: "Password updated and all active sessions revoked",
        revoked_sessions: revoked,
    }))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct TaxProfileDto {
    pub entity_name: String,
    pub tax_id: String,
    pub branch_code: String,
    pub billing_address: String,
}

