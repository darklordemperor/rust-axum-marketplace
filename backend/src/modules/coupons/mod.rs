use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/coupons", get(list_coupons).post(create_coupon))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CouponDto {
    pub id: Uuid,
    pub shop_id: Option<Uuid>,
    pub code: String,
    pub discount_type: String,
    pub discount_percent: i16,
    pub fixed_discount_cents: i64,
    pub auto_apply: bool,
    pub min_subtotal_cents: i64,
    pub max_uses: i32,
    pub used_count: i32,
    pub is_active: bool,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCouponRequest {
    pub shop_id: Option<Uuid>,
    pub code: String,
    #[serde(default = "default_discount_type")]
    pub discount_type: String,
    #[serde(default)]
    pub discount_percent: i16,
    #[serde(default)]
    pub fixed_discount_cents: i64,
    #[serde(default)]
    pub auto_apply: bool,
    #[serde(default)]
    pub min_subtotal_cents: i64,
    #[serde(default = "default_max_uses")]
    pub max_uses: i32,
}

fn default_discount_type() -> String {
    "percent".to_string()
}

fn default_max_uses() -> i32 {
    100
}

#[utoipa::path(
    get,
    path = "/api/v1/coupons",
    tag = "Coupons",
    responses((status = 200, description = "Active promo coupons & auto-apply promotions", body = [CouponDto]))
)]
pub async fn list_coupons(State(state): State<AppState>) -> Result<Json<Vec<CouponDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let coupons = sqlx::query_as::<_, CouponDto>(
        r#"
        SELECT id, shop_id, code, discount_type, discount_percent, fixed_discount_cents, auto_apply,
               min_subtotal_cents, max_uses, used_count, is_active, expires_at, created_at
        FROM coupons
        WHERE is_active = TRUE
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(coupons))
}

#[utoipa::path(
    post,
    path = "/api/v1/coupons",
    tag = "Coupons",
    request_body = CreateCouponRequest,
    responses((status = 201, description = "Coupon or auto-apply promotion created", body = CouponDto))
)]
pub async fn create_coupon(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCouponRequest>,
) -> Result<(StatusCode, Json<CouponDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let code = payload.code.trim().to_uppercase();
    if code.len() < 3
        || !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest(
            "coupon code must be at least 3 alphanumeric characters".to_string(),
        ));
    }

    let discount_type = payload.discount_type.trim().to_lowercase();
    if discount_type != "percent" && discount_type != "fixed" {
        return Err(AppError::BadRequest(
            "discount_type must be 'percent' or 'fixed'".to_string(),
        ));
    }
    if discount_type == "percent" && !(1..=90).contains(&payload.discount_percent) {
        return Err(AppError::BadRequest(
            "discount_percent must be between 1 and 90 for percent coupons".to_string(),
        ));
    }
    if discount_type == "fixed" && payload.fixed_discount_cents <= 0 {
        return Err(AppError::BadRequest(
            "fixed_discount_cents must be positive for fixed coupons".to_string(),
        ));
    }
    let stored_percent = if discount_type == "fixed" {
        1
    } else {
        payload.discount_percent
    };

    if let Some(shop_id) = payload.shop_id {
        let owner_id: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
            .bind(shop_id)
            .fetch_optional(pool)
            .await?;
        match owner_id {
            None => return Err(AppError::NotFound("shop not found".to_string())),
            Some(owner) if owner != auth.user_id && auth.role != "admin" => {
                return Err(AppError::Forbidden("you do not own this shop".to_string()));
            }
            _ => {}
        }
    } else if auth.role != "admin" {
        return Err(AppError::Forbidden(
            "only admins can create platform-wide coupons".to_string(),
        ));
    }

    let coupon = sqlx::query_as::<_, CouponDto>(
        r#"
        INSERT INTO coupons (id, shop_id, code, discount_type, discount_percent, fixed_discount_cents, auto_apply, min_subtotal_cents, max_uses)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id, shop_id, code, discount_type, discount_percent, fixed_discount_cents, auto_apply,
                  min_subtotal_cents, max_uses, used_count, is_active, expires_at, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&code)
    .bind(&discount_type)
    .bind(stored_percent)
    .bind(payload.fixed_discount_cents)
    .bind(payload.auto_apply)
    .bind(payload.min_subtotal_cents)
    .bind(payload.max_uses)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(coupon)))
}
