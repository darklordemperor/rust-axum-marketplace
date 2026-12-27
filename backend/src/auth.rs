use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use chrono::Utc;
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{error::AppError, state::AppState};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub jti: Uuid,
    pub sub: Uuid,
    pub email: String,
    pub role: String,
    pub iat: usize,
    pub exp: usize,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub jti: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub role: String,
    pub exp: usize,
}

impl AuthUser {
    pub fn require_seller_or_admin(&self) -> Result<(), AppError> {
        if self.role == "seller" || self.role == "admin" {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "seller or admin role required".to_string(),
            ))
        }
    }
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))
}

pub fn verify_password(password: &str, password_hash: &str) -> Result<bool, AppError> {
    let parsed = PasswordHash::new(password_hash)
        .map_err(|e| AppError::Internal(format!("stored password hash invalid: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

pub fn hash_refresh_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let bytes = hasher.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn generate_refresh_token() -> String {
    format!("rt_{}_{}", Uuid::now_v7().simple(), Uuid::now_v7().simple())
}

pub fn create_access_token(
    user_id: Uuid,
    email: &str,
    role: &str,
    secret: &str,
    ttl_seconds: i64,
) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        jti: Uuid::now_v7(),
        sub: user_id,
        email: email.to_string(),
        role: role.to_string(),
        iat: now as usize,
        exp: (now + ttl_seconds.max(60)) as usize,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("token signing failed: {e}")))
}

pub fn decode_access_token(token: &str, secret: &str) -> Result<Claims, AppError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|_| AppError::Unauthorized("invalid or expired token".to_string()))
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        // Batch 14: Support B2B Merchant API Key authentication via X-Api-Key
        if let Some(raw_key) = parts
            .headers
            .get("x-api-key")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pool = state.db.as_ref().ok_or_else(|| {
                AppError::ServiceUnavailable("Database is not connected".to_string())
            })?;
            let key_hash = hash_refresh_token(raw_key);
            let row: Option<(Uuid, Uuid, String, String, bool, Vec<String>)> = sqlx::query_as(
                r#"
                SELECT k.id, u.id, u.email, u.role, u.is_suspended, k.scopes
                FROM api_keys k
                JOIN users u ON u.id = k.user_id
                WHERE k.key_hash = $1 AND k.revoked_at IS NULL
                "#,
            )
            .bind(&key_hash)
            .fetch_optional(pool)
            .await?;

            let (key_id, user_id, email, role, is_suspended, scopes) =
                row.ok_or_else(|| AppError::Unauthorized("invalid or revoked API key".to_string()))?;
            if is_suspended {
                return Err(AppError::Forbidden("account is suspended".to_string()));
            }
            // Enforce write scope on mutating HTTP methods
            let is_write = !matches!(
                parts.method,
                axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
            );
            if is_write && !scopes.iter().any(|s| s.starts_with("write:") || s == "*") {
                return Err(AppError::Forbidden(
                    "API key is read-only; write:* scope required for this method".to_string(),
                ));
            }
            let _ = sqlx::query("UPDATE api_keys SET last_used_at = NOW() WHERE id = $1")
                .bind(key_id)
                .execute(pool)
                .await;

            return Ok(AuthUser {
                jti: key_id,
                user_id,
                email,
                role,
                exp: (Utc::now().timestamp() + 3600) as usize,
            });
        }

        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("missing Authorization header".to_string()))?;

        let token = header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("expected Bearer token".to_string()))?;

        let claims = decode_access_token(token, &state.config.jwt_secret)?;

        if let Some(redis) = &state.redis
            && redis.is_jti_revoked(&claims.jti.to_string()).await
        {
            return Err(AppError::Unauthorized("token has been revoked".to_string()));
        }

        Ok(AuthUser {
            jti: claims.jti,
            user_id: claims.sub,
            email: claims.email,
            role: claims.role,
            exp: claims.exp,
        })
    }
}
