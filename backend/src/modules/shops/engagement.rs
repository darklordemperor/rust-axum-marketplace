//! `shops::engagement` — modular handlers and DTOs.

use super::*;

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

