//! `catalog::engagement` — modular handlers and DTOs.

use super::*;

#[utoipa::path(
    post,
    path = "/api/v1/seller/questions/{id}/answer",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Question ID")),
    request_body = AnswerQuestionRequest,
    responses((status = 200, description = "Seller answer saved", body = ProductQuestionDto))
)]
pub async fn answer_product_question(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(question_id): Path<Uuid>,
    Json(payload): Json<AnswerQuestionRequest>,
) -> Result<Json<ProductQuestionDto>, AppError> {
    auth.require_seller_or_admin()?;
    let answer = payload.answer.trim().to_string();
    if answer.len() < 2 {
        return Err(AppError::BadRequest(
            "answer must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner_info: Option<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT s.owner_id, q.buyer_id, q.product_id, p.title FROM product_questions q JOIN products p ON p.id = q.product_id JOIN shops s ON s.id = p.shop_id WHERE q.id = $1",
    )
    .bind(question_id)
    .fetch_optional(pool)
    .await?;
    let (owner_id, buyer_id, product_id, product_title) =
        owner_info.ok_or_else(|| AppError::NotFound("question not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this question".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE product_questions SET answer = $1, answered_at = NOW() WHERE id = $2")
        .bind(&answer)
        .bind(question_id)
        .execute(&mut *tx)
        .await?;

    let notif_title = format!("Seller answered your question on {product_title}");
    let notif_body = format!("Answer: {answer}");
    sqlx::query(
        "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'qa_answer')",
    )
    .bind(Uuid::now_v7())
    .bind(buyer_id)
    .bind(&notif_title)
    .bind(&notif_body)
    .execute(&mut *tx)
    .await?;

    let ev = serde_json::json!({
        "question_id": question_id,
        "product_id": product_id,
        "buyer_id": buyer_id,
        "notification_title": notif_title,
        "notification_body": notif_body
    });
    let _ = enqueue_event(
        &mut tx,
        "product_question",
        question_id,
        &state.config.kafka_topic_orders,
        "QuestionAnswered",
        &ev,
    )
    .await;
    tx.commit().await?;

    let dto = sqlx::query_as::<_, ProductQuestionDto>(
        r#"
        SELECT q.id, q.product_id, q.buyer_id, u.display_name AS buyer_name,
               q.question, q.answer, q.answered_at, q.created_at
        FROM product_questions q
        JOIN users u ON u.id = q.buyer_id
        WHERE q.id = $1
        "#,
    )
    .bind(question_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SellerProductQuestionDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub question: String,
    pub answer: Option<String>,
    pub answered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/questions",
    tag = "Catalog",
    responses((status = 200, description = "Product questions for seller shops (unanswered first)", body = [SellerProductQuestionDto]))
)]
pub async fn list_seller_questions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SellerProductQuestionDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SellerProductQuestionDto>(
        r#"
        SELECT q.id, q.product_id, p.title AS product_title, q.buyer_id,
               u.display_name AS buyer_name, q.question, q.answer, q.answered_at, q.created_at
        FROM product_questions q
        JOIN products p ON p.id = q.product_id
        JOIN shops s ON s.id = p.shop_id
        JOIN users u ON u.id = q.buyer_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY (q.answer IS NULL) DESC, q.created_at DESC
        LIMIT 100
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

pub fn escape_csv_cell(raw: &str) -> String {
    let trimmed = raw.replace(['\r', '\n'], " ");
    let safe = if trimmed.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{trimmed}")
    } else {
        trimmed
    };
    if safe.contains(',') || safe.contains('"') {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/products/export.csv",
    tag = "Catalog",
    responses((status = 200, description = "CSV export of seller products"))
)]
pub async fn export_seller_products_csv(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct ExportProductRow {
        id: Uuid,
        shop_name: String,
        title: String,
        slug: String,
        price_cents: i64,
        currency: String,
        stock: i32,
        is_active: bool,
        created_at: DateTime<Utc>,
    }

    let rows = sqlx::query_as::<_, ExportProductRow>(
        r#"
        SELECT p.id, s.name AS shop_name, p.title, p.slug, p.price_cents,
               TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY p.created_at DESC
        LIMIT 5000
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    let mut csv = String::from("product_id,shop_name,title,slug,price_cents,currency,stock,is_active,created_at\n");
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            r.id,
            escape_csv_cell(&r.shop_name),
            escape_csv_cell(&r.title),
            escape_csv_cell(&r.slug),
            r.price_cents,
            escape_csv_cell(&r.currency),
            r.stock,
            r.is_active,
            r.created_at.to_rfc3339()
        ));
    }

    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"products.csv\""),
            ),
        ],
        csv,
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SuggestQuery {
    pub q: String,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductSuggestionDto {
    pub id: Uuid,
    pub title: String,
    pub slug: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub similarity: f32,
}

/// Fuzzy typo-tolerant product autocomplete powered by PostgreSQL `pg_trgm`.
pub async fn suggest_products(
    State(state): State<AppState>,
    Query(query): Query<SuggestQuery>,
) -> Result<Json<Vec<ProductSuggestionDto>>, AppError> {
    let term = query.q.trim();
    if term.len() < 2 {
        return Ok(Json(Vec::new()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = query.limit.unwrap_or(8).clamp(1, 20);
    let ilike = format!("%{term}%");
    let rows = sqlx::query_as::<_, ProductSuggestionDto>(
        r#"
        SELECT id, title, slug, price_cents, TRIM(currency) AS currency, stock,
               GREATEST(similarity(title, $1), word_similarity($1, title))::REAL AS similarity
        FROM products
        WHERE is_active = TRUE
          AND (
              title ILIKE $2
              OR similarity(title, $1) > 0.18
              OR word_similarity($1, title) > 0.35
          )
        ORDER BY similarity DESC, stock DESC, id DESC
        LIMIT $3
        "#,
    )
    .bind(term)
    .bind(&ilike)
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct InventoryAlertDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub title: String,
    pub stock: i32,
    pub low_stock_threshold: i32,
    pub price_cents: i64,
    pub currency: String,
}

/// Lists out-of-stock and low-stock products for seller shops (lowest stock first).
pub async fn list_seller_inventory_alerts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<InventoryAlertDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, InventoryAlertDto>(
        r#"
        SELECT p.id, p.shop_id, s.name AS shop_name, p.title, p.stock,
               p.low_stock_threshold, p.price_cents, TRIM(p.currency) AS currency
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
          AND p.stock <= p.low_stock_threshold
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY p.stock ASC, p.updated_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct CategoryFacetDto {
    pub id: Uuid,
    pub name: String,
    pub count: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProductFacetsDto {
    pub total_active: i64,
    pub in_stock_count: i64,
    pub verified_shop_count: i64,
    pub under_500_count: i64,
    pub mid_500_2000_count: i64,
    pub over_2000_count: i64,
    pub categories: Vec<CategoryFacetDto>,
}

pub async fn get_product_facets(
    State(state): State<AppState>,
) -> Result<Json<ProductFacetsDto>, AppError> {
    const FACETS_CACHE_KEY: &str = "catalog:facets:v1";
    if let Some(redis) = &state.redis
        && let Some(cached) = redis.get_json::<ProductFacetsDto>(FACETS_CACHE_KEY).await
    {
        state.metrics.inc_cache_hit();
        return Ok(Json(cached));
    }

    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (
        total_active,
        in_stock_count,
        verified_shop_count,
        under_500_count,
        mid_500_2000_count,
        over_2000_count,
    ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE p.stock > 0)::BIGINT,
            COUNT(*) FILTER (WHERE s.is_verified = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE p.price_cents < 50000)::BIGINT,
            COUNT(*) FILTER (WHERE p.price_cents >= 50000 AND p.price_cents <= 200000)::BIGINT,
            COUNT(*) FILTER (WHERE p.price_cents > 200000)::BIGINT
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let categories = sqlx::query_as::<_, CategoryFacetDto>(
        r#"
        SELECT c.id, c.name, COUNT(p.id)::BIGINT AS count
        FROM categories c
        LEFT JOIN products p ON p.category_id = c.id AND p.is_active = TRUE
        GROUP BY c.id, c.name
        ORDER BY count DESC, c.name ASC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let dto = ProductFacetsDto {
        total_active,
        in_stock_count,
        verified_shop_count,
        under_500_count,
        mid_500_2000_count,
        over_2000_count,
        categories,
    };

    if let Some(redis) = &state.redis {
        redis.set_json_ex(FACETS_CACHE_KEY, &dto, 30).await;
    }

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductPriceTierDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub min_qty: i32,
    pub unit_price_cents: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPriceTierRequest {
    pub min_qty: i32,
    pub unit_price_cents: i64,
}

pub async fn list_price_tiers(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductPriceTierDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductPriceTierDto>(
        "SELECT id, product_id, min_qty, unit_price_cents, created_at FROM product_price_tiers WHERE product_id = $1 ORDER BY min_qty ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_price_tier(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertPriceTierRequest>,
) -> Result<(StatusCode, Json<ProductPriceTierDto>), AppError> {
    auth.require_seller_or_admin()?;
    if payload.min_qty < 2 || payload.unit_price_cents < 0 {
        return Err(AppError::BadRequest(
            "min_qty must be >= 2 and unit_price_cents >= 0".to_string(),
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

    let dto = sqlx::query_as::<_, ProductPriceTierDto>(
        r#"
        INSERT INTO product_price_tiers (id, product_id, min_qty, unit_price_cents)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (product_id, min_qty)
        DO UPDATE SET unit_price_cents = EXCLUDED.unit_price_cents
        RETURNING id, product_id, min_qty, unit_price_cents, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(payload.min_qty)
    .bind(payload.unit_price_cents)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkProductPatchItem {
    pub product_id: Uuid,
    pub price_cents: Option<i64>,
    pub stock: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkUpdateProductsRequest {
    pub items: Vec<BulkProductPatchItem>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BulkUpdateProductsResponse {
    pub updated: usize,
    pub skipped: usize,
}

pub async fn bulk_update_products(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BulkUpdateProductsRequest>,
) -> Result<Json<BulkUpdateProductsResponse>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.items.is_empty() || payload.items.len() > 100 {
        return Err(AppError::BadRequest(
            "items must contain between 1 and 100 products".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let mut updated = 0usize;
    let mut skipped = 0usize;

    for item in &payload.items {
        let row: Option<(Uuid, i32, String)> = sqlx::query_as(
            "SELECT s.owner_id, p.stock, p.title FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1 FOR UPDATE OF p",
        )
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await?;

        let Some((owner_id, old_stock, title)) = row else {
            skipped += 1;
            continue;
        };
        if owner_id != auth.user_id && auth.role != "admin" {
            skipped += 1;
            continue;
        }

        sqlx::query(
            r#"
            UPDATE products
            SET price_cents = COALESCE($2, price_cents),
                stock = COALESCE($3, stock),
                is_active = COALESCE($4, is_active),
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(item.product_id)
        .bind(item.price_cents)
        .bind(item.stock)
        .bind(item.is_active)
        .execute(&mut *tx)
        .await?;

        if let Some(new_stock) = item.stock
            && new_stock != old_stock
        {
            sqlx::query(
                "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, 'bulk_update')",
            )
            .bind(Uuid::now_v7())
            .bind(item.product_id)
            .bind(new_stock - old_stock)
            .execute(&mut *tx)
            .await?;

            if old_stock <= 0 && new_stock > 0 {
                let waiting: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT user_id FROM stock_subscriptions WHERE product_id = $1 AND notified_at IS NULL FOR UPDATE",
                )
                .bind(item.product_id)
                .fetch_all(&mut *tx)
                .await?;
                for buyer_id in waiting {
                    sqlx::query(
                        "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'stock_alert')",
                    )
                    .bind(Uuid::now_v7())
                    .bind(buyer_id)
                    .bind(format!("Back in Stock: {title}"))
                    .bind(format!("{title} is back in stock ({new_stock} units)."))
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query(
                        "UPDATE stock_subscriptions SET notified_at = NOW() WHERE user_id = $1 AND product_id = $2",
                    )
                    .bind(buyer_id)
                    .bind(item.product_id)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }
        updated += 1;
    }

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix(CATALOG_CACHE_KEY).await;
    }

    crate::modules::commerce::record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "products.bulk_updated",
        "product",
        None,
        serde_json::json!({ "updated": updated, "skipped": skipped }),
        None,
    )
    .await;

    Ok(Json(BulkUpdateProductsResponse { updated, skipped }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PriceAlertRequest {
    pub target_price_cents: i64,
}

pub async fn subscribe_price_alert(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<PriceAlertRequest>,
) -> Result<StatusCode, AppError> {
    if payload.target_price_cents <= 0 {
        return Err(AppError::BadRequest(
            "target_price_cents must be > 0".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let exists: Option<Uuid> = sqlx::query_scalar("SELECT id FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Err(AppError::NotFound("product not found".to_string()));
    }

    sqlx::query(
        r#"
        INSERT INTO price_alerts (user_id, product_id, target_price_cents, notified_at)
        VALUES ($1, $2, $3, NULL)
        ON CONFLICT (user_id, product_id)
        DO UPDATE SET target_price_cents = EXCLUDED.target_price_cents, notified_at = NULL
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .bind(payload.target_price_cents)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Redis-cached (60s) trending products ranked by recent 7-day sales & funnel engagement.
pub async fn list_trending_products(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProductSummaryDto>>, AppError> {
    const TRENDING_KEY: &str = "catalog:trending:v1";
    if let Some(redis) = &state.redis
        && let Some(cached) = redis.get_json::<Vec<ProductSummaryDto>>(TRENDING_KEY).await
    {
        state.metrics.inc_cache_hit();
        return Ok(Json(cached));
    }

    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM products p
        LEFT JOIN (
            SELECT oi.product_id, SUM(oi.quantity)::BIGINT * 5 AS sales_score
            FROM order_items oi
            JOIN orders o ON o.id = oi.order_id
            WHERE o.created_at >= NOW() - INTERVAL '7 days'
              AND o.status NOT IN ('cancelled', 'refunded')
            GROUP BY oi.product_id
        ) s ON s.product_id = p.id
        LEFT JOIN (
            SELECT product_id, COUNT(*)::BIGINT AS eng_score
            FROM analytics_events
            WHERE created_at >= NOW() - INTERVAL '7 days' AND product_id IS NOT NULL
            GROUP BY product_id
        ) a ON a.product_id = p.id
        WHERE p.is_active = TRUE AND p.stock > 0
        ORDER BY (COALESCE(s.sales_score, 0) + COALESCE(a.eng_score, 0)) DESC, p.created_at DESC
        LIMIT 8
        "#,
    )
    .fetch_all(&pool)
    .await?;

    if let Some(redis) = &state.redis {
        redis.set_json_ex(TRENDING_KEY, &rows, 60).await;
    }

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BuyerCollectionDto {
    pub id: Uuid,
    pub name: String,
    pub item_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCollectionRequest {
    pub name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddCollectionItemRequest {
    pub product_id: Uuid,
}

pub async fn list_my_collections(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<BuyerCollectionDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BuyerCollectionDto>(
        r#"
        SELECT c.id, c.name, COUNT(ci.product_id)::BIGINT AS item_count, c.created_at
        FROM buyer_collections c
        LEFT JOIN buyer_collection_items ci ON ci.collection_id = c.id
        WHERE c.user_id = $1
        GROUP BY c.id, c.name, c.created_at
        ORDER BY c.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCollectionRequest>,
) -> Result<(StatusCode, Json<BuyerCollectionDto>), AppError> {
    let name = payload.name.trim().to_string();
    if name.len() < 2 || name.len() > 80 {
        return Err(AppError::BadRequest(
            "collection name must be 2..80 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO buyer_collections (id, user_id, name) VALUES ($1, $2, $3) RETURNING created_at",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&name)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(BuyerCollectionDto {
            id,
            name,
            item_count: 0,
            created_at,
        }),
    ))
}

pub async fn delete_collection(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(collection_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM buyer_collections WHERE id = $1 AND user_id = $2")
        .bind(collection_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_collection_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(collection_id): Path<Uuid>,
    Json(payload): Json<AddCollectionItemRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM buyer_collections WHERE id = $1")
            .bind(collection_id)
            .fetch_optional(pool)
            .await?;
    if owner != Some(auth.user_id) {
        return Err(AppError::NotFound("collection not found".to_string()));
    }

    sqlx::query(
        "INSERT INTO buyer_collection_items (collection_id, product_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(collection_id)
    .bind(payload.product_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/notify-stock",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 204, description = "Subscribed to back-in-stock alert"))
)]
pub async fn subscribe_back_in_stock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let prod: Option<(String, i32)> =
        sqlx::query_as("SELECT title, stock FROM products WHERE id = $1")
            .bind(product_id)
            .fetch_optional(pool)
            .await?;
    let (title, stock) = prod.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO stock_subscriptions (user_id, product_id, notified_at)
        VALUES ($1, $2, NULL)
        ON CONFLICT (user_id, product_id) DO UPDATE SET notified_at = NULL
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .execute(pool)
    .await?;

    if stock > 0 {
        let mut tx = pool.begin().await?;
        let ev = serde_json::json!({
            "product_id": product_id,
            "buyer_id": auth.user_id,
            "notification_title": format!("Back in Stock: {title}"),
            "notification_body": format!("{title} is currently available ({stock} units).")
        });
        let _ = enqueue_event(
            &mut tx,
            "product",
            product_id,
            &state.config.kafka_topic_orders,
            "BackInStockAlert",
            &ev,
        )
        .await;
        sqlx::query(
            "UPDATE stock_subscriptions SET notified_at = NOW() WHERE user_id = $1 AND product_id = $2",
        )
        .bind(auth.user_id)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BundleItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub price_cents: i64,
    pub quantity: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductBundleDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub title: String,
    pub description: String,
    pub discount_percent: i32,
    pub original_total_cents: i64,
    pub bundle_price_cents: i64,
    pub items: Vec<BundleItemDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBundleItemInput {
    pub product_id: Uuid,
    #[serde(default = "default_bundle_qty")]
    pub quantity: i32,
}

pub(super) fn default_bundle_qty() -> i32 {
    1
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBundleRequest {
    pub shop_id: Uuid,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub discount_percent: i32,
    pub items: Vec<CreateBundleItemInput>,
}

pub async fn list_bundles(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProductBundleDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let bundles: Vec<(Uuid, Uuid, String, String, i32)> = sqlx::query_as(
        "SELECT id, shop_id, title, description, discount_percent FROM product_bundles WHERE is_active = TRUE ORDER BY created_at DESC LIMIT 20",
    )
    .fetch_all(&pool)
    .await?;

    let mut out = Vec::with_capacity(bundles.len());
    for (id, shop_id, title, description, discount_percent) in bundles {
        let items = sqlx::query_as::<_, BundleItemDto>(
            r#"
            SELECT bi.product_id, p.title, p.price_cents, bi.quantity
            FROM bundle_items bi
            JOIN products p ON p.id = bi.product_id
            WHERE bi.bundle_id = $1
            "#,
        )
        .bind(id)
        .fetch_all(&pool)
        .await?;
        let original_total_cents: i64 = items
            .iter()
            .map(|i| i.price_cents * i64::from(i.quantity))
            .sum();
        let bundle_price_cents =
            original_total_cents - (original_total_cents * i64::from(discount_percent) / 100);
        out.push(ProductBundleDto {
            id,
            shop_id,
            title,
            description,
            discount_percent,
            original_total_cents,
            bundle_price_cents,
            items,
        });
    }

    Ok(Json(out))
}

pub async fn create_bundle(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateBundleRequest>,
) -> Result<(StatusCode, Json<ProductBundleDto>), AppError> {
    auth.require_seller_or_admin()?;
    if payload.items.len() < 2 {
        return Err(AppError::BadRequest(
            "a bundle must include at least 2 products".to_string(),
        ));
    }
    if !(1..=80).contains(&payload.discount_percent) {
        return Err(AppError::BadRequest(
            "discount_percent must be between 1 and 80".to_string(),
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

    let bundle_id = Uuid::now_v7();
    let title = payload.title.trim().to_string();
    let description = payload.description.trim().to_string();

    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO product_bundles (id, shop_id, title, description, discount_percent) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(bundle_id)
    .bind(payload.shop_id)
    .bind(&title)
    .bind(&description)
    .bind(payload.discount_percent)
    .execute(&mut *tx)
    .await?;

    for item in &payload.items {
        sqlx::query(
            "INSERT INTO bundle_items (bundle_id, product_id, quantity) VALUES ($1, $2, $3) ON CONFLICT (bundle_id, product_id) DO UPDATE SET quantity = EXCLUDED.quantity",
        )
        .bind(bundle_id)
        .bind(item.product_id)
        .bind(item.quantity.max(1))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    let items = sqlx::query_as::<_, BundleItemDto>(
        "SELECT bi.product_id, p.title, p.price_cents, bi.quantity FROM bundle_items bi JOIN products p ON p.id = bi.product_id WHERE bi.bundle_id = $1",
    )
    .bind(bundle_id)
    .fetch_all(pool)
    .await?;
    let original_total_cents: i64 = items
        .iter()
        .map(|i| i.price_cents * i64::from(i.quantity))
        .sum();
    let bundle_price_cents =
        original_total_cents - (original_total_cents * i64::from(payload.discount_percent) / 100);

    Ok((
        StatusCode::CREATED,
        Json(ProductBundleDto {
            id: bundle_id,
            shop_id: payload.shop_id,
            title,
            description,
            discount_percent: payload.discount_percent,
            original_total_cents,
            bundle_price_cents,
            items,
        }),
    ))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AddBundleToCartResponse {
    pub bundle_id: Uuid,
    pub added_items: usize,
}

