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

mod session;
mod security;
mod account;

pub use session::*;
pub use security::*;
pub use account::*;
