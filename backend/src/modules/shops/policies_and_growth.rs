//! `shops::policies_and_growth` — modular handlers and DTOs.

use super::*;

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
