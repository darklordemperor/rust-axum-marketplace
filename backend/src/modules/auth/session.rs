//! `auth::session` — modular handlers and DTOs.

use super::*;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: String,
    #[serde(default = "default_role")]
    pub role: String,
    pub referral_code: Option<String>,
}

pub(super) fn default_role() -> String {
    "buyer".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LogoutRequest {
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ActiveSessionDto {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TwoFaSetupResponse {
    pub secret: String,
    pub otpauth_uri: String,
    pub current_dev_code: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VerifyTwoFaRequest {
    pub code: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TwoFaStatusResponse {
    pub totp_enabled: bool,
}

/// Computes a 6-digit RFC 6238-style TOTP code for a given secret and 30-second time step.
pub fn compute_totp_code(secret: &str, unix_secs: u64) -> String {
    use crate::modules::orders::compute_hmac_sha256_hex;
    let step = (unix_secs / 30).to_be_bytes();
    let hex = compute_hmac_sha256_hex(secret.as_bytes(), &step);
    let num = u32::from_str_radix(&hex[..8], 16).unwrap_or(0) % 1_000_000;
    format!("{num:06}")
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VerifyEmailRequest {
    pub token: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ActionTokenResponse {
    pub message: String,
    pub dev_token: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserDto {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub user: UserDto,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AddressDto {
    pub id: Uuid,
    pub label: String,
    pub recipient_name: String,
    pub phone: String,
    pub line1: String,
    pub city: String,
    pub postal_code: String,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAddressRequest {
    #[serde(default = "default_label")]
    pub label: String,
    pub recipient_name: String,
    pub phone: String,
    pub line1: String,
    pub city: String,
    pub postal_code: String,
    #[serde(default)]
    pub is_default: bool,
}

pub(super) fn default_label() -> String {
    "Home".to_string()
}

#[derive(FromRow)]
pub(super) struct UserWithPassword {
    id: Uuid,
    email: String,
    password_hash: String,
    display_name: String,
    role: String,
    is_suspended: bool,
    created_at: DateTime<Utc>,
}

pub(super) async fn issue_refresh_token(pool: &sqlx::PgPool, user_id: Uuid) -> Result<String, AppError> {
    let raw = generate_refresh_token();
    let hash = hash_refresh_token(&raw);
    let expires_at = Utc::now() + Duration::days(7);

    sqlx::query(
        r#"
        INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at)
        VALUES ($1, $2, $3, $4)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(&hash)
    .bind(expires_at)
    .execute(pool)
    .await?;

    Ok(raw)
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/register",
    tag = "Auth",
    request_body = RegisterRequest,
    responses((status = 201, description = "User registered", body = AuthResponse))
)]
pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthResponse>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let email = payload.email.trim().to_lowercase();
    let display_name = payload.display_name.trim().to_string();
    let role = payload.role.trim().to_lowercase();

    if !email.contains('@') || email.len() < 5 {
        return Err(AppError::BadRequest("valid email is required".to_string()));
    }
    if payload.password.len() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".to_string(),
        ));
    }
    if display_name.is_empty() {
        return Err(AppError::BadRequest("display_name is required".to_string()));
    }
    if role != "buyer" && role != "seller" {
        return Err(AppError::BadRequest(
            "role must be 'buyer' or 'seller'".to_string(),
        ));
    }

    let password_hash = hash_password(&payload.password)?;
    let new_user_id = Uuid::now_v7();
    let simple_id = new_user_id.simple().to_string();
    let own_ref_code = simple_id[simple_id.len() - 10..].to_uppercase();
    let user = sqlx::query_as::<_, UserDto>(
        r#"
        INSERT INTO users (id, email, password_hash, display_name, role, referral_code)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, email, display_name, role, created_at
        "#,
    )
    .bind(new_user_id)
    .bind(&email)
    .bind(&password_hash)
    .bind(&display_name)
    .bind(&role)
    .bind(&own_ref_code)
    .fetch_one(pool)
    .await?;

    // Batch 13: Optional referral code redemption (+100 THB to referrer and referee)
    if let Some(raw_code) = payload
        .referral_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let code_upper = raw_code.to_uppercase();
        if let Ok(Some(referrer_id)) = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM users WHERE UPPER(referral_code) = $1 AND id <> $2",
        )
        .bind(&code_upper)
        .bind(user.id)
        .fetch_optional(pool)
        .await
        {
            const REWARD_CENTS: i64 = 10_000;
            if sqlx::query(
                "INSERT INTO referral_redemptions (id, referrer_id, referee_id, reward_cents) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(referrer_id)
            .bind(user.id)
            .bind(REWARD_CENTS)
            .execute(pool)
            .await
            .is_ok()
            {
                for target_uid in [referrer_id, user.id] {
                    let _ = sqlx::query(
                        r#"
                        INSERT INTO wallet_accounts (user_id, balance_cents, points)
                        VALUES ($1, $2, 100)
                        ON CONFLICT (user_id)
                        DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, points = wallet_accounts.points + 100, updated_at = NOW()
                        "#,
                    )
                    .bind(target_uid)
                    .bind(REWARD_CENTS)
                    .execute(pool)
                    .await;
                    let _ = sqlx::query(
                        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason, reference_id) VALUES ($1, $2, $3, 100, 'referral_bonus', $4)",
                    )
                    .bind(Uuid::now_v7())
                    .bind(target_uid)
                    .bind(REWARD_CENTS)
                    .bind(user.id)
                    .execute(pool)
                    .await;
                }
            }
        }
    }

    let access_token = create_access_token(
        user.id,
        &user.email,
        &user.role,
        &state.config.jwt_secret,
        state.config.jwt_access_ttl_seconds,
    )?;
    let refresh_token = issue_refresh_token(pool, user.id).await?;

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            access_token,
            refresh_token,
            token_type: "Bearer",
            user,
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    tag = "Auth",
    request_body = LoginRequest,
    responses((status = 200, description = "Login succeeded", body = AuthResponse))
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let email = payload.email.trim().to_lowercase();
    const MAX_LOGIN_FAILURES: i64 = 5;
    let lockout_key = format!("auth:fail:{email}");

    let is_locked = if let Some(redis) = &state.redis {
        redis
            .get_i64(&lockout_key)
            .await
            .is_some_and(|n| n >= MAX_LOGIN_FAILURES)
    } else {
        state
            .metrics
            .is_login_locked_local(&email, MAX_LOGIN_FAILURES as u32)
    };
    if is_locked {
        state.metrics.inc_auth_lockout();
        return Err(AppError::TooManyRequests(
            "too many failed login attempts; account temporarily locked for 15 minutes".to_string(),
        ));
    }

    let record = sqlx::query_as::<_, UserWithPassword>(
        r#"
        SELECT id, email, password_hash, display_name, role, is_suspended, created_at
        FROM users
        WHERE email = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?;

    let Some(record) = record else {
        if let Some(redis) = &state.redis {
            let _ = redis.incr_with_ttl(&lockout_key, 900).await;
        } else {
            state.metrics.record_login_failure_local(&email);
        }
        return Err(AppError::Unauthorized(
            "invalid email or password".to_string(),
        ));
    };

    if !verify_password(&payload.password, &record.password_hash)? {
        let ip = headers
            .get("x-forwarded-for")
            .or_else(|| headers.get("x-real-ip"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("local");
        let ua = headers
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let _ = sqlx::query(
            "INSERT INTO login_history (id, user_id, ip_address, user_agent, outcome) VALUES ($1, $2, $3, $4, 'failed')",
        )
        .bind(Uuid::now_v7())
        .bind(record.id)
        .bind(ip)
        .bind(ua)
        .execute(pool)
        .await;

        let count = if let Some(redis) = &state.redis {
            redis.incr_with_ttl(&lockout_key, 900).await.unwrap_or(1)
        } else {
            i64::from(state.metrics.record_login_failure_local(&email))
        };
        if count >= MAX_LOGIN_FAILURES {
            state.metrics.inc_auth_lockout();
            crate::modules::commerce::record_audit_log(
                pool,
                record.id,
                &record.role,
                "auth.account_locked",
                "user",
                Some(record.id),
                serde_json::json!({ "email": email, "failures": count }),
                None,
            )
            .await;
            return Err(AppError::TooManyRequests(
                "too many failed login attempts; account temporarily locked for 15 minutes"
                    .to_string(),
            ));
        }
        return Err(AppError::Unauthorized(
            "invalid email or password".to_string(),
        ));
    }
    if record.is_suspended {
        return Err(AppError::Forbidden("account is suspended".to_string()));
    }

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix(&lockout_key).await;
    } else {
        state.metrics.clear_login_failures_local(&email);
    }

    let ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("local");
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let _ = sqlx::query(
        "INSERT INTO login_history (id, user_id, ip_address, user_agent, outcome) VALUES ($1, $2, $3, $4, 'success')",
    )
    .bind(Uuid::now_v7())
    .bind(record.id)
    .bind(ip)
    .bind(ua)
    .execute(pool)
    .await;

    let access_token = create_access_token(
        record.id,
        &record.email,
        &record.role,
        &state.config.jwt_secret,
        state.config.jwt_access_ttl_seconds,
    )?;
    let refresh_token = issue_refresh_token(pool, record.id).await?;

    Ok(Json(AuthResponse {
        access_token,
        refresh_token,
        token_type: "Bearer",
        user: UserDto {
            id: record.id,
            email: record.email,
            display_name: record.display_name,
            role: record.role,
            created_at: record.created_at,
        },
    }))
}

#[derive(FromRow)]
pub(super) struct RefreshTokenRow {
    id: Uuid,
    user_id: Uuid,
    expires_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/refresh",
    tag = "Auth",
    request_body = RefreshRequest,
    responses(
        (status = 200, description = "Rotated access and refresh tokens", body = AuthResponse),
        (status = 401, description = "Invalid or revoked refresh token", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn refresh_session(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let hash = hash_refresh_token(payload.refresh_token.trim());
    let mut tx = pool.begin().await?;

    let token_row = sqlx::query_as::<_, RefreshTokenRow>(
        r#"
        SELECT id, user_id, expires_at, revoked_at
        FROM refresh_tokens
        WHERE token_hash = $1
        FOR UPDATE
        "#,
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::Unauthorized("invalid refresh token".to_string()))?;

    let RefreshTokenRow {
        id: token_id,
        user_id,
        expires_at,
        revoked_at,
    } = token_row;

    if revoked_at.is_some() {
        // OWASP Refresh Token Reuse Detection: revoke entire session family for this user!
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        state.metrics.inc_refresh_reuse();
        crate::modules::commerce::record_audit_log(
            pool,
            user_id,
            "system",
            "auth.refresh_token_reuse_detected",
            "user",
            Some(user_id),
            serde_json::json!({ "reused_token_id": token_id }),
            None,
        )
        .await;
        return Err(AppError::Unauthorized(
            "refresh token reuse detected; all active sessions have been revoked".to_string(),
        ));
    }
    if expires_at < Utc::now() {
        return Err(AppError::Unauthorized(
            "refresh token expired or revoked".to_string(),
        ));
    }

    // Rotate: revoke old refresh token and issue a fresh one
    sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE id = $1")
        .bind(token_id)
        .execute(&mut *tx)
        .await?;

    let new_raw = generate_refresh_token();
    let new_hash = hash_refresh_token(&new_raw);
    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(&new_hash)
    .bind(Utc::now() + Duration::days(7))
    .execute(&mut *tx)
    .await?;

    let suspended: bool = sqlx::query_scalar("SELECT is_suspended FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if suspended {
        return Err(AppError::Forbidden("account is suspended".to_string()));
    }

    let user = sqlx::query_as::<_, UserDto>(
        "SELECT id, email, display_name, role, created_at FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    let access_token = create_access_token(
        user.id,
        &user.email,
        &user.role,
        &state.config.jwt_secret,
        state.config.jwt_access_ttl_seconds,
    )?;

    Ok(Json(AuthResponse {
        access_token,
        refresh_token: new_raw,
        token_type: "Bearer",
        user,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    tag = "Auth",
    request_body = LogoutRequest,
    responses((status = 204, description = "Session revoked in Redis and PostgreSQL"))
)]
pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<LogoutRequest>,
) -> Result<StatusCode, AppError> {
    let now = Utc::now().timestamp().max(0) as u64;
    let remaining_ttl = (auth.exp as u64).saturating_sub(now).max(60);

    if let Some(redis) = &state.redis {
        redis.revoke_jti(&auth.jti.to_string(), remaining_ttl).await;
    }

    if let (Some(pool), Some(raw_rt)) = (&state.db, payload.refresh_token.as_deref()) {
        let hash = hash_refresh_token(raw_rt.trim());
        let _ = sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE token_hash = $1 AND user_id = $2",
        )
        .bind(&hash)
        .bind(auth.user_id)
        .execute(pool)
        .await;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/request-verify",
    tag = "Auth",
    responses((status = 200, description = "Verification email sent to Mailpit", body = ActionTokenResponse))
)]
pub async fn request_email_verification(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ActionTokenResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let raw = format!("ve_{}", Uuid::now_v7().simple());
    let hash = hash_refresh_token(&raw);
    sqlx::query(
        "INSERT INTO auth_action_tokens (id, user_id, token_hash, purpose, expires_at) VALUES ($1, $2, $3, 'verify_email', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&hash)
    .bind(Utc::now() + Duration::hours(24))
    .execute(pool)
    .await?;

    state
        .mailer
        .send_plain(
            &auth.email,
            "Verify your Marketplace email",
            &format!("Use verification token: {raw}"),
        )
        .await;

    Ok(Json(ActionTokenResponse {
        message: "Verification email dispatched to Mailpit".to_string(),
        dev_token: Some(raw),
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/verify-email",
    tag = "Auth",
    request_body = VerifyEmailRequest,
    responses((status = 204, description = "Email verified"))
)]
pub async fn verify_email(
    State(state): State<AppState>,
    Json(payload): Json<VerifyEmailRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let hash = hash_refresh_token(payload.token.trim());
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, user_id FROM auth_action_tokens WHERE token_hash = $1 AND purpose = 'verify_email' AND used_at IS NULL AND expires_at > NOW() FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;

    let (tid, uid) = row
        .ok_or_else(|| AppError::BadRequest("invalid or expired verification token".to_string()))?;
    sqlx::query("UPDATE auth_action_tokens SET used_at = NOW() WHERE id = $1")
        .bind(tid)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET email_verified = TRUE, updated_at = NOW() WHERE id = $1")
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/forgot-password",
    tag = "Auth",
    request_body = ForgotPasswordRequest,
    responses((status = 200, description = "Password reset token sent to Mailpit", body = ActionTokenResponse))
)]
pub async fn forgot_password(
    State(state): State<AppState>,
    Json(payload): Json<ForgotPasswordRequest>,
) -> Result<Json<ActionTokenResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let email = payload.email.trim().to_lowercase();
    let uid: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(&email)
        .fetch_optional(pool)
        .await?;

    let mut dev_token = None;
    if let Some(user_id) = uid {
        let raw = format!("pr_{}", Uuid::now_v7().simple());
        let hash = hash_refresh_token(&raw);
        sqlx::query(
            "INSERT INTO auth_action_tokens (id, user_id, token_hash, purpose, expires_at) VALUES ($1, $2, $3, 'reset_password', $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(&hash)
        .bind(Utc::now() + Duration::hours(1))
        .execute(pool)
        .await?;

        state
            .mailer
            .send_plain(
                &email,
                "Reset your Marketplace password",
                &format!("Use password reset token: {raw}"),
            )
            .await;
        dev_token = Some(raw);
    }

    Ok(Json(ActionTokenResponse {
        message: "If that email exists, a reset token was sent to Mailpit".to_string(),
        dev_token,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/reset-password",
    tag = "Auth",
    request_body = ResetPasswordRequest,
    responses((status = 204, description = "Password updated"))
)]
pub async fn reset_password(
    State(state): State<AppState>,
    Json(payload): Json<ResetPasswordRequest>,
) -> Result<StatusCode, AppError> {
    if payload.new_password.len() < 8 {
        return Err(AppError::BadRequest(
            "new_password must be at least 8 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let hash = hash_refresh_token(payload.token.trim());
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, user_id FROM auth_action_tokens WHERE token_hash = $1 AND purpose = 'reset_password' AND used_at IS NULL AND expires_at > NOW() FOR UPDATE",
    )
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;

    let (tid, uid) =
        row.ok_or_else(|| AppError::BadRequest("invalid or expired reset token".to_string()))?;
    let new_pw_hash = hash_password(&payload.new_password)?;

    sqlx::query("UPDATE auth_action_tokens SET used_at = NOW() WHERE id = $1")
        .bind(tid)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
        .bind(&new_pw_hash)
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(uid)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

