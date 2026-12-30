//! `catalog::enrichment` — modular handlers and DTOs.

use super::*;

pub async fn upsert_product_specs(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertProductSpecsRequest>,
) -> Result<Json<Vec<ProductSpecDto>>, AppError> {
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

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_specs WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for (idx, sp) in payload.specs.iter().take(25).enumerate() {
        let k = sp.spec_key.trim();
        let v = sp.spec_value.trim();
        if k.is_empty() || v.is_empty() {
            continue;
        }
        sqlx::query(
            r#"
            INSERT INTO product_specs (id, product_id, spec_key, spec_value, position)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (product_id, spec_key)
            DO UPDATE SET spec_value = EXCLUDED.spec_value, position = EXCLUDED.position
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(k)
        .bind(v)
        .bind(idx as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_specs(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductSizeGuideDto {
    pub product_id: Uuid,
    pub unit: String,
    pub rows_json: serde_json::Value,
    pub notes: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSizeGuideRequest {
    #[serde(default = "default_size_unit")]
    pub unit: String,
    pub rows_json: serde_json::Value,
    #[serde(default)]
    pub notes: String,
}

pub(super) fn default_size_unit() -> String {
    "cm".to_string()
}

pub async fn get_product_size_guide(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Option<ProductSizeGuideDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductSizeGuideDto>(
        "SELECT product_id, unit, rows_json, notes FROM product_size_guides WHERE product_id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_product_size_guide(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertSizeGuideRequest>,
) -> Result<Json<ProductSizeGuideDto>, AppError> {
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

    let dto = sqlx::query_as::<_, ProductSizeGuideDto>(
        r#"
        INSERT INTO product_size_guides (product_id, unit, rows_json, notes, updated_at)
        VALUES ($1, $2, $3, $4, NOW())
        ON CONFLICT (product_id)
        DO UPDATE SET unit = EXCLUDED.unit, rows_json = EXCLUDED.rows_json, notes = EXCLUDED.notes, updated_at = NOW()
        RETURNING product_id, unit, rows_json, notes
        "#,
    )
    .bind(product_id)
    .bind(payload.unit.trim())
    .bind(&payload.rows_json)
    .bind(payload.notes.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RestockAlertStatusDto {
    pub product_id: Uuid,
    pub subscribed: bool,
    pub subscriber_count: i64,
}

pub async fn get_restock_alert_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<Json<RestockAlertStatusDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (subscribed, subscriber_count): (bool, i64) = sqlx::query_as(
        r#"
        SELECT
            EXISTS(SELECT 1 FROM stock_subscriptions WHERE user_id = $1 AND product_id = $2),
            (SELECT COUNT(*)::BIGINT FROM stock_subscriptions WHERE product_id = $2)
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(RestockAlertStatusDto {
        product_id,
        subscribed,
        subscriber_count,
    }))
}

pub async fn unsubscribe_back_in_stock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM stock_subscriptions WHERE user_id = $1 AND product_id = $2")
        .bind(auth.user_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_product_question(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, question_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        "DELETE FROM product_questions WHERE id = $1 AND product_id = $2 AND (buyer_id = $3 OR $4 = 'admin')",
    )
    .bind(question_id)
    .bind(product_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "question not found or you do not have permission to delete it".to_string(),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateLowStockThresholdRequest {
    pub min_stock_threshold: i32,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct LowStockProductDto {
    pub product_id: Uuid,
    pub shop_id: Uuid,
    pub title: String,
    pub stock: i32,
    pub min_stock_threshold: i32,
    pub price_cents: i64,
}

pub async fn update_product_low_stock_threshold(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateLowStockThresholdRequest>,
) -> Result<Json<LowStockProductDto>, AppError> {
    auth.require_seller_or_admin()?;
    if !(0..=10_000).contains(&payload.min_stock_threshold) {
        return Err(AppError::BadRequest(
            "min_stock_threshold must be between 0 and 10000".to_string(),
        ));
    }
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

    let dto = sqlx::query_as::<_, LowStockProductDto>(
        r#"
        UPDATE products
        SET min_stock_threshold = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id AS product_id, shop_id, title, stock, min_stock_threshold, price_cents
        "#,
    )
    .bind(payload.min_stock_threshold)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn list_seller_low_stock_products(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<LowStockProductDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, LowStockProductDto>(
        r#"
        SELECT p.id AS product_id, p.shop_id, p.title, p.stock, p.min_stock_threshold, p.price_cents
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
          AND p.stock <= p.min_stock_threshold
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY (p.stock - p.min_stock_threshold) ASC, p.stock ASC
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
pub struct SavedComparisonDto {
    pub id: Uuid,
    pub name: String,
    pub product_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSavedComparisonRequest {
    pub name: String,
    pub product_ids: Vec<Uuid>,
}

pub async fn list_saved_comparisons(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SavedComparisonDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SavedComparisonDto>(
        "SELECT id, name, product_ids, created_at FROM saved_comparisons WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_saved_comparison(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSavedComparisonRequest>,
) -> Result<(StatusCode, Json<SavedComparisonDto>), AppError> {
    let name = payload.name.trim().to_string();
    if name.len() < 2 || name.len() > 80 {
        return Err(AppError::BadRequest(
            "name must be 2..80 characters".to_string(),
        ));
    }
    if payload.product_ids.len() < 2 || payload.product_ids.len() > 6 {
        return Err(AppError::BadRequest(
            "product_ids must contain between 2 and 6 products".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SavedComparisonDto>(
        r#"
        INSERT INTO saved_comparisons (id, user_id, name, product_ids)
        VALUES ($1, $2, $3, $4)
        RETURNING id, name, product_ids, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&name)
    .bind(&payload.product_ids)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_saved_comparison(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM saved_comparisons WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReservedStockItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub available_stock: i32,
    pub reserved_stock: i64,
    pub pending_orders: i64,
}

pub async fn list_seller_reserved_stock(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ReservedStockItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ReservedStockItemDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            p.stock AS available_stock,
            COALESCE(SUM(oi.quantity), 0)::BIGINT AS reserved_stock,
            COUNT(DISTINCT o.id)::BIGINT AS pending_orders
        FROM order_items oi
        JOIN orders o ON o.id = oi.order_id
        JOIN products p ON p.id = oi.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE o.status = 'pending_payment'
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title, p.stock
        ORDER BY reserved_stock DESC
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
pub struct ArchivedProductDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub title: String,
    pub price_cents: i64,
    pub stock: i32,
    pub archived_at: DateTime<Utc>,
}

pub async fn archive_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ArchivedProductDto>, AppError> {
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

    let dto = sqlx::query_as::<_, ArchivedProductDto>(
        r#"
        UPDATE products
        SET is_active = FALSE, archived_at = NOW(), updated_at = NOW()
        WHERE id = $1
        RETURNING id, shop_id, title, price_cents, stock, archived_at
        "#,
    )
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn restore_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        r#"
        UPDATE products p
        SET is_active = TRUE, archived_at = NULL, updated_at = NOW()
        FROM shops s
        WHERE p.shop_id = s.id AND p.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')
        "#,
    )
    .bind(product_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "product not found or not owned by seller".to_string(),
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_archived_products(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ArchivedProductDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ArchivedProductDto>(
        r#"
        SELECT p.id, p.shop_id, p.title, p.price_cents, p.stock, p.archived_at
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.archived_at IS NOT NULL
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY p.archived_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductSeoDto {
    pub product_id: Uuid,
    pub seo_title: String,
    pub seo_description: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductSeoRequest {
    pub seo_title: String,
    pub seo_description: String,
}

pub async fn get_product_seo(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductSeoDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductSeoDto>(
        "SELECT id AS product_id, seo_title, seo_description FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_seo(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateProductSeoRequest>,
) -> Result<Json<ProductSeoDto>, AppError> {
    auth.require_seller_or_admin()?;
    let title = payload.seo_title.trim().chars().take(120).collect::<String>();
    let desc = payload
        .seo_description
        .trim()
        .chars()
        .take(320)
        .collect::<String>();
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

    let dto = sqlx::query_as::<_, ProductSeoDto>(
        "UPDATE products SET seo_title = $1, seo_description = $2, updated_at = NOW() WHERE id = $3 RETURNING id AS product_id, seo_title, seo_description",
    )
    .bind(&title)
    .bind(&desc)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WishlistToCartResponse {
    pub added_count: usize,
    pub skipped_count: usize,
}

pub async fn move_wishlist_to_cart(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WishlistToCartResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items: Vec<(Uuid, bool, i32)> = sqlx::query_as(
        r#"
        SELECT w.product_id, p.is_active, p.stock
        FROM wishlists w
        JOIN products p ON p.id = w.product_id
        WHERE w.user_id = $1
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    let mut added_count = 0usize;
    let mut skipped_count = 0usize;
    let mut tx = pool.begin().await?;
    for (product_id, is_active, stock) in items {
        if !is_active || stock <= 0 {
            skipped_count += 1;
            continue;
        }
        let existing: Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, quantity FROM cart_items WHERE user_id = $1 AND product_id = $2 AND variant_id IS NULL",
        )
        .bind(auth.user_id)
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((cid, cur_qty)) = existing {
            sqlx::query("UPDATE cart_items SET quantity = $1, updated_at = NOW() WHERE id = $2")
                .bind((cur_qty + 1).min(stock))
                .bind(cid)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "INSERT INTO cart_items (id, user_id, product_id, variant_id, quantity) VALUES ($1, $2, $3, NULL, 1)",
            )
            .bind(Uuid::now_v7())
            .bind(auth.user_id)
            .bind(product_id)
            .execute(&mut *tx)
            .await?;
        }
        added_count += 1;
    }
    tx.commit().await?;

    Ok(Json(WishlistToCartResponse {
        added_count,
        skipped_count,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductAvailabilityDto {
    pub product_id: Uuid,
    pub in_stock: bool,
    pub stock: i32,
    pub is_preorder: bool,
    pub estimated_dispatch_days: i32,
    pub shop_vacation_mode: bool,
    pub upcoming_holidays_count: i64,
}

