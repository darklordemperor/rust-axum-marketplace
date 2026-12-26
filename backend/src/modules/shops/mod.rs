use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/shops", get(list_shops).post(create_shop))
        .route("/api/v1/shops/mine", get(list_my_shops))
        .route("/api/v1/seller/analytics", get(seller_analytics))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopDto {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopRequest {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerAnalyticsDto {
    pub total_shops: i64,
    pub active_products: i64,
    pub total_orders: i64,
    pub gross_revenue_cents: i64,
    pub pending_fulfillment_orders: i64,
    pub open_return_requests: i64,
}

#[utoipa::path(
    get,
    path = "/api/v1/shops",
    tag = "Shops",
    responses((status = 200, description = "Active marketplace shops", body = [ShopDto]))
)]
pub async fn list_shops(State(state): State<AppState>) -> Result<Json<Vec<ShopDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shops = sqlx::query_as::<_, ShopDto>(
        r#"
        SELECT id, owner_id, name, slug, description, status, created_at
        FROM shops
        WHERE status = 'active'
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(shops))
}

#[utoipa::path(
    get,
    path = "/api/v1/shops/mine",
    tag = "Shops",
    responses((status = 200, description = "Shops owned by current seller", body = [ShopDto]))
)]
pub async fn list_my_shops(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shops = sqlx::query_as::<_, ShopDto>(
        r#"
        SELECT id, owner_id, name, slug, description, status, created_at
        FROM shops
        WHERE owner_id = $1 OR $2 = 'admin'
        ORDER BY created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(shops))
}

#[utoipa::path(
    post,
    path = "/api/v1/shops",
    tag = "Shops",
    request_body = CreateShopRequest,
    responses((status = 201, description = "Shop created", body = ShopDto))
)]
pub async fn create_shop(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShopRequest>,
) -> Result<(StatusCode, Json<ShopDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let name = payload.name.trim().to_string();
    let slug = payload.slug.trim().to_lowercase();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "shop name must be at least 2 characters".to_string(),
        ));
    }
    if slug.len() < 2 || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::BadRequest(
            "slug must contain only lowercase letters, numbers, and hyphens".to_string(),
        ));
    }

    let shop = sqlx::query_as::<_, ShopDto>(
        r#"
        INSERT INTO shops (id, owner_id, name, slug, description, status)
        VALUES ($1, $2, $3, $4, $5, 'active')
        RETURNING id, owner_id, name, slug, description, status, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&name)
    .bind(&slug)
    .bind(payload.description.trim())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(shop)))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/analytics",
    tag = "Shops",
    responses((status = 200, description = "Seller/Admin KPI summary", body = SellerAnalyticsDto))
)]
pub async fn seller_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SellerAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let total_shops: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM shops WHERE owner_id = $1 OR $2 = 'admin'")
            .bind(auth.user_id)
            .bind(&auth.role)
            .fetch_one(pool)
            .await?;

    let active_products: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(pool)
    .await?;

    let (total_orders, gross_revenue_cents, pending_fulfillment_orders): (i64, i64, i64) =
        sqlx::query_as(
            r#"
            SELECT
                COUNT(*),
                COALESCE(SUM(CASE WHEN o.status NOT IN ('cancelled', 'refunded') THEN o.subtotal_cents ELSE 0 END), 0)::BIGINT,
                COUNT(*) FILTER (WHERE o.status IN ('paid', 'processing'))
            FROM orders o
            JOIN shops s ON s.id = o.shop_id
            WHERE s.owner_id = $1 OR $2 = 'admin'
            "#,
        )
        .bind(auth.user_id)
        .bind(&auth.role)
        .fetch_one(pool)
        .await?;

    let open_return_requests: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*) FROM return_requests r
        JOIN orders o ON o.id = r.order_id
        JOIN shops s ON s.id = o.shop_id
        WHERE r.status = 'requested' AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(pool)
    .await?;

    Ok(Json(SellerAnalyticsDto {
        total_shops,
        active_products,
        total_orders,
        gross_revenue_cents,
        pending_fulfillment_orders,
        open_return_requests,
    }))
}
