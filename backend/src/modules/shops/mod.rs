use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, patch, post, put},
};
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
        .route("/api/v1/shops/{slug}", get(get_shop_storefront))
        .route(
            "/api/v1/shops/{id}/follow",
            post(follow_shop).delete(unfollow_shop),
        )
        .route("/api/v1/shops/{id}/shipping", put(update_shipping_profile))
        .route(
            "/api/v1/shops/{id}/shipping-zones",
            get(list_shipping_zones).post(upsert_shipping_zone),
        )
        .route(
            "/api/v1/shops/{id}/hours",
            get(list_shop_hours).put(upsert_shop_hours),
        )
        .route("/api/v1/shops/{id}/pickup-points", get(list_pickup_points).post(create_pickup_point))
        .route(
            "/api/v1/seller/shops/{id}/pickup-points",
            post(create_pickup_point),
        )
        .route(
            "/api/v1/seller/shops/{id}/pickup-points/{point_id}",
            axum::routing::delete(delete_pickup_point),
        )
        .route(
            "/api/v1/seller/analytics/cancellation-reasons",
            get(get_seller_cancellation_reasons),
        )
        .route("/api/v1/shops/{id}/open-status", get(get_shop_open_status))
        .route(
            "/api/v1/seller/analytics/reorder-plan",
            get(get_seller_reorder_plan),
        )
        .route("/api/v1/shops/{id}/trust-score", get(get_shop_trust_score))
        .route("/api/v1/shops/{id}/posts", get(list_shop_posts).post(create_shop_post))
        .route("/api/v1/shops/{id}/reviews", get(list_shop_reviews).post(upsert_shop_review))
        .route("/api/v1/shops/{id}/policies", get(get_shop_policies))
        .route("/api/v1/shops/{id}/holidays", get(list_shop_holidays))
        .route("/api/v1/seller/holidays", post(create_shop_holiday))
        .route(
            "/api/v1/seller/holidays/{id}",
            axum::routing::delete(delete_shop_holiday),
        )
        .route(
            "/api/v1/seller/analytics/conversion-funnel",
            get(get_seller_conversion_funnel),
        )
        .route(
            "/api/v1/seller/analytics/delivery-rating",
            get(get_seller_delivery_rating),
        )
        .route("/api/v1/shops/{id}/faqs", get(list_shop_faqs))
        .route("/api/v1/seller/faqs", post(create_shop_faq))
        .route(
            "/api/v1/seller/faqs/{id}",
            axum::routing::delete(delete_shop_faq),
        )
        .route("/api/v1/shops/{id}/announcements", get(list_shop_announcements))
        .route("/api/v1/seller/announcements", post(create_shop_announcement))
        .route(
            "/api/v1/seller/announcements/{id}",
            axum::routing::delete(delete_shop_announcement),
        )
        .route(
            "/api/v1/seller/analytics/wishlist-demand",
            get(get_seller_wishlist_demand),
        )
        .route("/api/v1/shops/{id}/brand-profile", get(get_shop_brand_profile))
        .route(
            "/api/v1/seller/shop/brand-profile",
            patch(upsert_shop_brand_profile),
        )
        .route(
            "/api/v1/seller/shop/shipping-sla",
            get(get_shop_shipping_sla).put(upsert_shop_shipping_sla),
        )
        .route(
            "/api/v1/seller/shop/return-address",
            get(get_shop_return_address).put(upsert_shop_return_address),
        )
        .route(
            "/api/v1/seller/analytics/day-of-week",
            get(get_seller_day_of_week_analytics),
        )
        .route("/api/v1/seller/shop/policies", patch(update_shop_policies))
        .route(
            "/api/v1/seller/analytics/conversion-opportunities",
            get(get_conversion_opportunities),
        )
        .route(
            "/api/v1/seller/analytics/dead-stock",
            get(get_seller_dead_stock),
        )
        .route(
            "/api/v1/seller/blocked-users",
            get(list_shop_blocked_users).post(block_shop_user),
        )
        .route(
            "/api/v1/seller/blocked-users/{shop_id}/{user_id}",
            axum::routing::delete(unblock_shop_user),
        )
        .route("/api/v1/feed", get(list_following_feed))
        .route("/api/v1/seller/todo-summary", get(get_seller_todo_summary))
        .route("/api/v1/seller/shop/auto-reply", patch(update_shop_auto_reply))
        .route(
            "/api/v1/seller/staff",
            get(list_shop_staff).post(add_shop_staff),
        )
        .route(
            "/api/v1/seller/staff/{id}",
            axum::routing::delete(remove_shop_staff),
        )
        .route(
            "/api/v1/seller/analytics/hourly-heatmap",
            get(get_seller_hourly_heatmap),
        )
        .route(
            "/api/v1/seller/analytics/rating-distribution",
            get(get_seller_rating_distribution),
        )
        .route("/api/v1/shipping/quote", get(quote_shipping_by_postal))
        .route("/api/v1/seller/shop/settings", patch(update_shop_settings))
        .route("/api/v1/seller/analytics", get(seller_analytics))
        .route(
            "/api/v1/seller/analytics/breakdown",
            get(seller_analytics_breakdown),
        )
        .route(
            "/api/v1/seller/analytics/top-buyers",
            get(list_seller_top_buyers),
        )
        .route(
            "/api/v1/seller/analytics/product-velocity",
            get(list_seller_product_velocity),
        )
        .route(
            "/api/v1/seller/analytics/fulfillment-sla",
            get(get_seller_fulfillment_sla),
        )
        .route(
            "/api/v1/seller/analytics/abandoned-carts",
            get(get_abandoned_cart_analytics),
        )
        .route(
            "/api/v1/seller/analytics/tax-summary",
            get(get_seller_tax_summary),
        )
        .route(
            "/api/v1/seller/warehouses",
            get(list_seller_warehouses).post(create_seller_warehouse),
        )
        .route(
            "/api/v1/seller/warehouses/{id}/stock",
            put(upsert_warehouse_stock),
        )
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ShopDto {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub banner_url: Option<String>,
    pub status: String,
    pub is_verified: bool,
    pub is_vacation_mode: bool,
    pub announcement_text: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ShippingProfileDto {
    pub shop_id: Uuid,
    pub standard_fee_cents: i64,
    pub express_fee_cents: i64,
    pub free_shipping_threshold_cents: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShippingProfileRequest {
    pub standard_fee_cents: i64,
    pub express_fee_cents: i64,
    pub free_shipping_threshold_cents: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ShopStorefrontDto {
    pub shop: ShopDto,
    pub follower_count: i64,
    pub product_count: i64,
    pub average_rating: f64,
    pub shipping_profile: ShippingProfileDto,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopRequest {
    pub name: String,
    pub slug: String,
    #[serde(default)]
    pub description: String,
    pub banner_url: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerAnalyticsDto {
    pub total_shops: i64,
    pub active_products: i64,
    pub low_stock_products: i64,
    pub total_orders: i64,
    pub gross_revenue_cents: i64,
    pub pending_fulfillment_orders: i64,
    pub open_return_requests: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DailyRevenuePoint {
    pub day: String,
    pub orders: i64,
    pub revenue_cents: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TopProductStat {
    pub product_id: Uuid,
    pub title: String,
    pub units_sold: i64,
    pub revenue_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerAnalyticsBreakdownDto {
    pub daily_revenue: Vec<DailyRevenuePoint>,
    pub top_products: Vec<TopProductStat>,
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
        SELECT id, owner_id, name, slug, description, banner_url, status, is_verified, is_vacation_mode, announcement_text, created_at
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
        SELECT id, owner_id, name, slug, description, banner_url, status, is_verified, is_vacation_mode, announcement_text, created_at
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
    get,
    path = "/api/v1/shops/{slug}",
    tag = "Shops",
    params(("slug" = String, Path, description = "Shop slug")),
    responses((status = 200, description = "Public shop storefront with followers, rating, and shipping profile", body = ShopStorefrontDto))
)]
pub async fn get_shop_storefront(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<ShopStorefrontDto>, AppError> {
    let clean_slug = slug.trim().to_lowercase();
    let cache_key = format!("shop:storefront:{clean_slug}");
    if let Some(redis) = &state.redis
        && let Some(cached) = redis.get_json::<ShopStorefrontDto>(&cache_key).await
    {
        state.metrics.inc_cache_hit();
        return Ok(Json(cached));
    }

    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop = sqlx::query_as::<_, ShopDto>(
        r#"
        SELECT id, owner_id, name, slug, description, banner_url, status, is_verified, is_vacation_mode, announcement_text, created_at
        FROM shops
        WHERE slug = $1 AND status = 'active'
        "#,
    )
    .bind(&clean_slug)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    let follower_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM shop_followers WHERE shop_id = $1")
            .bind(shop.id)
            .fetch_one(&pool)
            .await?;

    let product_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM products WHERE shop_id = $1 AND is_active = TRUE")
            .bind(shop.id)
            .fetch_one(&pool)
            .await?;

    let average_rating: f64 = sqlx::query_scalar(
        r#"
        SELECT COALESCE(AVG(r.rating)::FLOAT8, 0.0)
        FROM reviews r
        JOIN products p ON p.id = r.product_id
        WHERE p.shop_id = $1
        "#,
    )
    .bind(shop.id)
    .fetch_one(&pool)
    .await?;

    let shipping_profile = sqlx::query_as::<_, ShippingProfileDto>(
        "SELECT shop_id, standard_fee_cents, express_fee_cents, free_shipping_threshold_cents FROM shipping_profiles WHERE shop_id = $1",
    )
    .bind(shop.id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(ShippingProfileDto {
        shop_id: shop.id,
        standard_fee_cents: 5000,
        express_fee_cents: 12000,
        free_shipping_threshold_cents: 100_000,
    });

    let dto = ShopStorefrontDto {
        shop,
        follower_count,
        product_count,
        average_rating: (average_rating * 100.0).round() / 100.0,
        shipping_profile,
    };

    if let Some(redis) = &state.redis {
        redis.set_json_ex(&cache_key, &dto, 30).await;
    }

    Ok(Json(dto))
}

#[utoipa::path(
    post,
    path = "/api/v1/shops/{id}/follow",
    tag = "Shops",
    params(("id" = Uuid, Path, description = "Shop ID")),
    responses((status = 204, description = "Followed shop"))
)]
pub async fn follow_shop(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO shop_followers (user_id, shop_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(shop_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/api/v1/shops/{id}/follow",
    tag = "Shops",
    params(("id" = Uuid, Path, description = "Shop ID")),
    responses((status = 204, description = "Unfollowed shop"))
)]
pub async fn unfollow_shop(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM shop_followers WHERE user_id = $1 AND shop_id = $2")
        .bind(auth.user_id)
        .bind(shop_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/api/v1/shops/{id}/shipping",
    tag = "Shops",
    params(("id" = Uuid, Path, description = "Shop ID")),
    request_body = UpdateShippingProfileRequest,
    responses((status = 200, description = "Shop shipping rates updated", body = ShippingProfileDto))
)]
pub async fn update_shipping_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpdateShippingProfileRequest>,
) -> Result<Json<ShippingProfileDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.standard_fee_cents < 0
        || payload.express_fee_cents < 0
        || payload.free_shipping_threshold_cents < 0
    {
        return Err(AppError::BadRequest(
            "shipping fees and thresholds must be non-negative".to_string(),
        ));
    }

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShippingProfileDto>(
        r#"
        INSERT INTO shipping_profiles (shop_id, standard_fee_cents, express_fee_cents, free_shipping_threshold_cents, updated_at)
        VALUES ($1, $2, $3, $4, NOW())
        ON CONFLICT (shop_id)
        DO UPDATE SET
            standard_fee_cents = EXCLUDED.standard_fee_cents,
            express_fee_cents = EXCLUDED.express_fee_cents,
            free_shipping_threshold_cents = EXCLUDED.free_shipping_threshold_cents,
            updated_at = NOW()
        RETURNING shop_id, standard_fee_cents, express_fee_cents, free_shipping_threshold_cents
        "#,
    )
    .bind(shop_id)
    .bind(payload.standard_fee_cents)
    .bind(payload.express_fee_cents)
    .bind(payload.free_shipping_threshold_cents)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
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
        INSERT INTO shops (id, owner_id, name, slug, description, banner_url, status)
        VALUES ($1, $2, $3, $4, $5, $6, 'active')
        RETURNING id, owner_id, name, slug, description, banner_url, status, is_verified, is_vacation_mode, announcement_text, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&name)
    .bind(&slug)
    .bind(payload.description.trim())
    .bind(payload.banner_url.as_deref().map(str::trim))
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(shop)))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/analytics",
    tag = "Shops",
    responses((status = 200, description = "Seller/Admin KPI summary including low-stock count", body = SellerAnalyticsDto))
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

    let (active_products, low_stock_products): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*),
            COUNT(*) FILTER (WHERE p.stock <= p.low_stock_threshold)
        FROM products p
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
        low_stock_products,
        total_orders,
        gross_revenue_cents,
        pending_fulfillment_orders,
        open_return_requests,
    }))
}

#[derive(Debug, Deserialize)]
pub struct BreakdownQuery {
    pub days: Option<i64>,
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/analytics/breakdown",
    tag = "Shops",
    responses((status = 200, description = "Configurable N-day revenue trend (7/30/90) and top 5 selling products", body = SellerAnalyticsBreakdownDto))
)]
pub async fn seller_analytics_breakdown(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<BreakdownQuery>,
) -> Result<Json<SellerAnalyticsBreakdownDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let days = query.days.unwrap_or(7).clamp(1, 90);
    let lookback = days - 1;

    let daily_revenue = sqlx::query_as::<_, DailyRevenuePoint>(
        r#"
        SELECT
            TO_CHAR(d.day, 'MM-DD') AS day,
            COALESCE(COUNT(o.id), 0)::BIGINT AS orders,
            COALESCE(SUM(CASE WHEN o.status NOT IN ('cancelled', 'refunded') THEN o.subtotal_cents ELSE 0 END), 0)::BIGINT AS revenue_cents
        FROM generate_series(CURRENT_DATE - ($3 || ' days')::interval, CURRENT_DATE, INTERVAL '1 day') AS d(day)
        LEFT JOIN orders o ON DATE(o.created_at) = DATE(d.day)
            AND EXISTS (SELECT 1 FROM shops s WHERE s.id = o.shop_id AND (s.owner_id = $1 OR $2 = 'admin'))
        GROUP BY d.day
        ORDER BY d.day ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .bind(lookback)
    .fetch_all(&pool)
    .await?;

    let top_products = sqlx::query_as::<_, TopProductStat>(
        r#"
        SELECT
            oi.product_id,
            MAX(oi.product_title_snapshot) AS title,
            SUM(oi.quantity)::BIGINT AS units_sold,
            SUM(oi.unit_price_cents * oi.quantity)::BIGINT AS revenue_cents
        FROM order_items oi
        JOIN orders o ON o.id = oi.order_id
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status NOT IN ('cancelled', 'refunded')
          AND o.created_at >= NOW() - ($3 || ' days')::interval
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY oi.product_id
        ORDER BY revenue_cents DESC
        LIMIT 5
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .bind(days)
    .fetch_all(&pool)
    .await?;

    Ok(Json(SellerAnalyticsBreakdownDto {
        daily_revenue,
        top_products,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TopBuyerStat {
    pub buyer_id: Uuid,
    pub display_name: String,
    pub email: String,
    pub order_count: i64,
    pub total_spent_cents: i64,
    pub last_order_at: DateTime<Utc>,
}

/// Top VIP Buyers & Customer Lifetime Value (CLV) leaderboard for seller shops.
pub async fn list_seller_top_buyers(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TopBuyerStat>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TopBuyerStat>(
        r#"
        SELECT
            u.id AS buyer_id,
            u.display_name,
            u.email,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS total_spent_cents,
            MAX(o.created_at) AS last_order_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        JOIN users u ON u.id = o.buyer_id
        WHERE o.status NOT IN ('cancelled', 'refunded')
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY u.id, u.display_name, u.email
        ORDER BY total_spent_cents DESC
        LIMIT 10
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShopSettingsRequest {
    pub shop_id: Uuid,
    pub is_vacation_mode: bool,
    pub announcement_text: Option<String>,
}

/// Update shop vacation mode and storefront announcement banner.
pub async fn update_shop_settings(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateShopSettingsRequest>,
) -> Result<Json<ShopDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let clean_announcement = payload
        .announcement_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let shop = sqlx::query_as::<_, ShopDto>(
        r#"
        UPDATE shops
        SET is_vacation_mode = $1, announcement_text = $2
        WHERE id = $3
        RETURNING id, owner_id, name, slug, description, banner_url, status, is_verified, is_vacation_mode, announcement_text, created_at
        "#,
    )
    .bind(payload.is_vacation_mode)
    .bind(&clean_announcement)
    .bind(payload.shop_id)
    .fetch_one(pool)
    .await?;

    if let Some(redis) = &state.redis {
        redis
            .invalidate_prefix(&format!("shop:storefront:{}", shop.slug))
            .await;
    }

    Ok(Json(shop))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductVelocityStat {
    pub product_id: Uuid,
    pub title: String,
    pub stock: i32,
    pub units_sold_30d: i64,
    pub revenue_30d_cents: i64,
    pub daily_burn_rate: f64,
    pub days_until_stockout: Option<f64>,
}

/// Seller Product Velocity & Days-Until-Stockout forecast (30-day rolling window).
pub async fn list_seller_product_velocity(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductVelocityStat>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawVel {
        product_id: Uuid,
        title: String,
        stock: i32,
        units_sold_30d: i64,
        revenue_30d_cents: i64,
    }

    let raw_rows = sqlx::query_as::<_, RawVel>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            p.stock,
            COALESCE(SUM(CASE WHEN o.id IS NOT NULL THEN oi.quantity ELSE 0 END), 0)::BIGINT AS units_sold_30d,
            COALESCE(SUM(CASE WHEN o.id IS NOT NULL THEN oi.unit_price_cents * oi.quantity ELSE 0 END), 0)::BIGINT AS revenue_30d_cents
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN order_items oi ON oi.product_id = p.id
        LEFT JOIN orders o ON o.id = oi.order_id
            AND o.status NOT IN ('cancelled', 'refunded')
            AND o.created_at >= NOW() - INTERVAL '30 days'
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title, p.stock
        ORDER BY units_sold_30d DESC, p.stock ASC
        LIMIT 25
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    let stats = raw_rows
        .into_iter()
        .map(|r| {
            let burn = (r.units_sold_30d as f64) / 30.0;
            let daily_burn_rate = (burn * 100.0).round() / 100.0;
            let days_until_stockout = if burn > 0.0 {
                Some(((r.stock as f64 / burn) * 10.0).round() / 10.0)
            } else {
                None
            };
            ProductVelocityStat {
                product_id: r.product_id,
                title: r.title,
                stock: r.stock,
                units_sold_30d: r.units_sold_30d,
                revenue_30d_cents: r.revenue_30d_cents,
                daily_burn_rate,
                days_until_stockout,
            }
        })
        .collect();

    Ok(Json(stats))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShippingZoneDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub zone_name: String,
    pub postal_prefix: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShippingZoneRequest {
    pub zone_name: String,
    pub postal_prefix: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

pub async fn list_shipping_zones(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShippingZoneDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShippingZoneDto>(
        "SELECT id, shop_id, zone_name, postal_prefix, fee_cents, eta_days FROM shipping_zones WHERE shop_id = $1 ORDER BY LENGTH(postal_prefix) DESC, postal_prefix ASC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shipping_zone(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpsertShippingZoneRequest>,
) -> Result<(StatusCode, Json<ShippingZoneDto>), AppError> {
    auth.require_seller_or_admin()?;
    let prefix = payload.postal_prefix.trim().to_string();
    if prefix.is_empty() || prefix.len() > 10 || payload.fee_cents < 0 || !(1..=30).contains(&payload.eta_days) {
        return Err(AppError::BadRequest(
            "invalid shipping zone parameters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShippingZoneDto>(
        r#"
        INSERT INTO shipping_zones (id, shop_id, zone_name, postal_prefix, fee_cents, eta_days)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (shop_id, postal_prefix)
        DO UPDATE SET zone_name = EXCLUDED.zone_name, fee_cents = EXCLUDED.fee_cents, eta_days = EXCLUDED.eta_days
        RETURNING id, shop_id, zone_name, postal_prefix, fee_cents, eta_days
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(payload.zone_name.trim())
    .bind(&prefix)
    .bind(payload.fee_cents)
    .bind(payload.eta_days)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Deserialize)]
pub struct ShippingQuoteQuery {
    pub shop_id: Uuid,
    pub postal_code: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShippingQuoteDto {
    pub shop_id: Uuid,
    pub postal_code: String,
    pub matched_zone: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

pub async fn quote_shipping_by_postal(
    State(state): State<AppState>,
    Query(query): Query<ShippingQuoteQuery>,
) -> Result<Json<ShippingQuoteDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;
    let postal = query.postal_code.trim().to_string();

    let matched = sqlx::query_as::<_, ShippingZoneDto>(
        r#"
        SELECT id, shop_id, zone_name, postal_prefix, fee_cents, eta_days
        FROM shipping_zones
        WHERE shop_id = $1 AND $2 LIKE (postal_prefix || '%')
        ORDER BY LENGTH(postal_prefix) DESC
        LIMIT 1
        "#,
    )
    .bind(query.shop_id)
    .bind(&postal)
    .fetch_optional(&pool)
    .await?;

    if let Some(z) = matched {
        return Ok(Json(ShippingQuoteDto {
            shop_id: query.shop_id,
            postal_code: postal,
            matched_zone: z.zone_name,
            fee_cents: z.fee_cents,
            eta_days: z.eta_days,
        }));
    }

    Ok(Json(ShippingQuoteDto {
        shop_id: query.shop_id,
        postal_code: postal,
        matched_zone: "Standard National".to_string(),
        fee_cents: 5000,
        eta_days: 3,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FulfillmentSlaDto {
    pub shipped_orders: i64,
    pub pending_shipment_orders: i64,
    pub avg_hours_to_ship: f64,
    pub on_time_24h_pct: f64,
}

pub async fn get_seller_fulfillment_sla(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<FulfillmentSlaDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (shipped_orders, on_time_orders, avg_hours): (i64, i64, f64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE EXTRACT(EPOCH FROM (o.updated_at - o.created_at)) <= 86400)::BIGINT,
            COALESCE(AVG(EXTRACT(EPOCH FROM (o.updated_at - o.created_at)) / 3600.0)::FLOAT8, 0.0)
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('shipped', 'delivered')
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let pending_shipment_orders: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing')
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let on_time_24h_pct = if shipped_orders > 0 {
        ((on_time_orders as f64 / shipped_orders as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(FulfillmentSlaDto {
        shipped_orders,
        pending_shipment_orders,
        avg_hours_to_ship: (avg_hours * 100.0).round() / 100.0,
        on_time_24h_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WarehouseDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub name: String,
    pub region: String,
    pub total_units: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWarehouseRequest {
    pub shop_id: Uuid,
    pub name: String,
    #[serde(default = "default_wh_region")]
    pub region: String,
}

fn default_wh_region() -> String {
    "Bangkok".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertWarehouseStockRequest {
    pub product_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WarehouseStockDto {
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i32,
}

pub async fn list_seller_warehouses(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WarehouseDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WarehouseDto>(
        r#"
        SELECT
            w.id,
            w.shop_id,
            w.name,
            w.region,
            COALESCE(SUM(ws.quantity), 0)::BIGINT AS total_units
        FROM shop_warehouses w
        JOIN shops s ON s.id = w.shop_id
        LEFT JOIN warehouse_stock ws ON ws.warehouse_id = w.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY w.id, w.shop_id, w.name, w.region
        ORDER BY w.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_seller_warehouse(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateWarehouseRequest>,
) -> Result<(StatusCode, Json<WarehouseDto>), AppError> {
    auth.require_seller_or_admin()?;
    let name = payload.name.trim().to_string();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "warehouse name must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let id = Uuid::now_v7();
    let region = payload.region.trim().to_string();
    sqlx::query("INSERT INTO shop_warehouses (id, shop_id, name, region) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(payload.shop_id)
        .bind(&name)
        .bind(&region)
        .execute(pool)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(WarehouseDto {
            id,
            shop_id: payload.shop_id,
            name,
            region,
            total_units: 0,
        }),
    ))
}

pub async fn upsert_warehouse_stock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(warehouse_id): Path<Uuid>,
    Json(payload): Json<UpsertWarehouseStockRequest>,
) -> Result<Json<WarehouseStockDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.quantity < 0 {
        return Err(AppError::BadRequest("quantity cannot be negative".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM shop_warehouses w JOIN shops s ON s.id = w.shop_id WHERE w.id = $1",
    )
    .bind(warehouse_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("warehouse not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this warehouse".to_string(),
        ));
    }

    sqlx::query(
        r#"
        INSERT INTO warehouse_stock (warehouse_id, product_id, quantity, updated_at)
        VALUES ($1, $2, $3, NOW())
        ON CONFLICT (warehouse_id, product_id)
        DO UPDATE SET quantity = EXCLUDED.quantity, updated_at = NOW()
        "#,
    )
    .bind(warehouse_id)
    .bind(payload.product_id)
    .bind(payload.quantity)
    .execute(pool)
    .await?;

    Ok(Json(WarehouseStockDto {
        warehouse_id,
        product_id: payload.product_id,
        quantity: payload.quantity,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AbandonedProductStat {
    pub product_id: Uuid,
    pub title: String,
    pub carts_count: i64,
    pub potential_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AbandonedCartAnalyticsDto {
    pub abandoned_carts_count: i64,
    pub potential_revenue_cents: i64,
    pub top_abandoned_products: Vec<AbandonedProductStat>,
}

pub async fn get_abandoned_cart_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AbandonedCartAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (abandoned_carts_count, potential_revenue_cents): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(DISTINCT c.user_id)::BIGINT,
            COALESCE(SUM(p.price_cents * c.quantity), 0)::BIGINT
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let top_abandoned_products = sqlx::query_as::<_, AbandonedProductStat>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            COUNT(DISTINCT c.user_id)::BIGINT AS carts_count,
            COALESCE(SUM(p.price_cents * c.quantity), 0)::BIGINT AS potential_cents
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title
        ORDER BY potential_cents DESC
        LIMIT 8
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(AbandonedCartAnalyticsDto {
        abandoned_carts_count,
        potential_revenue_cents,
        top_abandoned_products,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyTaxSummaryDto {
    pub month: String,
    pub order_count: i64,
    pub gross_cents: i64,
    pub vat_7pct_cents: i64,
    pub platform_fee_5pct_cents: i64,
    pub net_payout_cents: i64,
}

/// Monthly Gross Sales, 7% VAT, 5% Platform Fee, and Net Payout summary (last 6 months).
pub async fn get_seller_tax_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyTaxSummaryDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MonthlyTaxSummaryDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', o.created_at), 'YYYY-MM') AS month,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gross_cents,
            COALESCE(SUM(o.subtotal_cents * 7 / 107), 0)::BIGINT AS vat_7pct_cents,
            COALESCE(SUM(o.subtotal_cents * 5 / 100), 0)::BIGINT AS platform_fee_5pct_cents,
            COALESCE(SUM(o.subtotal_cents - (o.subtotal_cents * 5 / 100)), 0)::BIGINT AS net_payout_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND o.created_at >= NOW() - INTERVAL '6 months'
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY DATE_TRUNC('month', o.created_at)
        ORDER BY DATE_TRUNC('month', o.created_at) DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ShopOperatingHourDto {
    pub day_of_week: i16,
    pub open_time: String,
    pub close_time: String,
    pub is_closed: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopHoursRequest {
    pub hours: Vec<ShopOperatingHourDto>,
}

pub async fn list_shop_hours(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopOperatingHourDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopOperatingHourDto>(
        "SELECT day_of_week, open_time, close_time, is_closed FROM shop_operating_hours WHERE shop_id = $1 ORDER BY day_of_week ASC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shop_hours(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpsertShopHoursRequest>,
) -> Result<Json<Vec<ShopOperatingHourDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let mut tx = pool.begin().await?;
    for h in &payload.hours {
        if !(0..=6).contains(&h.day_of_week) {
            return Err(AppError::BadRequest("day_of_week must be 0..=6".to_string()));
        }
        sqlx::query(
            r#"
            INSERT INTO shop_operating_hours (shop_id, day_of_week, open_time, close_time, is_closed)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (shop_id, day_of_week)
            DO UPDATE SET open_time = EXCLUDED.open_time, close_time = EXCLUDED.close_time, is_closed = EXCLUDED.is_closed
            "#,
        )
        .bind(shop_id)
        .bind(h.day_of_week)
        .bind(h.open_time.trim())
        .bind(h.close_time.trim())
        .bind(h.is_closed)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_shop_hours(State(state), Path(shop_id)).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopStaffDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub staff_role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddShopStaffRequest {
    pub shop_id: Uuid,
    pub email: String,
    #[serde(default = "default_staff_role")]
    pub staff_role: String,
}

fn default_staff_role() -> String {
    "support".to_string()
}

pub async fn list_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopStaffDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopStaffDto>(
        r#"
        SELECT sm.id, sm.shop_id, sm.user_id, u.email, u.display_name, sm.staff_role, sm.created_at
        FROM shop_staff_members sm
        JOIN shops s ON s.id = sm.shop_id
        JOIN users u ON u.id = sm.user_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY sm.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<AddShopStaffRequest>,
) -> Result<(StatusCode, Json<ShopStaffDto>), AppError> {
    auth.require_seller_or_admin()?;
    let role = payload.staff_role.trim().to_lowercase();
    if !matches!(role.as_str(), "manager" | "fulfillment" | "support") {
        return Err(AppError::BadRequest(
            "staff_role must be manager, fulfillment, or support".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let target: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, email, display_name FROM users WHERE LOWER(email) = LOWER($1)",
    )
    .bind(payload.email.trim())
    .fetch_optional(pool)
    .await?;
    let (target_uid, email, display_name) =
        target.ok_or_else(|| AppError::NotFound("staff user email not found".to_string()))?;

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        r#"
        INSERT INTO shop_staff_members (id, shop_id, user_id, staff_role)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (shop_id, user_id)
        DO UPDATE SET staff_role = EXCLUDED.staff_role
        RETURNING created_at
        "#,
    )
    .bind(id)
    .bind(payload.shop_id)
    .bind(target_uid)
    .bind(&role)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ShopStaffDto {
            id,
            shop_id: payload.shop_id,
            user_id: target_uid,
            email,
            display_name,
            staff_role: role,
            created_at,
        }),
    ))
}

pub async fn remove_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(staff_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        DELETE FROM shop_staff_members sm
        USING shops s
        WHERE sm.shop_id = s.id AND sm.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')
        "#,
    )
    .bind(staff_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PickupPointDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub branch_name: String,
    pub address: String,
    pub opening_hours: String,
    pub contact_phone: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreatePickupPointRequest {
    pub branch_name: String,
    pub address: String,
    #[serde(default = "default_pickup_hours")]
    pub opening_hours: String,
    #[serde(default)]
    pub contact_phone: String,
}

fn default_pickup_hours() -> String {
    "10:00 - 20:00".to_string()
}

pub async fn list_pickup_points(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<PickupPointDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, PickupPointDto>(
        "SELECT id, shop_id, branch_name, address, opening_hours, contact_phone FROM shop_pickup_points WHERE shop_id = $1 ORDER BY created_at DESC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_pickup_point(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<CreatePickupPointRequest>,
) -> Result<(StatusCode, Json<PickupPointDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, PickupPointDto>(
        "INSERT INTO shop_pickup_points (id, shop_id, branch_name, address, opening_hours, contact_phone) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, shop_id, branch_name, address, opening_hours, contact_phone",
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(payload.branch_name.trim())
    .bind(payload.address.trim())
    .bind(payload.opening_hours.trim())
    .bind(payload.contact_phone.trim().chars().take(40).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_pickup_point(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((shop_id, point_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    sqlx::query("DELETE FROM shop_pickup_points WHERE id = $1 AND shop_id = $2")
        .bind(point_id)
        .bind(shop_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CancellationReasonStatDto {
    pub reason_code: String,
    pub order_count: i64,
    pub cancelled_gmv_cents: i64,
}

pub async fn get_seller_cancellation_reasons(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CancellationReasonStatDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CancellationReasonStatDto>(
        r#"
        SELECT
            CASE WHEN COALESCE(TRIM(o.cancel_reason_code), '') = '' THEN 'unspecified' ELSE o.cancel_reason_code END AS reason_code,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS cancelled_gmv_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status = 'cancelled'
          AND o.created_at >= NOW() - INTERVAL '30 days'
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY 1
        ORDER BY order_count DESC, cancelled_gmv_cents DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShopOpenStatusDto {
    pub shop_id: Uuid,
    pub is_open_now: bool,
    pub status_reason: String,
    pub today_holiday_label: Option<String>,
    pub is_vacation_mode: bool,
}

pub async fn get_shop_open_status(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<ShopOpenStatusDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop_row: Option<(bool, String)> =
        sqlx::query_as("SELECT is_vacation_mode, status FROM shops WHERE id = $1")
            .bind(shop_id)
            .fetch_optional(&pool)
            .await?;
    let (is_vacation_mode, shop_status) =
        shop_row.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    let holiday: Option<String> = sqlx::query_scalar(
        "SELECT label FROM shop_holidays WHERE shop_id = $1 AND holiday_date = CURRENT_DATE LIMIT 1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?;

    let today_closed: Option<bool> = sqlx::query_scalar(
        "SELECT is_closed FROM shop_operating_hours WHERE shop_id = $1 AND day_of_week = EXTRACT(DOW FROM NOW())::INT LIMIT 1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?;

    let (is_open_now, status_reason) = if shop_status != "active" {
        (false, format!("shop_status_{shop_status}"))
    } else if is_vacation_mode {
        (false, "vacation_mode".to_string())
    } else if holiday.is_some() {
        (false, "shop_holiday".to_string())
    } else if today_closed == Some(true) {
        (false, "closed_today".to_string())
    } else {
        (true, "open".to_string())
    };

    Ok(Json(ShopOpenStatusDto {
        shop_id,
        is_open_now,
        status_reason,
        today_holiday_label: holiday,
        is_vacation_mode,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReorderPlanItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub current_stock: i32,
    pub low_stock_threshold: i32,
    pub units_sold_30d: i64,
    pub daily_velocity: f64,
    pub suggested_reorder_qty: i64,
    pub urgency: String,
}

pub async fn get_seller_reorder_plan(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ReorderPlanItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ReorderPlanItemDto>(
        r#"
        WITH sales AS (
            SELECT oi.product_id, COALESCE(SUM(oi.quantity), 0)::BIGINT AS units_30d
            FROM order_items oi
            JOIN orders o ON o.id = oi.order_id
            WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
              AND o.created_at >= NOW() - INTERVAL '30 days'
            GROUP BY oi.product_id
        )
        SELECT
            p.id AS product_id,
            p.title,
            p.stock AS current_stock,
            p.low_stock_threshold,
            COALESCE(sa.units_30d, 0)::BIGINT AS units_sold_30d,
            ROUND((COALESCE(sa.units_30d, 0)::NUMERIC / 30.0), 2)::FLOAT8 AS daily_velocity,
            GREATEST(0, GREATEST(COALESCE(sa.units_30d, 0), p.low_stock_threshold * 2) - p.stock)::BIGINT AS suggested_reorder_qty,
            CASE
                WHEN p.stock <= 0 THEN 'critical'
                WHEN p.stock <= p.low_stock_threshold THEN 'soon'
                ELSE 'healthy'
            END AS urgency
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN sales sa ON sa.product_id = p.id
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY
            CASE WHEN p.stock <= 0 THEN 0 WHEN p.stock <= p.low_stock_threshold THEN 1 ELSE 2 END ASC,
            suggested_reorder_qty DESC
        LIMIT 30
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct HourlyHeatmapPointDto {
    pub hour_of_day: i32,
    pub order_count: i64,
    pub gmv_cents: i64,
}

pub async fn get_seller_hourly_heatmap(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<HourlyHeatmapPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, HourlyHeatmapPointDto>(
        r#"
        SELECT
            EXTRACT(HOUR FROM o.created_at)::INT AS hour_of_day,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status NOT IN ('cancelled', 'refunded')
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY EXTRACT(HOUR FROM o.created_at)::INT
        ORDER BY hour_of_day ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAutoReplyRequest {
    pub shop_id: Uuid,
    pub auto_reply_message: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AutoReplyResponse {
    pub shop_id: Uuid,
    pub auto_reply_message: Option<String>,
}

pub async fn update_shop_auto_reply(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateAutoReplyRequest>,
) -> Result<Json<AutoReplyResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let clean = payload
        .auto_reply_message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    sqlx::query("UPDATE shops SET auto_reply_message = $1 WHERE id = $2")
        .bind(&clean)
        .bind(payload.shop_id)
        .execute(pool)
        .await?;

    Ok(Json(AutoReplyResponse {
        shop_id: payload.shop_id,
        auto_reply_message: clean,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShopTrustScoreDto {
    pub shop_id: Uuid,
    pub is_verified: bool,
    pub avg_rating: f64,
    pub total_orders: i64,
    pub refund_rate_pct: f64,
    pub trust_score: i32,
    pub grade: &'static str,
}

/// Real-time Shop Trust Score (0..=100) based on rating, verification, and low refund/cancel rate.
pub async fn get_shop_trust_score(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<ShopTrustScoreDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let is_verified: bool = sqlx::query_scalar("SELECT is_verified FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(&pool)
        .await?
        .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    let avg_rating: f64 = sqlx::query_scalar(
        "SELECT COALESCE(AVG(r.rating)::FLOAT8, 4.5) FROM reviews r JOIN products p ON p.id = r.product_id WHERE p.shop_id = $1",
    )
    .bind(shop_id)
    .fetch_one(&pool)
    .await?;

    let (total_orders, bad_orders): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COUNT(*) FILTER (WHERE status IN ('cancelled', 'refunded'))::BIGINT FROM orders WHERE shop_id = $1",
    )
    .bind(shop_id)
    .fetch_one(&pool)
    .await?;

    let refund_rate_pct = if total_orders > 0 {
        ((bad_orders as f64 / total_orders as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    let mut score = (avg_rating * 14.0).round() as i32; // up to 70 pts
    if is_verified {
        score += 15;
    }
    score += ((100.0 - refund_rate_pct.min(100.0)) * 0.15).round() as i32; // up to 15 pts
    let trust_score = score.clamp(0, 100);
    let grade = if trust_score >= 90 {
        "A+"
    } else if trust_score >= 80 {
        "A"
    } else if trust_score >= 65 {
        "B"
    } else {
        "C"
    };

    Ok(Json(ShopTrustScoreDto {
        shop_id,
        is_verified,
        avg_rating: (avg_rating * 100.0).round() / 100.0,
        total_orders,
        refund_rate_pct,
        trust_score,
        grade,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RatingBucketDto {
    pub stars: i16,
    pub count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RatingDistributionResponse {
    pub total_reviews: i64,
    pub average_rating: f64,
    pub buckets: Vec<RatingBucketDto>,
}

pub async fn get_seller_rating_distribution(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RatingDistributionResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let buckets = sqlx::query_as::<_, RatingBucketDto>(
        r#"
        SELECT r.rating AS stars, COUNT(*)::BIGINT AS count
        FROM reviews r
        JOIN products p ON p.id = r.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY r.rating
        ORDER BY r.rating DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    let total_reviews: i64 = buckets.iter().map(|b| b.count).sum();
    let weighted: i64 = buckets.iter().map(|b| i64::from(b.stars) * b.count).sum();
    let average_rating = if total_reviews > 0 {
        ((weighted as f64 / total_reviews as f64) * 100.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(RatingDistributionResponse {
        total_reviews,
        average_rating,
        buckets,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopFeedPostDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub title: String,
    pub body: String,
    pub image_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopPostRequest {
    pub title: String,
    pub body: String,
    pub image_url: Option<String>,
}

pub async fn list_shop_posts(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopFeedPostDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopFeedPostDto>(
        "SELECT p.id, p.shop_id, s.name AS shop_name, p.title, p.body, p.image_url, p.created_at FROM shop_feed_posts p JOIN shops s ON s.id = p.shop_id WHERE p.shop_id = $1 ORDER BY p.created_at DESC LIMIT 20",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shop_post(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<CreateShopPostRequest>,
) -> Result<(StatusCode, Json<ShopFeedPostDto>), AppError> {
    auth.require_seller_or_admin()?;
    let title = payload.title.trim().to_string();
    let body = payload.body.trim().to_string();
    if title.len() < 2 || body.len() < 2 {
        return Err(AppError::BadRequest(
            "title and body are required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop_row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT owner_id, name FROM shops WHERE id = $1")
            .bind(shop_id)
            .fetch_optional(pool)
            .await?;
    let (owner_id, shop_name) =
        shop_row.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO shop_feed_posts (id, shop_id, title, body, image_url) VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
    )
    .bind(id)
    .bind(shop_id)
    .bind(&title)
    .bind(&body)
    .bind(payload.image_url.as_deref().map(str::trim))
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ShopFeedPostDto {
            id,
            shop_id,
            shop_name,
            title,
            body,
            image_url: payload.image_url,
            created_at,
        }),
    ))
}

pub async fn list_following_feed(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopFeedPostDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopFeedPostDto>(
        r#"
        SELECT p.id, p.shop_id, s.name AS shop_name, p.title, p.body, p.image_url, p.created_at
        FROM shop_feed_posts p
        JOIN shops s ON s.id = p.shop_id
        JOIN shop_followers f ON f.shop_id = p.shop_id
        WHERE f.user_id = $1
        ORDER BY p.created_at DESC
        LIMIT 25
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopReviewDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub shipping_rating: i16,
    pub service_rating: i16,
    pub accuracy_rating: i16,
    pub comment: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopReviewRequest {
    pub shipping_rating: i16,
    pub service_rating: i16,
    pub accuracy_rating: i16,
    #[serde(default)]
    pub comment: String,
}

pub async fn list_shop_reviews(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopReviewDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopReviewDto>(
        r#"
        SELECT r.id, r.shop_id, r.buyer_id, u.display_name AS buyer_name,
               r.shipping_rating, r.service_rating, r.accuracy_rating, r.comment, r.created_at
        FROM shop_reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.shop_id = $1
        ORDER BY r.created_at DESC
        LIMIT 30
        "#,
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shop_review(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpsertShopReviewRequest>,
) -> Result<(StatusCode, Json<ShopReviewDto>), AppError> {
    if !(1..=5).contains(&payload.shipping_rating)
        || !(1..=5).contains(&payload.service_rating)
        || !(1..=5).contains(&payload.accuracy_rating)
    {
        return Err(AppError::BadRequest(
            "shipping, service, and accuracy ratings must be 1..=5".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let bought: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM orders WHERE shop_id = $1 AND buyer_id = $2 AND status IN ('paid', 'processing', 'shipped', 'delivered'))",
    )
    .bind(shop_id)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;
    if !bought {
        return Err(AppError::Forbidden(
            "only verified buyers of this shop can submit a shop review".to_string(),
        ));
    }

    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO shop_reviews (id, shop_id, buyer_id, shipping_rating, service_rating, accuracy_rating, comment)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (shop_id, buyer_id)
        DO UPDATE SET
            shipping_rating = EXCLUDED.shipping_rating,
            service_rating = EXCLUDED.service_rating,
            accuracy_rating = EXCLUDED.accuracy_rating,
            comment = EXCLUDED.comment
        RETURNING id
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(auth.user_id)
    .bind(payload.shipping_rating)
    .bind(payload.service_rating)
    .bind(payload.accuracy_rating)
    .bind(payload.comment.trim())
    .fetch_one(pool)
    .await?;

    let dto = sqlx::query_as::<_, ShopReviewDto>(
        r#"
        SELECT r.id, r.shop_id, r.buyer_id, u.display_name AS buyer_name,
               r.shipping_rating, r.service_rating, r.accuracy_rating, r.comment, r.created_at
        FROM shop_reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.id = $1
        "#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerTodoSummaryDto {
    pub to_ship_orders: i64,
    pub open_returns: i64,
    pub unanswered_questions: i64,
    pub low_stock_products: i64,
    pub pending_rfq_quotes: i64,
}

pub async fn get_seller_todo_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SellerTodoSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let to_ship_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.status IN ('paid', 'processing') AND (s.owner_id = $1 OR $2 = 'admin')",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let open_returns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM return_requests r JOIN orders o ON o.id = r.order_id JOIN shops s ON s.id = o.shop_id WHERE r.status = 'requested' AND (s.owner_id = $1 OR $2 = 'admin')",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let unanswered_questions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM product_questions q JOIN products p ON p.id = q.product_id JOIN shops s ON s.id = p.shop_id WHERE q.answer IS NULL AND (s.owner_id = $1 OR $2 = 'admin')",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let low_stock_products: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.is_active = TRUE AND p.stock <= p.low_stock_threshold AND (s.owner_id = $1 OR $2 = 'admin')",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let pending_rfq_quotes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM rfq_quotes r JOIN shops s ON s.id = r.shop_id WHERE r.status = 'pending' AND (s.owner_id = $1 OR $2 = 'admin')",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    Ok(Json(SellerTodoSummaryDto {
        to_ship_orders,
        open_returns,
        unanswered_questions,
        low_stock_products,
        pending_rfq_quotes,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopPoliciesDto {
    pub shop_id: Uuid,
    pub return_policy_text: Option<String>,
    pub warranty_policy_text: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShopPoliciesRequest {
    pub shop_id: Uuid,
    pub return_policy_text: Option<String>,
    pub warranty_policy_text: Option<String>,
}

pub async fn get_shop_policies(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<ShopPoliciesDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ShopPoliciesDto>(
        "SELECT id AS shop_id, return_policy_text, warranty_policy_text FROM shops WHERE id = $1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    Ok(Json(dto))
}

pub async fn update_shop_policies(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateShopPoliciesRequest>,
) -> Result<Json<ShopPoliciesDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopPoliciesDto>(
        "UPDATE shops SET return_policy_text = $1, warranty_policy_text = $2 WHERE id = $3 RETURNING id AS shop_id, return_policy_text, warranty_policy_text",
    )
    .bind(payload.return_policy_text.as_deref().map(str::trim))
    .bind(payload.warranty_policy_text.as_deref().map(str::trim))
    .bind(payload.shop_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ConversionOpportunityDto {
    pub product_id: Uuid,
    pub title: String,
    pub unique_views: i64,
    pub units_sold: i64,
}

pub async fn get_conversion_opportunities(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ConversionOpportunityDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ConversionOpportunityDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            COUNT(DISTINCT v.user_id)::BIGINT AS unique_views,
            COALESCE(SUM(CASE WHEN o.status IN ('paid', 'processing', 'shipped', 'delivered') THEN oi.quantity ELSE 0 END), 0)::BIGINT AS units_sold
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN user_recent_views v ON v.product_id = p.id
        LEFT JOIN order_items oi ON oi.product_id = p.id
        LEFT JOIN orders o ON o.id = oi.order_id
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title
        HAVING COUNT(DISTINCT v.user_id) > 0
        ORDER BY unique_views DESC, units_sold ASC
        LIMIT 10
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DeadStockItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub stock: i32,
    pub price_cents: i64,
    pub tied_up_value_cents: i64,
}

/// Active SKUs with stock > 0 and zero completed sales over the past 30 days.
pub async fn get_seller_dead_stock(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DeadStockItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DeadStockItemDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            p.stock,
            p.price_cents,
            (p.price_cents * p.stock)::BIGINT AS tied_up_value_cents
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
          AND p.stock > 0
          AND (s.owner_id = $1 OR $2 = 'admin')
          AND NOT EXISTS (
              SELECT 1
              FROM order_items oi
              JOIN orders o ON o.id = oi.order_id
              WHERE oi.product_id = p.id
                AND o.status IN ('paid', 'processing', 'shipped', 'delivered')
                AND o.created_at >= NOW() - INTERVAL '30 days'
          )
        ORDER BY (p.price_cents * p.stock) DESC
        LIMIT 20
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopBlockedUserDto {
    pub shop_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BlockShopUserRequest {
    pub shop_id: Uuid,
    pub user_id: Uuid,
    #[serde(default)]
    pub reason: String,
}

pub async fn list_shop_blocked_users(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopBlockedUserDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopBlockedUserDto>(
        r#"
        SELECT b.shop_id, b.user_id, u.email, b.reason, b.created_at
        FROM shop_blocked_users b
        JOIN shops s ON s.id = b.shop_id
        JOIN users u ON u.id = b.user_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY b.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn block_shop_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BlockShopUserRequest>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    sqlx::query(
        "INSERT INTO shop_blocked_users (shop_id, user_id, reason) VALUES ($1, $2, $3) ON CONFLICT (shop_id, user_id) DO UPDATE SET reason = EXCLUDED.reason",
    )
    .bind(payload.shop_id)
    .bind(payload.user_id)
    .bind(payload.reason.trim())
    .execute(pool)
    .await?;

    Ok(StatusCode::CREATED)
}

pub async fn unblock_shop_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((shop_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "DELETE FROM shop_blocked_users b USING shops s WHERE b.shop_id = s.id AND b.shop_id = $1 AND b.user_id = $2 AND (s.owner_id = $3 OR $4 = 'admin')",
    )
    .bind(shop_id)
    .bind(user_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopHolidayDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub holiday_date: String,
    pub label: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopHolidayRequest {
    pub shop_id: Uuid,
    pub holiday_date: String,
    pub label: String,
}

pub async fn list_shop_holidays(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopHolidayDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopHolidayDto>(
        "SELECT id, shop_id, TO_CHAR(holiday_date, 'YYYY-MM-DD') AS holiday_date, label, created_at FROM shop_holidays WHERE shop_id = $1 ORDER BY holiday_date ASC LIMIT 60",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shop_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShopHolidayRequest>,
) -> Result<(StatusCode, Json<ShopHolidayDto>), AppError> {
    auth.require_seller_or_admin()?;
    let label = payload.label.trim().to_string();
    if label.len() < 2 || label.len() > 100 {
        return Err(AppError::BadRequest(
            "label must be 2..100 characters".to_string(),
        ));
    }
    let parsed_date = chrono::NaiveDate::parse_from_str(payload.holiday_date.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest("holiday_date must be YYYY-MM-DD".to_string()))?;

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopHolidayDto>(
        r#"
        INSERT INTO shop_holidays (id, shop_id, holiday_date, label)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (shop_id, holiday_date)
        DO UPDATE SET label = EXCLUDED.label
        RETURNING id, shop_id, TO_CHAR(holiday_date, 'YYYY-MM-DD') AS holiday_date, label, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(parsed_date)
    .bind(&label)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_shop_holiday(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "DELETE FROM shop_holidays h USING shops s WHERE h.shop_id = s.id AND h.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerConversionFunnelDto {
    pub product_views_30d: i64,
    pub active_cart_adds: i64,
    pub paid_orders_30d: i64,
    pub view_to_cart_pct: f64,
    pub view_to_order_pct: f64,
}

pub async fn get_seller_conversion_funnel(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SellerConversionFunnelDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let product_views_30d: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM user_recent_views rv
        JOIN products p ON p.id = rv.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE rv.viewed_at >= NOW() - INTERVAL '30 days'
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let active_cart_adds: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let paid_orders_30d: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND o.created_at >= NOW() - INTERVAL '30 days'
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let view_to_cart_pct = if product_views_30d > 0 {
        ((active_cart_adds as f64 / product_views_30d as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };
    let view_to_order_pct = if product_views_30d > 0 {
        ((paid_orders_30d as f64 / product_views_30d as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(SellerConversionFunnelDto {
        product_views_30d,
        active_cart_adds,
        paid_orders_30d,
        view_to_cart_pct,
        view_to_order_pct,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerDeliveryRatingDto {
    pub total_feedback: i64,
    pub average_rating: f64,
    pub five_star_pct: f64,
}

pub async fn get_seller_delivery_rating(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SellerDeliveryRatingDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_feedback, average_rating, five_star_pct): (i64, f64, f64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(df.order_id)::BIGINT,
            COALESCE(ROUND(AVG(df.rating)::NUMERIC, 2)::FLOAT8, 0.0),
            COALESCE(
                ROUND(100.0 * COUNT(df.order_id) FILTER (WHERE df.rating = 5) / NULLIF(COUNT(df.order_id), 0), 2)::FLOAT8,
                0.0
            )
        FROM delivery_feedback df
        JOIN shops s ON s.id = df.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    Ok(Json(SellerDeliveryRatingDto {
        total_feedback,
        average_rating,
        five_star_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopFaqDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub question: String,
    pub answer: String,
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopFaqRequest {
    pub shop_id: Uuid,
    pub question: String,
    pub answer: String,
    #[serde(default)]
    pub position: i32,
}

pub async fn list_shop_faqs(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopFaqDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopFaqDto>(
        "SELECT id, shop_id, question, answer, position FROM shop_faqs WHERE shop_id = $1 ORDER BY position ASC, created_at ASC LIMIT 40",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shop_faq(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShopFaqRequest>,
) -> Result<(StatusCode, Json<ShopFaqDto>), AppError> {
    auth.require_seller_or_admin()?;
    let q = payload.question.trim().to_string();
    let a = payload.answer.trim().to_string();
    if q.len() < 4 || a.len() < 2 {
        return Err(AppError::BadRequest(
            "question and answer are required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopFaqDto>(
        r#"
        INSERT INTO shop_faqs (id, shop_id, question, answer, position)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, shop_id, question, answer, position
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&q)
    .bind(&a)
    .bind(payload.position)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_shop_faq(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "DELETE FROM shop_faqs f USING shops s WHERE f.shop_id = s.id AND f.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopAnnouncementDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub title: String,
    pub body: String,
    pub is_pinned: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopAnnouncementRequest {
    pub shop_id: Uuid,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub is_pinned: bool,
}

pub async fn list_shop_announcements(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopAnnouncementDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopAnnouncementDto>(
        "SELECT id, shop_id, title, body, is_pinned, created_at FROM shop_announcements WHERE shop_id = $1 ORDER BY is_pinned DESC, created_at DESC LIMIT 30",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shop_announcement(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShopAnnouncementRequest>,
) -> Result<(StatusCode, Json<ShopAnnouncementDto>), AppError> {
    auth.require_seller_or_admin()?;
    let title = payload.title.trim().to_string();
    let body = payload.body.trim().to_string();
    if title.len() < 3 || body.len() < 3 {
        return Err(AppError::BadRequest(
            "title and body must be at least 3 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopAnnouncementDto>(
        r#"
        INSERT INTO shop_announcements (id, shop_id, title, body, is_pinned)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, shop_id, title, body, is_pinned, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&title)
    .bind(&body)
    .bind(payload.is_pinned)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_shop_announcement(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "DELETE FROM shop_announcements a USING shops s WHERE a.shop_id = s.id AND a.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WishlistDemandItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub wishlist_count: i64,
    pub stock: i32,
    pub price_cents: i64,
}

pub async fn get_seller_wishlist_demand(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WishlistDemandItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WishlistDemandItemDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            COUNT(w.user_id)::BIGINT AS wishlist_count,
            p.stock,
            p.price_cents
        FROM wishlists w
        JOIN products p ON p.id = w.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY p.id, p.title, p.stock, p.price_cents
        ORDER BY wishlist_count DESC, p.stock ASC
        LIMIT 15
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopBrandProfileDto {
    pub shop_id: Uuid,
    pub tagline: String,
    pub story: String,
    pub website_url: String,
    pub line_oa_handle: String,
    pub instagram_handle: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopBrandProfileRequest {
    pub shop_id: Uuid,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub story: String,
    #[serde(default)]
    pub website_url: String,
    #[serde(default)]
    pub line_oa_handle: String,
    #[serde(default)]
    pub instagram_handle: String,
}

pub async fn get_shop_brand_profile(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<ShopBrandProfileDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ShopBrandProfileDto>(
        "SELECT shop_id, tagline, story, website_url, line_oa_handle, instagram_handle FROM shop_brand_profiles WHERE shop_id = $1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(ShopBrandProfileDto {
        shop_id,
        tagline: String::new(),
        story: String::new(),
        website_url: String::new(),
        line_oa_handle: String::new(),
        instagram_handle: String::new(),
    });

    Ok(Json(row))
}

pub async fn upsert_shop_brand_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpsertShopBrandProfileRequest>,
) -> Result<Json<ShopBrandProfileDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopBrandProfileDto>(
        r#"
        INSERT INTO shop_brand_profiles (shop_id, tagline, story, website_url, line_oa_handle, instagram_handle, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, NOW())
        ON CONFLICT (shop_id)
        DO UPDATE SET
            tagline = EXCLUDED.tagline,
            story = EXCLUDED.story,
            website_url = EXCLUDED.website_url,
            line_oa_handle = EXCLUDED.line_oa_handle,
            instagram_handle = EXCLUDED.instagram_handle,
            updated_at = NOW()
        RETURNING shop_id, tagline, story, website_url, line_oa_handle, instagram_handle
        "#,
    )
    .bind(payload.shop_id)
    .bind(payload.tagline.trim())
    .bind(payload.story.trim())
    .bind(payload.website_url.trim())
    .bind(payload.line_oa_handle.trim())
    .bind(payload.instagram_handle.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopShippingSlaDto {
    pub shop_id: Uuid,
    pub dispatch_sla_hours: i32,
    pub cutoff_hour_local: i16,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopShippingSlaRequest {
    pub shop_id: Uuid,
    pub dispatch_sla_hours: i32,
    pub cutoff_hour_local: i16,
}

pub async fn get_shop_shipping_sla(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopShippingSlaDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopShippingSlaDto>(
        "SELECT id AS shop_id, dispatch_sla_hours, cutoff_hour_local FROM shops WHERE owner_id = $1 OR $2 = 'admin' ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shop_shipping_sla(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpsertShopShippingSlaRequest>,
) -> Result<Json<ShopShippingSlaDto>, AppError> {
    auth.require_seller_or_admin()?;
    if !(1..=168).contains(&payload.dispatch_sla_hours) {
        return Err(AppError::BadRequest(
            "dispatch_sla_hours must be 1..=168".to_string(),
        ));
    }
    if !(0..=23).contains(&payload.cutoff_hour_local) {
        return Err(AppError::BadRequest(
            "cutoff_hour_local must be 0..=23".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopShippingSlaDto>(
        "UPDATE shops SET dispatch_sla_hours = $1, cutoff_hour_local = $2, updated_at = NOW() WHERE id = $3 RETURNING id AS shop_id, dispatch_sla_hours, cutoff_hour_local",
    )
    .bind(payload.dispatch_sla_hours)
    .bind(payload.cutoff_hour_local)
    .bind(payload.shop_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DayOfWeekStatDto {
    pub day_of_week: i32,
    pub order_count: i64,
    pub gmv_cents: i64,
}

pub async fn get_seller_day_of_week_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DayOfWeekStatDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DayOfWeekStatDto>(
        r#"
        SELECT
            EXTRACT(DOW FROM o.created_at)::INT AS day_of_week,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY EXTRACT(DOW FROM o.created_at)::INT
        ORDER BY day_of_week ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopReturnAddressDto {
    pub shop_id: Uuid,
    pub return_address_line: String,
    pub return_contact_phone: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopReturnAddressRequest {
    pub shop_id: Uuid,
    pub return_address_line: String,
    #[serde(default)]
    pub return_contact_phone: String,
}

pub async fn get_shop_return_address(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopReturnAddressDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopReturnAddressDto>(
        "SELECT id AS shop_id, return_address_line, return_contact_phone FROM shops WHERE owner_id = $1 OR $2 = 'admin' ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shop_return_address(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpsertShopReturnAddressRequest>,
) -> Result<Json<ShopReturnAddressDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShopReturnAddressDto>(
        "UPDATE shops SET return_address_line = $1, return_contact_phone = $2, updated_at = NOW() WHERE id = $3 RETURNING id AS shop_id, return_address_line, return_contact_phone",
    )
    .bind(payload.return_address_line.trim())
    .bind(payload.return_contact_phone.trim())
    .bind(payload.shop_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}
