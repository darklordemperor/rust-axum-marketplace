use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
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
        .route("/api/v1/auth/me", get(me))
        .route(
            "/api/v1/addresses",
            get(list_addresses).post(create_address),
        )
        .route("/api/v1/addresses/{id}", delete(delete_address))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterRequest {
    pub email: String,
    pub password: String,
    pub display_name: String,
    #[serde(default = "default_role")]
    pub role: String,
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
    let user = sqlx::query_as::<_, UserDto>(
        r#"
        INSERT INTO users (id, email, password_hash, display_name, role)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, email, display_name, role, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&email)
    .bind(&password_hash)
    .bind(&display_name)
    .bind(&role)
    .fetch_one(pool)
    .await?;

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
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let email = payload.email.trim().to_lowercase();
    let record = sqlx::query_as::<_, UserWithPassword>(
        r#"
        SELECT id, email, password_hash, display_name, role, created_at
        FROM users
        WHERE email = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Unauthorized("invalid email or password".to_string()))?;

    if !verify_password(&payload.password, &record.password_hash)? {
        return Err(AppError::Unauthorized(
            "invalid email or password".to_string(),
        ));
    }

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

    if revoked_at.is_some() || expires_at < Utc::now() {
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

    let user = sqlx::query_as::<_, UserDto>(
        "SELECT id, email, display_name, role, created_at FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    Ok(Json(user))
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
