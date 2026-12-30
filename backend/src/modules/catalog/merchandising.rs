//! `catalog::merchandising` — modular handlers and DTOs.

use super::*;

pub async fn add_bundle_to_cart(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(bundle_id): Path<Uuid>,
) -> Result<Json<AddBundleToCartResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items: Vec<(Uuid, i32)> = sqlx::query_as(
        r#"
        SELECT bi.product_id, bi.quantity
        FROM bundle_items bi
        JOIN product_bundles b ON b.id = bi.bundle_id
        WHERE b.id = $1 AND b.is_active = TRUE
        "#,
    )
    .bind(bundle_id)
    .fetch_all(pool)
    .await?;

    if items.is_empty() {
        return Err(AppError::NotFound("active bundle not found".to_string()));
    }

    let mut tx = pool.begin().await?;
    for (product_id, qty) in &items {
        let updated = sqlx::query(
            "UPDATE cart_items SET quantity = quantity + $1, updated_at = NOW() WHERE user_id = $2 AND product_id = $3 AND variant_id IS NULL",
        )
        .bind(*qty)
        .bind(auth.user_id)
        .bind(*product_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();

        if updated == 0 {
            sqlx::query(
                "INSERT INTO cart_items (id, user_id, product_id, variant_id, quantity) VALUES ($1, $2, $3, NULL, $4)",
            )
            .bind(Uuid::now_v7())
            .bind(auth.user_id)
            .bind(*product_id)
            .bind(*qty)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;

    Ok(Json(AddBundleToCartResponse {
        bundle_id,
        added_items: items.len(),
    }))
}

pub async fn record_product_view(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO user_recent_views (user_id, product_id, viewed_at)
        VALUES ($1, $2, NOW())
        ON CONFLICT (user_id, product_id)
        DO UPDATE SET viewed_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .execute(pool)
    .await?;

    // Trim to latest 20 per user
    let _ = sqlx::query(
        r#"
        DELETE FROM user_recent_views
        WHERE user_id = $1
          AND product_id NOT IN (
              SELECT product_id FROM user_recent_views
              WHERE user_id = $1
              ORDER BY viewed_at DESC
              LIMIT 20
          )
        "#,
    )
    .bind(auth.user_id)
    .execute(pool)
    .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_recently_viewed(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductSummaryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM user_recent_views v
        JOIN products p ON p.id = v.product_id
        WHERE v.user_id = $1 AND p.is_active = TRUE
        ORDER BY v.viewed_at DESC
        LIMIT 12
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize)]
pub struct CompareQuery {
    pub ids: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductCompareItemDto {
    pub id: Uuid,
    pub title: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub is_featured: bool,
    pub category_name: String,
    pub shop_name: String,
    pub shop_verified: bool,
    pub avg_rating: f64,
    pub review_count: i64,
}

/// Side-by-side product comparison matrix (2..=4 product UUIDs).
pub async fn compare_products(
    State(state): State<AppState>,
    Query(query): Query<CompareQuery>,
) -> Result<Json<Vec<ProductCompareItemDto>>, AppError> {
    let ids: Vec<Uuid> = query
        .ids
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| Uuid::parse_str(s).ok())
        .take(4)
        .collect();
    if ids.len() < 2 {
        return Err(AppError::BadRequest(
            "provide 2 to 4 valid product UUIDs in ?ids=".to_string(),
        ));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductCompareItemDto>(
        r#"
        SELECT
            p.id,
            p.title,
            p.price_cents,
            TRIM(p.currency) AS currency,
            p.stock,
            p.is_featured,
            COALESCE(c.name, 'General') AS category_name,
            s.name AS shop_name,
            s.is_verified AS shop_verified,
            COALESCE(ROUND(AVG(r.rating)::NUMERIC, 2)::FLOAT8, 0.0) AS avg_rating,
            COUNT(r.id)::BIGINT AS review_count
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN categories c ON c.id = p.category_id
        LEFT JOIN reviews r ON r.product_id = p.id
        WHERE p.id = ANY($1) AND p.is_active = TRUE
        GROUP BY p.id, p.title, p.price_cents, p.currency, p.stock, p.is_featured, c.name, s.name, s.is_verified
        "#,
    )
    .bind(&ids)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ToggleFeaturedRequest {
    pub is_featured: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ToggleFeaturedResponse {
    pub product_id: Uuid,
    pub is_featured: bool,
}

pub async fn toggle_product_featured(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<ToggleFeaturedRequest>,
) -> Result<Json<ToggleFeaturedResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    sqlx::query("UPDATE products SET is_featured = $1, updated_at = NOW() WHERE id = $2")
        .bind(payload.is_featured)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(Json(ToggleFeaturedResponse {
        product_id,
        is_featured: payload.is_featured,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetProductTagsRequest {
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductTagsResponse {
    pub product_id: Uuid,
    pub tags: Vec<String>,
}

pub async fn set_product_tags(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<SetProductTagsRequest>,
) -> Result<Json<ProductTagsResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let mut clean: Vec<String> = payload
        .tags
        .into_iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| t.len() >= 2 && t.len() <= 32)
        .take(10)
        .collect();
    clean.sort();
    clean.dedup();

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_tags WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
    for tag in &clean {
        sqlx::query(
            "INSERT INTO product_tags (product_id, tag) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(product_id)
        .bind(tag)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    Ok(Json(ProductTagsResponse {
        product_id,
        tags: clean,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PopularTagDto {
    pub tag: String,
    pub product_count: i64,
}

pub async fn list_popular_tags(
    State(state): State<AppState>,
) -> Result<Json<Vec<PopularTagDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, PopularTagDto>(
        r#"
        SELECT pt.tag, COUNT(*)::BIGINT AS product_count
        FROM product_tags pt
        JOIN products p ON p.id = pt.product_id
        WHERE p.is_active = TRUE
        GROUP BY pt.tag
        ORDER BY product_count DESC, pt.tag ASC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AdjustStockRequest {
    pub delta: i32,
    pub reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdjustStockResponse {
    pub product_id: Uuid,
    pub previous_stock: i32,
    pub new_stock: i32,
    pub delta: i32,
    pub reason: String,
}

/// Atomic inventory adjustment with reason audit trail (`restock`, `damaged`, `inventory_count`).
pub async fn adjust_product_stock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<AdjustStockRequest>,
) -> Result<Json<AdjustStockResponse>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.delta == 0 {
        return Err(AppError::BadRequest("delta must be non-zero".to_string()));
    }
    let reason = payload.reason.trim().to_lowercase();
    if !matches!(reason.as_str(), "restock" | "damaged" | "inventory_count" | "adjustment") {
        return Err(AppError::BadRequest(
            "reason must be restock, damaged, inventory_count, or adjustment".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, i32)> = sqlx::query_as(
        "SELECT s.owner_id, p.stock FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1 FOR UPDATE OF p",
    )
    .bind(product_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (owner_id, prev_stock) =
        row.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let new_stock = prev_stock + payload.delta;
    if new_stock < 0 {
        return Err(AppError::Conflict(format!(
            "cannot adjust stock below 0 (current {prev_stock}, delta {})",
            payload.delta
        )));
    }

    sqlx::query("UPDATE products SET stock = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_stock)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(payload.delta)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    Ok(Json(AdjustStockResponse {
        product_id,
        previous_stock: prev_stock,
        new_stock,
        delta: payload.delta,
        reason,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetPreorderRequest {
    pub is_preorder: bool,
    pub preorder_release_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PreorderResponse {
    pub product_id: Uuid,
    pub is_preorder: bool,
    pub preorder_release_at: Option<DateTime<Utc>>,
}

pub async fn set_product_preorder(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<SetPreorderRequest>,
) -> Result<Json<PreorderResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE products SET is_preorder = $1, preorder_release_at = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(payload.is_preorder)
    .bind(payload.preorder_release_at)
    .bind(product_id)
    .execute(pool)
    .await?;

    Ok(Json(PreorderResponse {
        product_id,
        is_preorder: payload.is_preorder,
        preorder_release_at: payload.preorder_release_at,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PriceHistoryPointDto {
    pub id: Uuid,
    pub old_price_cents: i64,
    pub new_price_cents: i64,
    pub changed_at: DateTime<Utc>,
}

pub async fn list_product_price_history(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<PriceHistoryPointDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, PriceHistoryPointDto>(
        "SELECT id, old_price_cents, new_price_cents, changed_at FROM product_price_history WHERE product_id = $1 ORDER BY changed_at DESC LIMIT 20",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SavedSearchDto {
    pub id: Uuid,
    pub label: String,
    pub query_text: String,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSavedSearchRequest {
    pub label: String,
    #[serde(default)]
    pub query_text: String,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
}

pub async fn list_saved_searches(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SavedSearchDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SavedSearchDto>(
        "SELECT id, label, query_text, min_price_cents, max_price_cents, created_at FROM saved_searches WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_saved_search(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSavedSearchRequest>,
) -> Result<(StatusCode, Json<SavedSearchDto>), AppError> {
    let label = payload.label.trim().to_string();
    if label.len() < 2 {
        return Err(AppError::BadRequest(
            "label must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SavedSearchDto>(
        r#"
        INSERT INTO saved_searches (id, user_id, label, query_text, min_price_cents, max_price_cents)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, label, query_text, min_price_cents, max_price_cents, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&label)
    .bind(payload.query_text.trim())
    .bind(payload.min_price_cents)
    .bind(payload.max_price_cents)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_saved_search(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(search_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM saved_searches WHERE id = $1 AND user_id = $2")
        .bind(search_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Customers Also Viewed recommendations via co-occurrence in `user_recent_views`.
pub async fn list_also_viewed_products(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductSummaryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM user_recent_views v1
        JOIN user_recent_views v2 ON v2.user_id = v1.user_id AND v2.product_id <> v1.product_id
        JOIN products p ON p.id = v2.product_id
        WHERE v1.product_id = $1 AND p.is_active = TRUE
        GROUP BY p.id
        ORDER BY COUNT(*) DESC, p.created_at DESC
        LIMIT 6
        "#,
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn list_subscribed_categories(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CategoryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CategoryDto>(
        r#"
        SELECT c.id, c.name, c.slug
        FROM category_subscriptions cs
        JOIN categories c ON c.id = cs.category_id
        WHERE cs.user_id = $1
        ORDER BY cs.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn subscribe_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(category_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO category_subscriptions (user_id, category_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(category_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn unsubscribe_category(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(category_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM category_subscriptions WHERE user_id = $1 AND category_id = $2")
        .bind(auth.user_id)
        .bind(category_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductSpecDto {
    pub spec_key: String,
    pub spec_value: String,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertProductSpecsRequest {
    pub specs: Vec<ProductSpecDto>,
}

pub async fn list_product_specs(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductSpecDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductSpecDto>(
        "SELECT spec_key, spec_value, position FROM product_specs WHERE product_id = $1 ORDER BY position ASC, spec_key ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

