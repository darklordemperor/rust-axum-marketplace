use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{
        AuthUser, create_access_token, generate_refresh_token, hash_password, hash_refresh_token,
        verify_password,
    },
    error::AppError,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/refresh", post(refresh_session))
        .route("/api/v1/auth/logout", post(logout))
        .route(
            "/api/v1/auth/request-verify",
            post(request_email_verification),
        )
        .route("/api/v1/auth/verify-email", post(verify_email))
        .route("/api/v1/auth/forgot-password", post(forgot_password))
        .route("/api/v1/auth/reset-password", post(reset_password))
        .route("/api/v1/auth/2fa/setup", post(setup_2fa))
        .route("/api/v1/auth/2fa/verify", post(verify_2fa))
        .route("/api/v1/auth/2fa/disable", post(disable_2fa))
        .route("/api/v1/auth/sessions", get(list_active_sessions))
        .route("/api/v1/auth/sessions/{id}", delete(revoke_session))
        .route("/api/v1/auth/logout-all", post(logout_all_sessions))
        .route("/api/v1/auth/change-password", post(change_password))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/me/profile", axum::routing::patch(update_my_profile))
        .route("/api/v1/auth/me/export", get(export_my_data))
        .route("/api/v1/auth/me/delete-account", post(delete_my_account))
        .route(
            "/api/v1/auth/me/consents",
            get(list_my_consents).post(record_my_consent),
        )
        .route(
            "/api/v1/auth/me/tax-profile",
            get(get_tax_profile).put(upsert_tax_profile),
        )
        .route(
            "/api/v1/auth/me/digest-prefs",
            get(get_digest_prefs).put(upsert_digest_prefs),
        )
        .route(
            "/api/v1/auth/me/bookmarks",
            get(list_shop_bookmarks).post(add_shop_bookmark),
        )
        .route(
            "/api/v1/auth/me/bookmarks/{shop_id}",
            delete(remove_shop_bookmark),
        )
        .route(
            "/api/v1/auth/me/size-profile",
            get(get_size_profile)
                .put(upsert_size_profile)
                .delete(delete_size_profile),
        )
        .route("/api/v1/auth/login-history", get(list_login_history))
        .route("/api/v1/auth/security-checkup", get(get_security_checkup))
        .route("/api/v1/referrals/me", get(get_my_referrals))
        .route(
            "/api/v1/addresses",
            get(list_addresses).post(create_address),
        )
        .route("/api/v1/addresses/{id}", delete(delete_address))
        .route(
            "/api/v1/account/gift-recipients",
            get(list_gift_recipients).post(create_gift_recipient),
        )
        .route(
            "/api/v1/account/gift-recipients/{id}",
            delete(delete_gift_recipient),
        )
        .route(
            "/api/v1/account/space-presets",
            get(list_space_presets).post(create_space_preset),
        )
        .route(
            "/api/v1/account/space-presets/{id}",
            delete(delete_space_preset),
        )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: String,
    #[serde(default = "default_role")]
    pub role: String,
    pub referral_code: Option<String>,
}

fn default_role() -> String {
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

fn default_label() -> String {
    "Home".to_string()
}

#[derive(FromRow)]
struct UserWithPassword {
    id: Uuid,
    email: String,
    password_hash: String,
    display_name: String,
    role: String,
    is_suspended: bool,
    created_at: DateTime<Utc>,
}

async fn issue_refresh_token(pool: &sqlx::PgPool, user_id: Uuid) -> Result<String, AppError> {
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
struct RefreshTokenRow {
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

pub async fn get_tax_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Option<TaxProfileDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, TaxProfileDto>(
        "SELECT entity_name, tax_id, branch_code, billing_address FROM user_tax_profiles WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_tax_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<TaxProfileDto>,
) -> Result<Json<TaxProfileDto>, AppError> {
    let entity = payload.entity_name.trim().to_string();
    let tax_id = payload.tax_id.trim().to_string();
    if entity.len() < 2 || tax_id.len() < 10 || tax_id.len() > 20 {
        return Err(AppError::BadRequest(
            "entity_name and valid tax_id (10..20 chars) are required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, TaxProfileDto>(
        r#"
        INSERT INTO user_tax_profiles (user_id, entity_name, tax_id, branch_code, billing_address, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            entity_name = EXCLUDED.entity_name,
            tax_id = EXCLUDED.tax_id,
            branch_code = EXCLUDED.branch_code,
            billing_address = EXCLUDED.billing_address,
            updated_at = NOW()
        RETURNING entity_name, tax_id, branch_code, billing_address
        "#,
    )
    .bind(auth.user_id)
    .bind(&entity)
    .bind(&tax_id)
    .bind(payload.branch_code.trim())
    .bind(payload.billing_address.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(row))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct LoginHistoryDto {
    pub id: Uuid,
    pub ip_address: String,
    pub user_agent: String,
    pub outcome: String,
    pub created_at: DateTime<Utc>,
}

pub async fn list_login_history(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<LoginHistoryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, LoginHistoryDto>(
        "SELECT id, ip_address, user_agent, outcome, created_at FROM login_history WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteAccountRequest {
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeleteAccountResponse {
    pub anonymized_email: String,
    pub status: &'static str,
}

/// PDPA Right-to-Erasure: verifies password, anonymizes PII, suspends account, and revokes all tokens & API keys.
pub async fn delete_my_account(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<DeleteAccountRequest>,
) -> Result<Json<DeleteAccountResponse>, AppError> {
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

    if !verify_password(&payload.password, &current_hash)? {
        return Err(AppError::Unauthorized(
            "password confirmation failed".to_string(),
        ));
    }

    let anon_email = format!("deleted-{}@anonymized.local", &auth.user_id.simple().to_string()[20..]);
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE users SET email = $1, display_name = 'Deleted User', is_suspended = TRUE, updated_at = NOW() WHERE id = $2",
    )
    .bind(&anon_email)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(Json(DeleteAccountResponse {
        anonymized_email: anon_email,
        status: "anonymized_and_deactivated",
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserConsentDto {
    pub id: Uuid,
    pub consent_type: String,
    pub policy_version: String,
    pub granted: bool,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordConsentRequest {
    pub consent_type: String,
    #[serde(default = "default_policy_ver")]
    pub policy_version: String,
    pub granted: bool,
}

fn default_policy_ver() -> String {
    "v1.0".to_string()
}

pub async fn list_my_consents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<UserConsentDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, UserConsentDto>(
        "SELECT id, consent_type, policy_version, granted, recorded_at FROM user_consents WHERE user_id = $1 ORDER BY recorded_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn record_my_consent(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RecordConsentRequest>,
) -> Result<(StatusCode, Json<UserConsentDto>), AppError> {
    let ct = payload.consent_type.trim().to_lowercase();
    if !matches!(ct.as_str(), "privacy_policy" | "marketing_email" | "analytics_cookies") {
        return Err(AppError::BadRequest(
            "consent_type must be privacy_policy, marketing_email, or analytics_cookies"
                .to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, UserConsentDto>(
        "INSERT INTO user_consents (id, user_id, consent_type, policy_version, granted) VALUES ($1, $2, $3, $4, $5) RETURNING id, consent_type, policy_version, granted, recorded_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&ct)
    .bind(payload.policy_version.trim())
    .bind(payload.granted)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecurityCheckupDto {
    pub score: i32,
    pub totp_enabled: bool,
    pub email_verified: bool,
    pub active_sessions: i64,
    pub recommendations: Vec<&'static str>,
}

pub async fn get_security_checkup(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecurityCheckupDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (totp_enabled, email_verified): (bool, bool) = sqlx::query_as(
        "SELECT COALESCE(totp_enabled, FALSE), COALESCE(email_verified, FALSE) FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let active_sessions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM refresh_tokens WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let mut score = 40;
    let mut recommendations = Vec::new();
    if totp_enabled {
        score += 35;
    } else {
        recommendations.push("Enable 2FA (TOTP) authenticator for stronger login protection");
    }
    if email_verified {
        score += 15;
    } else {
        recommendations.push("Verify your email address");
    }
    if active_sessions <= 3 {
        score += 10;
    } else {
        recommendations.push("Review and revoke unused active login sessions");
    }

    Ok(Json(SecurityCheckupDto {
        score,
        totp_enabled,
        email_verified,
        active_sessions,
        recommendations,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProfileRequest {
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub bio: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserProfileDto {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub bio: Option<String>,
}

pub async fn update_my_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<UserProfileDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let clean_name = payload
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() >= 2)
        .map(|s| s.chars().take(80).collect::<String>());
    let clean_avatar = payload
        .avatar_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_bio = payload
        .bio
        .as_deref()
        .map(str::trim)
        .map(|s| s.chars().take(300).collect::<String>());

    let dto = sqlx::query_as::<_, UserProfileDto>(
        r#"
        UPDATE users
        SET display_name = COALESCE($1, display_name),
            avatar_url = COALESCE($2, avatar_url),
            bio = COALESCE($3, bio),
            updated_at = NOW()
        WHERE id = $4
        RETURNING id, email, display_name, avatar_url, bio
        "#,
    )
    .bind(&clean_name)
    .bind(&clean_avatar)
    .bind(&clean_bio)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DigestPrefsDto {
    pub weekly_order_summary: bool,
    pub restock_digest: bool,
    pub shop_news_digest: bool,
    pub preferred_hour_utc: i16,
}

pub async fn get_digest_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DigestPrefsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, DigestPrefsDto>(
        "SELECT weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc FROM user_digest_prefs WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(DigestPrefsDto {
        weekly_order_summary: true,
        restock_digest: true,
        shop_news_digest: false,
        preferred_hour_utc: 2,
    });

    Ok(Json(row))
}

pub async fn upsert_digest_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<DigestPrefsDto>,
) -> Result<Json<DigestPrefsDto>, AppError> {
    if !(0..=23).contains(&payload.preferred_hour_utc) {
        return Err(AppError::BadRequest(
            "preferred_hour_utc must be 0..=23".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, DigestPrefsDto>(
        r#"
        INSERT INTO user_digest_prefs (user_id, weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            weekly_order_summary = EXCLUDED.weekly_order_summary,
            restock_digest = EXCLUDED.restock_digest,
            shop_news_digest = EXCLUDED.shop_news_digest,
            preferred_hour_utc = EXCLUDED.preferred_hour_utc,
            updated_at = NOW()
        RETURNING weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.weekly_order_summary)
    .bind(payload.restock_digest)
    .bind(payload.shop_news_digest)
    .bind(payload.preferred_hour_utc)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopBookmarkDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub shop_slug: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddShopBookmarkRequest {
    pub shop_id: Uuid,
}

pub async fn list_shop_bookmarks(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopBookmarkDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopBookmarkDto>(
        r#"
        SELECT b.shop_id, s.name AS shop_name, s.slug AS shop_slug, b.created_at
        FROM user_shop_bookmarks b
        JOIN shops s ON s.id = b.shop_id
        WHERE b.user_id = $1
        ORDER BY b.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_shop_bookmark(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<AddShopBookmarkRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO user_shop_bookmarks (user_id, shop_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(payload.shop_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::CREATED)
}

pub async fn remove_shop_bookmark(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_shop_bookmarks WHERE user_id = $1 AND shop_id = $2")
        .bind(auth.user_id)
        .bind(shop_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct UserSizeProfileDto {
    pub height_cm: Option<i16>,
    pub weight_kg: Option<i16>,
    pub shirt_size: String,
    pub shoe_size_eu: String,
}

pub async fn get_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UserSizeProfileDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, UserSizeProfileDto>(
        "SELECT height_cm, weight_kg, shirt_size, shoe_size_eu FROM user_size_profiles WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(UserSizeProfileDto {
        height_cm: None,
        weight_kg: None,
        shirt_size: String::new(),
        shoe_size_eu: String::new(),
    });

    Ok(Json(row))
}

pub async fn upsert_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UserSizeProfileDto>,
) -> Result<Json<UserSizeProfileDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, UserSizeProfileDto>(
        r#"
        INSERT INTO user_size_profiles (user_id, height_cm, weight_kg, shirt_size, shoe_size_eu, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            height_cm = EXCLUDED.height_cm,
            weight_kg = EXCLUDED.weight_kg,
            shirt_size = EXCLUDED.shirt_size,
            shoe_size_eu = EXCLUDED.shoe_size_eu,
            updated_at = NOW()
        RETURNING height_cm, weight_kg, shirt_size, shoe_size_eu
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.height_cm)
    .bind(payload.weight_kg)
    .bind(payload.shirt_size.trim())
    .bind(payload.shoe_size_eu.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn delete_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_size_profiles WHERE user_id = $1")
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftRecipientDto {
    pub id: Uuid,
    pub recipient_name: String,
    pub relationship: String,
    pub occasion_label: String,
    pub default_note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftRecipientRequest {
    pub recipient_name: String,
    #[serde(default)]
    pub relationship: String,
    #[serde(default)]
    pub occasion_label: String,
    #[serde(default)]
    pub default_note: String,
}

pub async fn list_gift_recipients(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GiftRecipientDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GiftRecipientDto>(
        "SELECT id, recipient_name, relationship, occasion_label, default_note, created_at FROM buyer_gift_recipients WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_gift_recipient(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftRecipientRequest>,
) -> Result<(StatusCode, Json<GiftRecipientDto>), AppError> {
    let name = payload.recipient_name.trim();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "recipient_name must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, GiftRecipientDto>(
        r#"
        INSERT INTO buyer_gift_recipients (id, user_id, recipient_name, relationship, occasion_label, default_note)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, recipient_name, relationship, occasion_label, default_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(name.chars().take(100).collect::<String>())
    .bind(payload.relationship.trim().chars().take(60).collect::<String>())
    .bind(payload.occasion_label.trim().chars().take(60).collect::<String>())
    .bind(payload.default_note.trim().chars().take(200).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_gift_recipient(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(recipient_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM buyer_gift_recipients WHERE id = $1 AND user_id = $2")
        .bind(recipient_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SpacePresetDto {
    pub id: Uuid,
    pub label: String,
    pub width_cm: f64,
    pub depth_cm: f64,
    pub height_cm: f64,
    pub notes: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSpacePresetRequest {
    pub label: String,
    pub width_cm: f64,
    pub depth_cm: f64,
    #[serde(default)]
    pub height_cm: f64,
    #[serde(default)]
    pub notes: String,
}

pub async fn list_space_presets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SpacePresetDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SpacePresetDto>(
        "SELECT id, label, width_cm, depth_cm, height_cm, notes, created_at FROM buyer_space_presets WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_space_preset(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSpacePresetRequest>,
) -> Result<(StatusCode, Json<SpacePresetDto>), AppError> {
    let label = payload.label.trim();
    if label.len() < 2 || payload.width_cm < 0.0 || payload.depth_cm < 0.0 || payload.height_cm < 0.0 {
        return Err(AppError::BadRequest(
            "label (>= 2 chars) and non-negative cm dimensions required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SpacePresetDto>(
        r#"
        INSERT INTO buyer_space_presets (id, user_id, label, width_cm, depth_cm, height_cm, notes)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, label, width_cm, depth_cm, height_cm, notes, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(label.chars().take(80).collect::<String>())
    .bind(payload.width_cm)
    .bind(payload.depth_cm)
    .bind(payload.height_cm)
    .bind(payload.notes.trim().chars().take(200).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_space_preset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(preset_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM buyer_space_presets WHERE id = $1 AND user_id = $2")
        .bind(preset_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}
