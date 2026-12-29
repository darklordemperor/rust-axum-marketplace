use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::{AuthUser, decode_access_token},
    error::AppError,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/products/{id}/reviews",
            get(list_product_reviews).post(upsert_product_review),
        )
        .route(
            "/api/v1/products/{id}/reviews/photos",
            get(list_product_review_photos),
        )
        .route("/api/v1/reviews/{id}/photos", post(add_review_photo))
        .route("/api/v1/seller/reviews", get(list_seller_reviews))
        .route("/api/v1/seller/reviews/{id}/reply", post(reply_to_review))
        .route(
            "/api/v1/seller/reviews/{id}/pin",
            axum::routing::patch(pin_review),
        )
        .route("/api/v1/reviews/{id}/helpful", post(vote_review_helpful))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReviewDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub rating: i16,
    pub comment: String,
    pub verified_purchase: bool,
    pub image_url: Option<String>,
    pub seller_reply: Option<String>,
    pub seller_replied_at: Option<DateTime<Utc>>,
    pub helpful_count: i32,
    pub is_pinned: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductReviewsResponse {
    pub product_id: Uuid,
    pub average_rating: f64,
    pub review_count: i64,
    pub can_review: bool,
    pub items: Vec<ReviewDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertReviewRequest {
    pub rating: i16,
    #[serde(default)]
    pub comment: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReplyReviewRequest {
    pub reply: String,
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}/reviews",
    tag = "Reviews",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Product reviews and average rating", body = ProductReviewsResponse))
)]
pub async fn list_product_reviews(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductReviewsResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment,
               r.verified_purchase, r.image_url, r.seller_reply, r.seller_replied_at, r.helpful_count, r.is_pinned, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.product_id = $1
        ORDER BY r.is_pinned DESC, r.verified_purchase DESC, r.created_at DESC
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    let mut can_review = false;
    if let Some(auth_val) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(token) = auth_val.strip_prefix("Bearer ")
        && let Ok(claims) = decode_access_token(token, &state.config.jwt_secret)
    {
        can_review = sqlx::query_scalar(
            r#"
            SELECT EXISTS(
                SELECT 1
                FROM orders o
                JOIN order_items oi ON oi.order_id = o.id
                WHERE o.buyer_id = $1
                  AND oi.product_id = $2
                  AND o.status IN ('paid', 'processing', 'shipped', 'delivered')
            )
            "#,
        )
        .bind(claims.sub)
        .bind(product_id)
        .fetch_one(pool)
        .await
        .unwrap_or(false);
    }

    let review_count = items.len() as i64;
    let average_rating = if review_count == 0 {
        0.0
    } else {
        let sum: i64 = items.iter().map(|r| i64::from(r.rating)).sum();
        ((sum as f64 / review_count as f64) * 100.0).round() / 100.0
    };

    Ok(Json(ProductReviewsResponse {
        product_id,
        average_rating,
        review_count,
        can_review,
        items,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/reviews",
    tag = "Reviews",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = UpsertReviewRequest,
    responses((status = 201, description = "Review saved with verified-purchase check", body = ReviewDto))
)]
pub async fn upsert_product_review(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertReviewRequest>,
) -> Result<(StatusCode, Json<ReviewDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    if !(1..=5).contains(&payload.rating) {
        return Err(AppError::BadRequest(
            "rating must be between 1 and 5".to_string(),
        ));
    }

    let exists: Option<Uuid> = sqlx::query_scalar("SELECT id FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound(format!(
            "product {product_id} not found"
        )));
    }

    let verified_purchase: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM orders o
            JOIN order_items oi ON oi.order_id = o.id
            WHERE o.buyer_id = $1
              AND oi.product_id = $2
              AND o.status IN ('paid', 'processing', 'shipped', 'delivered')
        )
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    if !verified_purchase {
        return Err(AppError::Forbidden(
            "you can only review products you have purchased".to_string(),
        ));
    }

    let image_url = payload
        .image_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let review_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO reviews (id, product_id, buyer_id, rating, comment, verified_purchase, image_url)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (product_id, buyer_id)
        DO UPDATE SET
            rating = EXCLUDED.rating,
            comment = EXCLUDED.comment,
            verified_purchase = EXCLUDED.verified_purchase,
            image_url = COALESCE(EXCLUDED.image_url, reviews.image_url),
            updated_at = NOW()
        RETURNING id
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(auth.user_id)
    .bind(payload.rating)
    .bind(payload.comment.trim())
    .bind(verified_purchase)
    .bind(&image_url)
    .fetch_one(pool)
    .await?;

    let review = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment,
               r.verified_purchase, r.image_url, r.seller_reply, r.seller_replied_at, r.helpful_count, r.is_pinned, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(review)))
}

#[utoipa::path(
    post,
    path = "/api/v1/seller/reviews/{id}/reply",
    tag = "Reviews",
    params(("id" = Uuid, Path, description = "Review ID")),
    request_body = ReplyReviewRequest,
    responses((status = 200, description = "Seller reply posted to review", body = ReviewDto))
)]
pub async fn reply_to_review(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(review_id): Path<Uuid>,
    Json(payload): Json<ReplyReviewRequest>,
) -> Result<Json<ReviewDto>, AppError> {
    auth.require_seller_or_admin()?;
    let reply = payload.reply.trim().to_string();
    if reply.len() < 2 {
        return Err(AppError::BadRequest(
            "reply must be at least 2 characters".to_string(),
        ));
    }

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner_id: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT s.owner_id
        FROM reviews r
        JOIN products p ON p.id = r.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE r.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_optional(pool)
    .await?;

    let owner = owner_id.ok_or_else(|| AppError::NotFound("review not found".to_string()))?;
    if owner != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this review".to_string(),
        ));
    }

    sqlx::query("UPDATE reviews SET seller_reply = $1, seller_replied_at = NOW() WHERE id = $2")
        .bind(&reply)
        .bind(review_id)
        .execute(pool)
        .await?;

    let review = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment,
               r.verified_purchase, r.image_url, r.seller_reply, r.seller_replied_at, r.helpful_count, r.is_pinned, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(review))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/reviews",
    tag = "Reviews",
    responses((status = 200, description = "Customer reviews across seller shops", body = [ReviewDto]))
)]
pub async fn list_seller_reviews(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ReviewDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment,
               r.verified_purchase, r.image_url, r.seller_reply, r.seller_replied_at, r.helpful_count, r.is_pinned, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        JOIN products p ON p.id = r.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY r.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HelpfulVoteResponse {
    pub review_id: Uuid,
    pub helpful_count: i32,
    pub voted: bool,
}

/// Idempotent helpfulness upvote on a product review (1 vote per user per review).
pub async fn vote_review_helpful(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(review_id): Path<Uuid>,
) -> Result<Json<HelpfulVoteResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO review_votes (review_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(review_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    let helpful_count: i32 = if inserted > 0 {
        sqlx::query_scalar(
            "UPDATE reviews SET helpful_count = helpful_count + 1 WHERE id = $1 RETURNING helpful_count",
        )
        .bind(review_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("review not found".to_string()))?
    } else {
        sqlx::query_scalar("SELECT helpful_count FROM reviews WHERE id = $1")
            .bind(review_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("review not found".to_string()))?
    };

    tx.commit().await?;

    Ok(Json(HelpfulVoteResponse {
        review_id,
        helpful_count,
        voted: true,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PinReviewRequest {
    pub is_pinned: bool,
}

pub async fn pin_review(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(review_id): Path<Uuid>,
    Json(payload): Json<PinReviewRequest>,
) -> Result<Json<ReviewDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM reviews r JOIN products p ON p.id = r.product_id JOIN shops s ON s.id = p.shop_id WHERE r.id = $1",
    )
    .bind(review_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("review not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this review".to_string(),
        ));
    }

    sqlx::query("UPDATE reviews SET is_pinned = $1 WHERE id = $2")
        .bind(payload.is_pinned)
        .bind(review_id)
        .execute(pool)
        .await?;

    let review = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment,
               r.verified_purchase, r.image_url, r.seller_reply, r.seller_replied_at, r.helpful_count, r.is_pinned, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.id = $1
        "#,
    )
    .bind(review_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(review))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddReviewPhotoRequest {
    pub image_url: String,
    #[serde(default)]
    pub caption: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReviewPhotoDto {
    pub id: Uuid,
    pub review_id: Uuid,
    pub image_url: String,
    pub caption: String,
    pub created_at: DateTime<Utc>,
}

pub async fn add_review_photo(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(review_id): Path<Uuid>,
    Json(payload): Json<AddReviewPhotoRequest>,
) -> Result<(StatusCode, Json<ReviewPhotoDto>), AppError> {
    let url = payload.image_url.trim().to_string();
    if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/')) {
        return Err(AppError::BadRequest(
            "image_url must be a valid http(s) or relative path".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let buyer_id: Option<Uuid> = sqlx::query_scalar("SELECT buyer_id FROM reviews WHERE id = $1")
        .bind(review_id)
        .fetch_optional(pool)
        .await?;
    let owner = buyer_id.ok_or_else(|| AppError::NotFound("review not found".to_string()))?;
    if owner != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only add photos to your own review".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ReviewPhotoDto>(
        "INSERT INTO review_photos (id, review_id, image_url, caption) VALUES ($1, $2, $3, $4) RETURNING id, review_id, image_url, caption, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(review_id)
    .bind(&url)
    .bind(payload.caption.trim().chars().take(160).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_product_review_photos(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ReviewPhotoDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ReviewPhotoDto>(
        r#"
        SELECT rp.id, rp.review_id, rp.image_url, rp.caption, rp.created_at
        FROM review_photos rp
        JOIN reviews r ON r.id = rp.review_id
        WHERE r.product_id = $1
        ORDER BY rp.created_at DESC
        LIMIT 24
        "#,
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
