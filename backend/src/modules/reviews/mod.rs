use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/api/v1/products/{id}/reviews",
        get(list_product_reviews).post(upsert_product_review),
    )
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReviewDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub rating: i16,
    pub comment: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductReviewsResponse {
    pub product_id: Uuid,
    pub average_rating: f64,
    pub review_count: i64,
    pub items: Vec<ReviewDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertReviewRequest {
    pub rating: i16,
    #[serde(default)]
    pub comment: String,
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
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductReviewsResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment, r.created_at
        FROM reviews r
        JOIN users u ON u.id = r.buyer_id
        WHERE r.product_id = $1
        ORDER BY r.created_at DESC
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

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
        items,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/reviews",
    tag = "Reviews",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = UpsertReviewRequest,
    responses((status = 201, description = "Review saved", body = ReviewDto))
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

    let review_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO reviews (id, product_id, buyer_id, rating, comment)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (product_id, buyer_id)
        DO UPDATE SET rating = EXCLUDED.rating, comment = EXCLUDED.comment, updated_at = NOW()
        RETURNING id
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(auth.user_id)
    .bind(payload.rating)
    .bind(payload.comment.trim())
    .fetch_one(pool)
    .await?;

    let review = sqlx::query_as::<_, ReviewDto>(
        r#"
        SELECT r.id, r.product_id, r.buyer_id, u.display_name AS buyer_name, r.rating, r.comment, r.created_at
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
