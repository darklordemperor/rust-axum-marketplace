use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, infra::outbox::enqueue_event, state::AppState};

const CATALOG_CACHE_KEY: &str = "catalog:products:default";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/categories", get(list_categories))
        .route("/api/v1/categories/subscribed", get(list_subscribed_categories))
        .route(
            "/api/v1/categories/{id}/subscribe",
            post(subscribe_category).delete(unsubscribe_category),
        )
        .route("/api/v1/products", get(list_products).post(create_product))
        .route("/api/v1/products/suggest", get(suggest_products))
        .route("/api/v1/products/facets", get(get_product_facets))
        .route("/api/v1/products/trending", get(list_trending_products))
        .route(
            "/api/v1/products/{id}/price-tiers",
            get(list_price_tiers).post(upsert_price_tier),
        )
        .route("/api/v1/seller/products/bulk", patch(bulk_update_products))
        .route(
            "/api/v1/seller/inventory/alerts",
            get(list_seller_inventory_alerts),
        )
        .route(
            "/api/v1/products/{id}",
            get(get_product)
                .patch(update_product)
                .delete(delete_product),
        )
        .route(
            "/api/v1/products/{id}/variants",
            get(list_product_variants).post(create_product_variant),
        )
        .route(
            "/api/v1/products/{id}/images",
            get(list_product_images).post(add_product_image),
        )
        .route(
            "/api/v1/products/{id}/images/{image_id}",
            delete(delete_product_image),
        )
        .route("/api/v1/products/{id}/related", get(list_related_products))
        .route("/api/v1/products/{id}/also-viewed", get(list_also_viewed_products))
        .route(
            "/api/v1/products/{id}/questions",
            get(list_product_questions).post(ask_product_question),
        )
        .route(
            "/api/v1/products/{id}/questions/{question_id}",
            delete(delete_product_question),
        )
        .route(
            "/api/v1/products/{id}/questions/{question_id}/upvote",
            post(upvote_product_question),
        )
        .route("/api/v1/products/{id}/care-guide", get(get_product_care_guide))
        .route(
            "/api/v1/seller/products/{id}/care-guide",
            axum::routing::put(upsert_product_care_guide),
        )
        .route(
            "/api/v1/products/{id}/notes",
            get(get_product_note)
                .post(upsert_product_note)
                .delete(delete_product_note),
        )
        .route("/api/v1/products/{id}/restock-eta", get(get_product_restock_eta))
        .route(
            "/api/v1/seller/products/{id}/restock-eta",
            get(get_product_restock_eta).put(upsert_product_restock_eta),
        )
        .route("/api/v1/seller/questions", get(list_seller_questions))
        .route(
            "/api/v1/seller/questions/{id}/answer",
            post(answer_product_question),
        )
        .route(
            "/api/v1/seller/products/export.csv",
            get(export_seller_products_csv),
        )
        .route(
            "/api/v1/products/{id}/notify-stock",
            get(get_restock_alert_status)
                .post(subscribe_back_in_stock)
                .delete(unsubscribe_back_in_stock),
        )
        .route(
            "/api/v1/seller/products/{id}/threshold",
            patch(update_product_low_stock_threshold),
        )
        .route(
            "/api/v1/seller/products/{id}/archive",
            post(archive_product),
        )
        .route(
            "/api/v1/seller/products/{id}/restore",
            post(restore_product),
        )
        .route(
            "/api/v1/seller/products/archived",
            get(list_archived_products),
        )
        .route("/api/v1/products/{id}/seo", get(get_product_seo))
        .route("/api/v1/products/{id}/availability", get(get_product_availability))
        .route("/api/v1/seller/products/{id}/seo", patch(update_product_seo))
        .route(
            "/api/v1/seller/inventory/low-stock",
            get(list_seller_low_stock_products),
        )
        .route(
            "/api/v1/seller/inventory/reserved-stock",
            get(list_seller_reserved_stock),
        )
        .route(
            "/api/v1/comparisons",
            get(list_saved_comparisons).post(create_saved_comparison),
        )
        .route("/api/v1/comparisons/{id}", delete(delete_saved_comparison))
        .route(
            "/api/v1/products/{id}/price-alert",
            post(subscribe_price_alert),
        )
        .route("/api/v1/seller/stock-movements", get(list_stock_movements))
        .route("/api/v1/wishlist", get(list_wishlist))
        .route("/api/v1/wishlist/add-all-to-cart", post(move_wishlist_to_cart))
        .route(
            "/api/v1/wishlist/{product_id}",
            post(add_to_wishlist).delete(remove_from_wishlist),
        )
        .route(
            "/api/v1/collections",
            get(list_my_collections).post(create_collection),
        )
        .route("/api/v1/collections/{id}", delete(delete_collection))
        .route("/api/v1/collections/{id}/items", post(add_collection_item))
        .route("/api/v1/bundles", get(list_bundles).post(create_bundle))
        .route("/api/v1/bundles/{id}/add-to-cart", post(add_bundle_to_cart))
        .route("/api/v1/products/recently-viewed", get(list_recently_viewed))
        .route("/api/v1/products/compare", get(compare_products))
        .route("/api/v1/products/{id}/view", post(record_product_view))
        .route(
            "/api/v1/seller/products/{id}/feature",
            patch(toggle_product_featured),
        )
        .route(
            "/api/v1/seller/products/{id}/tags",
            axum::routing::put(set_product_tags),
        )
        .route(
            "/api/v1/seller/products/{id}/adjust-stock",
            post(adjust_product_stock),
        )
        .route(
            "/api/v1/seller/products/{id}/preorder",
            patch(set_product_preorder),
        )
        .route(
            "/api/v1/products/{id}/price-history",
            get(list_product_price_history),
        )
        .route("/api/v1/products/{id}/specs", get(list_product_specs))
        .route(
            "/api/v1/seller/products/{id}/specs",
            axum::routing::put(upsert_product_specs),
        )
        .route("/api/v1/products/{id}/size-guide", get(get_product_size_guide))
        .route(
            "/api/v1/seller/products/{id}/size-guide",
            axum::routing::put(upsert_product_size_guide),
        )
        .route(
            "/api/v1/saved-searches",
            get(list_saved_searches).post(create_saved_search),
        )
        .route("/api/v1/saved-searches/{id}", delete(delete_saved_search))
        .route("/api/v1/tags/popular", get(list_popular_tags))
        // Batch 42: Product Highlights, Box Contents, Compliance, Brands, Order Limits, Listing Issues & Health Score
        .route("/api/v1/brands", get(list_brands))
        .route("/api/v1/products/{id}/highlights", get(list_product_highlights))
        .route(
            "/api/v1/seller/products/{id}/highlights",
            axum::routing::put(upsert_product_highlights),
        )
        .route("/api/v1/products/{id}/box-contents", get(list_product_box_contents))
        .route(
            "/api/v1/seller/products/{id}/box-contents",
            axum::routing::put(upsert_product_box_contents),
        )
        .route("/api/v1/products/{id}/compliance", get(get_product_compliance))
        .route(
            "/api/v1/seller/products/{id}/compliance",
            patch(update_product_compliance),
        )
        .route(
            "/api/v1/seller/products/{id}/order-limits",
            patch(update_product_order_limits),
        )
        .route(
            "/api/v1/products/{id}/report-listing",
            post(report_product_listing_issue),
        )
        .route("/api/v1/seller/listing-issues", get(list_seller_listing_issues))
        .route(
            "/api/v1/seller/analytics/product-health",
            get(get_seller_product_health),
        )
        // Batch 43: Compatible Accessories, Dimensions, Duplicate SKU, Batch Restock & Catalog Coverage
        .route("/api/v1/products/{id}/accessories", get(list_product_accessories))
        .route(
            "/api/v1/seller/products/{id}/accessories",
            axum::routing::put(upsert_product_accessories),
        )
        .route("/api/v1/products/{id}/dimensions", get(get_product_dimensions))
        .route(
            "/api/v1/seller/products/{id}/dimensions",
            patch(update_product_dimensions),
        )
        .route(
            "/api/v1/seller/products/{id}/duplicate",
            post(duplicate_product_sku),
        )
        .route(
            "/api/v1/seller/inventory/restock-batch",
            post(batch_restock_inventory),
        )
        .route(
            "/api/v1/seller/analytics/catalog-coverage",
            get(get_seller_catalog_coverage),
        )
        // Batch 44: Shipping & Handling Attributes + Product Safety Notice
        .route(
            "/api/v1/products/{id}/shipping-attributes",
            get(get_product_shipping_attributes),
        )
        .route(
            "/api/v1/seller/products/{id}/shipping-attributes",
            patch(update_product_shipping_attributes),
        )
        .route(
            "/api/v1/products/{id}/safety-notice",
            get(get_product_safety_notice),
        )
        .route(
            "/api/v1/admin/products/{id}/safety-notice",
            axum::routing::put(upsert_product_safety_notice),
        )
        // Batch 45: Product Documents & Certifications
        .route(
            "/api/v1/products/{id}/documents",
            get(list_product_documents),
        )
        .route(
            "/api/v1/seller/products/{id}/documents",
            post(add_product_document),
        )
        .route(
            "/api/v1/seller/products/{id}/documents/{doc_id}",
            delete(delete_product_document),
        )
        .route(
            "/api/v1/products/{id}/certifications",
            get(list_product_certifications),
        )
        .route(
            "/api/v1/seller/products/{id}/certifications",
            axum::routing::put(upsert_product_certifications),
        )
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryDto {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ProductListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub cursor: Option<Uuid>,
    pub q: Option<String>,
    pub shop_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub min_price: Option<i64>,
    pub max_price: Option<i64>,
    pub in_stock: Option<bool>,
    pub featured: Option<bool>,
    pub preorder: Option<bool>,
    pub tag: Option<String>,
    pub brand: Option<String>,
    pub min_warranty_months: Option<i32>,
    pub has_highlights: Option<bool>,
    pub min_stock: Option<i32>,
    pub exclude_fragile: Option<bool>,
    pub has_certifications: Option<bool>,
    pub has_documents: Option<bool>,
    pub sort: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductSummaryDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub category_id: Option<Uuid>,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub image_url: Option<String>,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProductListResponse {
    pub items: Vec<ProductSummaryDto>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
    pub cached: bool,
    pub next_cursor: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateProductRequest {
    pub shop_id: Uuid,
    pub category_id: Option<Uuid>,
    pub title: String,
    pub slug: String,
    #[serde(default)]
    pub description: String,
    pub image_url: Option<String>,
    pub price_cents: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    pub stock: i32,
}

fn default_currency() -> String {
    "THB".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub image_url: Option<String>,
    pub price_cents: Option<i64>,
    pub stock: Option<i32>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductVariantDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub label: String,
    pub price_cents: i64,
    pub stock: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateVariantRequest {
    pub sku: String,
    pub label: String,
    pub price_cents: i64,
    pub stock: i32,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductImageDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub url: String,
    pub alt_text: String,
    pub position: i32,
    pub is_primary: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateProductImageRequest {
    pub url: String,
    #[serde(default)]
    pub alt_text: String,
    pub position: Option<i32>,
    #[serde(default)]
    pub is_primary: bool,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductQuestionDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub question: String,
    pub answer: Option<String>,
    pub answered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AskQuestionRequest {
    pub question: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AnswerQuestionRequest {
    pub answer: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct StockMovementDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub variant_id: Option<Uuid>,
    pub delta: i32,
    pub reason: String,
    pub reference_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

fn compute_weak_etag(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let hex: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("W/\"{hex}\"")
}

#[utoipa::path(
    get,
    path = "/api/v1/categories",
    tag = "Catalog",
    responses((status = 200, description = "Product categories (supports ETag / 304)", body = [CategoryDto]))
)]
pub async fn list_categories(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let cats =
        sqlx::query_as::<_, CategoryDto>("SELECT id, name, slug FROM categories ORDER BY name ASC")
            .fetch_all(&pool)
            .await?;

    let body_bytes =
        serde_json::to_vec(&cats).map_err(|e| AppError::Internal(e.to_string()))?;
    let etag = compute_weak_etag(&body_bytes);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == etag)
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [(
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("")),
            )],
        )
            .into_response());
    }

    Ok((
        StatusCode::OK,
        [
            (
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("")),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=30"),
            ),
        ],
        Json(cats),
    )
        .into_response())
}

#[utoipa::path(
    get,
    path = "/api/v1/products",
    tag = "Catalog",
    params(ProductListQuery),
    responses((status = 200, description = "Paginated active products with FTS and price range", body = ProductListResponse))
)]
pub async fn list_products(
    State(state): State<AppState>,
    Query(query): Query<ProductListQuery>,
) -> Result<Response, AppError> {
    let read_pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;
    let pool = &read_pool;

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let raw_q = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let ilike_q = raw_q.as_ref().map(|s| format!("%{s}%"));
    let sort = query.sort.as_deref().unwrap_or("newest");

    let in_stock_only = query.in_stock.unwrap_or(false);
    let featured_only = query.featured.unwrap_or(false);
    let preorder_only = query.preorder.unwrap_or(false);
    let clean_tag = query
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase());
    let clean_brand = query
        .brand
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase());
    let has_highlights_only = query.has_highlights.unwrap_or(false);
    let exclude_fragile_only = query.exclude_fragile.unwrap_or(false);
    let has_certs_only = query.has_certifications.unwrap_or(false);
    let has_docs_only = query.has_documents.unwrap_or(false);
    let is_default_query = page == 1
        && page_size == 20
        && query.cursor.is_none()
        && raw_q.is_none()
        && query.shop_id.is_none()
        && query.category_id.is_none()
        && query.min_price.is_none()
        && query.max_price.is_none()
        && !in_stock_only
        && !featured_only
        && !preorder_only
        && clean_tag.is_none()
        && clean_brand.is_none()
        && query.min_warranty_months.is_none()
        && !has_highlights_only
        && query.min_stock.is_none()
        && !exclude_fragile_only
        && !has_certs_only
        && !has_docs_only
        && sort == "newest";

    if is_default_query {
        if let Some(redis) = &state.redis {
            if let Some(mut cached) = redis
                .get_json::<ProductListResponse>(CATALOG_CACHE_KEY)
                .await
            {
                state.metrics.inc_cache_hit();
                cached.cached = true;
                let next_cur = cached.next_cursor;
                let mut response = Json(cached).into_response();
                if let Some(cur) = next_cur
                    && let Ok(val) = HeaderValue::from_str(&cur.to_string())
                {
                    response
                        .headers_mut()
                        .insert(axum::http::HeaderName::from_static("x-next-cursor"), val);
                }
                return Ok(response);
            }
            state.metrics.inc_cache_miss();
        }

        // Batch 9: Singleflight coalescing prevents cache stampede on hot default catalog page
        let pool_sf = pool.clone();
        let redis_sf = state.redis.clone();
        let (json_str, coalesced) = state
            .metrics
            .catalog_sf
            .run(CATALOG_CACHE_KEY, || async move {
                let mut items = sqlx::query_as::<_, ProductSummaryDto>(
                    r#"
                    SELECT id, shop_id, category_id, title, slug, description, image_url, price_cents,
                           TRIM(currency) AS currency, stock, is_active, created_at
                    FROM products
                    WHERE is_active = TRUE
                    ORDER BY id DESC
                    LIMIT 21 OFFSET 0
                    "#,
                )
                .fetch_all(&pool_sf)
                .await
                .map_err(|e| e.to_string())?;

                let next_cursor = if items.len() > 20 {
                    items.truncate(20);
                    items.last().map(|p| p.id)
                } else {
                    None
                };

                let total: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM products WHERE is_active = TRUE")
                        .fetch_one(&pool_sf)
                        .await
                        .map_err(|e| e.to_string())?;

                let resp = ProductListResponse {
                    items,
                    page: 1,
                    page_size: 20,
                    total,
                    cached: false,
                    next_cursor,
                };
                if let Some(redis) = &redis_sf {
                    redis.set_json_ex(CATALOG_CACHE_KEY, &resp, 30).await;
                }
                serde_json::to_string(&resp).map_err(|e| e.to_string())
            })
            .await
            .map_err(AppError::Internal)?;

        if coalesced {
            state.metrics.inc_cache_coalesced();
        }
        let mut resp: ProductListResponse =
            serde_json::from_str(&json_str).map_err(|e| AppError::Internal(e.to_string()))?;
        if coalesced {
            resp.cached = true;
        }
        let next_cur = resp.next_cursor;
        let mut response = Json(resp).into_response();
        if let Some(cur) = next_cur
            && let Ok(val) = HeaderValue::from_str(&cur.to_string())
        {
            response
                .headers_mut()
                .insert(axum::http::HeaderName::from_static("x-next-cursor"), val);
        }
        return Ok(response);
    }

    let order_clause = match sort {
        "price_asc" => "price_cents ASC, id DESC",
        "price_desc" => "price_cents DESC, id DESC",
        _ => "id DESC",
    };

    let sql = format!(
        r#"
        SELECT id, shop_id, category_id, title, slug, description, image_url, price_cents,
               TRIM(currency) AS currency, stock, is_active, created_at
        FROM products
        WHERE is_active = TRUE
          AND (
              $1::text IS NULL
              OR search_vector @@ websearch_to_tsquery('english', $1)
              OR title ILIKE $2
          )
          AND ($3::uuid IS NULL OR shop_id = $3)
          AND ($4::uuid IS NULL OR category_id = $4)
          AND ($5::bigint IS NULL OR price_cents >= $5)
          AND ($6::bigint IS NULL OR price_cents <= $6)
          AND ($7::uuid IS NULL OR id < $7)
          AND ($8::bool IS NOT TRUE OR stock > 0)
          AND ($9::bool IS NOT TRUE OR is_featured = TRUE)
          AND ($10::text IS NULL OR EXISTS (SELECT 1 FROM product_tags pt WHERE pt.product_id = products.id AND pt.tag = $10))
          AND ($11::bool IS NOT TRUE OR is_preorder = TRUE)
          AND ($12::text IS NULL OR LOWER(brand_name) = $12)
          AND ($13::int IS NULL OR warranty_months >= $13)
          AND ($14::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = products.id))
          AND ($15::int IS NULL OR stock >= $15)
          AND ($16::bool IS NOT TRUE OR is_fragile = FALSE)
          AND ($17::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_certifications pc WHERE pc.product_id = products.id))
          AND ($18::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_documents pd WHERE pd.product_id = products.id))
        ORDER BY {order_clause}
        LIMIT $19 OFFSET $20
        "#
    );

    let effective_offset = if query.cursor.is_some() { 0 } else { offset };
    let mut items = sqlx::query_as::<_, ProductSummaryDto>(&sql)
        .bind(&raw_q)
        .bind(&ilike_q)
        .bind(query.shop_id)
        .bind(query.category_id)
        .bind(query.min_price)
        .bind(query.max_price)
        .bind(query.cursor)
        .bind(in_stock_only)
        .bind(featured_only)
        .bind(&clean_tag)
        .bind(preorder_only)
        .bind(&clean_brand)
        .bind(query.min_warranty_months)
        .bind(has_highlights_only)
        .bind(query.min_stock)
        .bind(exclude_fragile_only)
        .bind(has_certs_only)
        .bind(has_docs_only)
        .bind(page_size + 1)
        .bind(effective_offset)
        .fetch_all(pool)
        .await?;

    let next_cursor = if items.len() as i64 > page_size {
        items.truncate(page_size as usize);
        items.last().map(|p| p.id)
    } else {
        None
    };

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM products
        WHERE is_active = TRUE
          AND (
              $1::text IS NULL
              OR search_vector @@ websearch_to_tsquery('english', $1)
              OR title ILIKE $2
          )
          AND ($3::uuid IS NULL OR shop_id = $3)
          AND ($4::uuid IS NULL OR category_id = $4)
          AND ($5::bigint IS NULL OR price_cents >= $5)
          AND ($6::bigint IS NULL OR price_cents <= $6)
          AND ($7::bool IS NOT TRUE OR stock > 0)
          AND ($8::bool IS NOT TRUE OR is_featured = TRUE)
          AND ($9::text IS NULL OR EXISTS (SELECT 1 FROM product_tags pt WHERE pt.product_id = products.id AND pt.tag = $9))
          AND ($10::bool IS NOT TRUE OR is_preorder = TRUE)
          AND ($11::text IS NULL OR LOWER(brand_name) = $11)
          AND ($12::int IS NULL OR warranty_months >= $12)
          AND ($13::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = products.id))
          AND ($14::int IS NULL OR stock >= $14)
          AND ($15::bool IS NOT TRUE OR is_fragile = FALSE)
          AND ($16::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_certifications pc WHERE pc.product_id = products.id))
          AND ($17::bool IS NOT TRUE OR EXISTS (SELECT 1 FROM product_documents pd WHERE pd.product_id = products.id))
        "#,
    )
    .bind(&raw_q)
    .bind(&ilike_q)
    .bind(query.shop_id)
    .bind(query.category_id)
    .bind(query.min_price)
    .bind(query.max_price)
    .bind(in_stock_only)
    .bind(featured_only)
    .bind(&clean_tag)
    .bind(preorder_only)
    .bind(&clean_brand)
    .bind(query.min_warranty_months)
    .bind(has_highlights_only)
    .bind(query.min_stock)
    .bind(exclude_fragile_only)
    .bind(has_certs_only)
    .bind(has_docs_only)
    .fetch_one(pool)
    .await?;

    if let Some(q_logged) = raw_q.clone()
        && let Some(write_pool) = state.db.clone()
    {
        let cnt = total.min(i32::MAX as i64) as i32;
        tokio::spawn(async move {
            let _ = sqlx::query(
                "INSERT INTO search_logs (id, query, result_count) VALUES ($1, $2, $3)",
            )
            .bind(Uuid::now_v7())
            .bind(q_logged.to_lowercase())
            .bind(cnt)
            .execute(&write_pool)
            .await;
        });
    }

    let resp = ProductListResponse {
        items,
        page,
        page_size,
        total,
        cached: false,
        next_cursor,
    };

    if is_default_query && let Some(redis) = &state.redis {
        redis.set_json_ex(CATALOG_CACHE_KEY, &resp, 15).await;
    }

    let mut response = Json(resp).into_response();
    if let Some(cur) = next_cursor
        && let Ok(val) = HeaderValue::from_str(&cur.to_string())
    {
        response
            .headers_mut()
            .insert(axum::http::HeaderName::from_static("x-next-cursor"), val);
    }
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Product detail (supports ETag / 304)", body = ProductSummaryDto))
)]
pub async fn get_product(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let product = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT id, shop_id, category_id, title, slug, description, image_url, price_cents,
               TRIM(currency) AS currency, stock, is_active, created_at
        FROM products
        WHERE id = $1 AND is_active = TRUE
        "#,
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("product {id} not found")))?;

    let body_bytes =
        serde_json::to_vec(&product).map_err(|e| AppError::Internal(e.to_string()))?;
    let etag = compute_weak_etag(&body_bytes);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim() == etag)
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [(
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("")),
            )],
        )
            .into_response());
    }

    Ok((
        StatusCode::OK,
        [
            (
                header::ETAG,
                HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static("")),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=15"),
            ),
        ],
        Json(product),
    )
        .into_response())
}

#[utoipa::path(
    post,
    path = "/api/v1/products",
    tag = "Catalog",
    request_body = CreateProductRequest,
    responses((status = 201, description = "Product created", body = ProductSummaryDto))
)]
pub async fn create_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateProductRequest>,
) -> Result<(StatusCode, Json<ProductSummaryDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner_id: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(payload.shop_id)
        .fetch_optional(pool)
        .await?;

    match owner_id {
        None => return Err(AppError::NotFound("shop not found".to_string())),
        Some(owner) if owner != auth.user_id && auth.role != "admin" => {
            return Err(AppError::Forbidden("you do not own this shop".to_string()));
        }
        _ => {}
    }

    let title = payload.title.trim().to_string();
    let slug = payload.slug.trim().to_lowercase();
    let currency = payload.currency.trim().to_uppercase();

    if title.len() < 2 {
        return Err(AppError::BadRequest(
            "title must be at least 2 characters".to_string(),
        ));
    }
    if slug.len() < 2 || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::BadRequest(
            "slug must contain only lowercase letters, numbers, and hyphens".to_string(),
        ));
    }
    if payload.price_cents < 0 || payload.stock < 0 {
        return Err(AppError::BadRequest(
            "price_cents and stock must be non-negative".to_string(),
        ));
    }

    let product_id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    let product = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        INSERT INTO products (id, shop_id, category_id, title, slug, description, image_url, price_cents, currency, stock)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id, shop_id, category_id, title, slug, description, image_url, price_cents,
                  TRIM(currency) AS currency, stock, is_active, created_at
        "#,
    )
    .bind(product_id)
    .bind(payload.shop_id)
    .bind(payload.category_id)
    .bind(&title)
    .bind(&slug)
    .bind(payload.description.trim())
    .bind(payload.image_url.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(payload.price_cents)
    .bind(&currency)
    .bind(payload.stock)
    .fetch_one(&mut *tx)
    .await?;

    if payload.stock > 0 {
        sqlx::query(
            "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, 'initial_stock')",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(payload.stock)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix(CATALOG_CACHE_KEY).await;
    }

    Ok((StatusCode::CREATED, Json(product)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/products/{id}",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = UpdateProductRequest,
    responses((status = 200, description = "Product updated", body = ProductSummaryDto))
)]
pub async fn update_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateProductRequest>,
) -> Result<Json<ProductSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT s.owner_id, p.stock, p.price_cents FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    let (owner, old_stock, old_price_cents) =
        row.ok_or_else(|| AppError::NotFound(format!("product {id} not found")))?;
    if owner != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product's shop".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let updated = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        UPDATE products
        SET title = COALESCE($2, title),
            description = COALESCE($3, description),
            image_url = COALESCE($4, image_url),
            price_cents = COALESCE($5, price_cents),
            stock = COALESCE($6, stock),
            is_active = COALESCE($7, is_active),
            updated_at = NOW()
        WHERE id = $1
        RETURNING id, shop_id, category_id, title, slug, description, image_url, price_cents,
                  TRIM(currency) AS currency, stock, is_active, created_at
        "#,
    )
    .bind(id)
    .bind(payload.title.map(|s| s.trim().to_string()))
    .bind(payload.description.map(|s| s.trim().to_string()))
    .bind(payload.image_url.map(|s| s.trim().to_string()))
    .bind(payload.price_cents)
    .bind(payload.stock)
    .bind(payload.is_active)
    .fetch_one(&mut *tx)
    .await?;

    if let Some(new_stock) = payload.stock
        && new_stock != old_stock
    {
        sqlx::query(
            "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, 'seller_adjustment')",
        )
        .bind(Uuid::now_v7())
        .bind(id)
        .bind(new_stock - old_stock)
        .execute(&mut *tx)
        .await?;

        // Batch 8: Auto-alert back-in-stock subscribers when restocked from <= 0 to > 0
        if old_stock <= 0 && new_stock > 0 {
            let waiting_users: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM stock_subscriptions WHERE product_id = $1 AND notified_at IS NULL FOR UPDATE",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;

            for buyer_id in waiting_users {
                let title = format!("Back in Stock: {}", updated.title);
                let body = format!(
                    "{} is back in stock ({} units available).",
                    updated.title, new_stock
                );
                sqlx::query(
                    "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'stock_alert')",
                )
                .bind(Uuid::now_v7())
                .bind(buyer_id)
                .bind(&title)
                .bind(&body)
                .execute(&mut *tx)
                .await?;

                let ev = serde_json::json!({
                    "product_id": id,
                    "buyer_id": buyer_id,
                    "notification_title": title,
                    "notification_body": body
                });
                let _ = enqueue_event(
                    &mut tx,
                    "product",
                    id,
                    &state.config.kafka_topic_orders,
                    "BackInStockAlert",
                    &ev,
                )
                .await;

                sqlx::query(
                    "UPDATE stock_subscriptions SET notified_at = NOW() WHERE user_id = $1 AND product_id = $2",
                )
                .bind(buyer_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    // Batch 22: Record product price history whenever price changes
    if updated.price_cents != old_price_cents {
        let _ = sqlx::query(
            "INSERT INTO product_price_history (id, product_id, old_price_cents, new_price_cents) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(id)
        .bind(old_price_cents)
        .bind(updated.price_cents)
        .execute(&mut *tx)
        .await;
    }

    // Batch 13: Trigger Price-Drop Watchlist Auto-Alerts if price dropped to or below target
    if payload.price_cents.is_some() {
        let watchers: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT user_id, target_price_cents FROM price_alerts WHERE product_id = $1 AND notified_at IS NULL AND target_price_cents >= $2 FOR UPDATE",
        )
        .bind(id)
        .bind(updated.price_cents)
        .fetch_all(&mut *tx)
        .await?;

        for (buyer_id, _target) in watchers {
            let title = format!("Price Drop: {}", updated.title);
            let body = format!(
                "{} is now {:.2} {} — below your target price!",
                updated.title,
                updated.price_cents as f64 / 100.0,
                updated.currency
            );
            sqlx::query(
                "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'price_drop')",
            )
            .bind(Uuid::now_v7())
            .bind(buyer_id)
            .bind(&title)
            .bind(&body)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE price_alerts SET notified_at = NOW() WHERE user_id = $1 AND product_id = $2",
            )
            .bind(buyer_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix(CATALOG_CACHE_KEY).await;
        redis.invalidate_prefix("catalog:facets:v1").await;
    }

    Ok(Json(updated))
}

#[utoipa::path(
    delete,
    path = "/api/v1/products/{id}",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 204, description = "Product archived"))
)]
pub async fn delete_product(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    match owner_id {
        None => return Err(AppError::NotFound(format!("product {id} not found"))),
        Some(owner) if owner != auth.user_id && auth.role != "admin" => {
            return Err(AppError::Forbidden(
                "you do not own this product's shop".to_string(),
            ));
        }
        _ => {}
    }

    sqlx::query("UPDATE products SET is_active = FALSE, updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix(CATALOG_CACHE_KEY).await;
    }

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}/variants",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Product SKU variants", body = [ProductVariantDto]))
)]
pub async fn list_product_variants(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductVariantDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ProductVariantDto>(
        r#"
        SELECT id, product_id, sku, label, price_cents, stock, created_at
        FROM product_variants
        WHERE product_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/variants",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = CreateVariantRequest,
    responses((status = 201, description = "Variant created", body = ProductVariantDto))
)]
pub async fn create_product_variant(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<CreateVariantRequest>,
) -> Result<(StatusCode, Json<ProductVariantDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;

    match owner_id {
        None => return Err(AppError::NotFound("product not found".to_string())),
        Some(owner) if owner != auth.user_id && auth.role != "admin" => {
            return Err(AppError::Forbidden(
                "you do not own this product".to_string(),
            ));
        }
        _ => {}
    }

    let variant_id = Uuid::now_v7();
    let variant = sqlx::query_as::<_, ProductVariantDto>(
        r#"
        INSERT INTO product_variants (id, product_id, sku, label, price_cents, stock)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, product_id, sku, label, price_cents, stock, created_at
        "#,
    )
    .bind(variant_id)
    .bind(product_id)
    .bind(payload.sku.trim().to_uppercase())
    .bind(payload.label.trim())
    .bind(payload.price_cents)
    .bind(payload.stock)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(variant)))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/stock-movements",
    tag = "Catalog",
    responses((status = 200, description = "Append-only inventory ledger for seller shops", body = [StockMovementDto]))
)]
pub async fn list_stock_movements(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<StockMovementDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, StockMovementDto>(
        r#"
        SELECT m.id, m.product_id, p.title AS product_title, m.variant_id, m.delta, m.reason, m.reference_id, m.created_at
        FROM stock_movements m
        JOIN products p ON p.id = m.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY m.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[utoipa::path(
    get,
    path = "/api/v1/wishlist",
    tag = "Catalog",
    responses((status = 200, description = "Saved wishlist products", body = [ProductSummaryDto]))
)]
pub async fn list_wishlist(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductSummaryDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM wishlists w
        JOIN products p ON p.id = w.product_id
        WHERE w.user_id = $1 AND p.is_active = TRUE
        ORDER BY w.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[utoipa::path(
    post,
    path = "/api/v1/wishlist/{product_id}",
    tag = "Catalog",
    params(("product_id" = Uuid, Path, description = "Product ID")),
    responses((status = 204, description = "Added to wishlist"))
)]
pub async fn add_to_wishlist(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO wishlists (user_id, product_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(product_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/api/v1/wishlist/{product_id}",
    tag = "Catalog",
    params(("product_id" = Uuid, Path, description = "Product ID")),
    responses((status = 204, description = "Removed from wishlist"))
)]
pub async fn remove_from_wishlist(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM wishlists WHERE user_id = $1 AND product_id = $2")
        .bind(auth.user_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}/images",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Ordered product gallery images", body = [ProductImageDto]))
)]
pub async fn list_product_images(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductImageDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductImageDto>(
        r#"
        SELECT id, product_id, url, alt_text, position, is_primary, created_at
        FROM product_images
        WHERE product_id = $1
        ORDER BY is_primary DESC, position ASC, created_at ASC
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/images",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = CreateProductImageRequest,
    responses((status = 201, description = "Image added to product gallery", body = ProductImageDto))
)]
pub async fn add_product_image(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<CreateProductImageRequest>,
) -> Result<(StatusCode, Json<ProductImageDto>), AppError> {
    auth.require_seller_or_admin()?;
    let url = payload.url.trim().to_string();
    if url.is_empty() {
        return Err(AppError::BadRequest("image url is required".to_string()));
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

    let mut tx = pool.begin().await?;
    if payload.is_primary {
        sqlx::query("UPDATE product_images SET is_primary = FALSE WHERE product_id = $1")
            .bind(product_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE products SET image_url = $1, updated_at = NOW() WHERE id = $2")
            .bind(&url)
            .bind(product_id)
            .execute(&mut *tx)
            .await?;
    }

    let id = Uuid::now_v7();
    let position = payload.position.unwrap_or(0);
    let dto = sqlx::query_as::<_, ProductImageDto>(
        r#"
        INSERT INTO product_images (id, product_id, url, alt_text, position, is_primary)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, product_id, url, alt_text, position, is_primary, created_at
        "#,
    )
    .bind(id)
    .bind(product_id)
    .bind(&url)
    .bind(payload.alt_text.trim())
    .bind(position)
    .bind(payload.is_primary)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    Ok((StatusCode::CREATED, Json(dto)))
}

#[utoipa::path(
    delete,
    path = "/api/v1/products/{id}/images/{image_id}",
    tag = "Catalog",
    params(
        ("id" = Uuid, Path, description = "Product ID"),
        ("image_id" = Uuid, Path, description = "Image ID")
    ),
    responses((status = 204, description = "Gallery image removed"))
)]
pub async fn delete_product_image(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, image_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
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

    sqlx::query("DELETE FROM product_images WHERE id = $1 AND product_id = $2")
        .bind(image_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}/related",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Co-purchased and same-category recommended products", body = [ProductSummaryDto]))
)]
pub async fn list_related_products(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductSummaryDto>>, AppError> {
    let cache_key = format!("catalog:related:{product_id}");
    if let Some(redis) = &state.redis
        && let Some(cached) = redis.get_json::<Vec<ProductSummaryDto>>(&cache_key).await
    {
        return Ok(Json(cached));
    }

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    // 1. Co-purchased products in the same checkout/order
    let mut items = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM products p
        JOIN (
            SELECT oi2.product_id, COUNT(*) AS freq
            FROM order_items oi1
            JOIN orders o1 ON o1.id = oi1.order_id
            JOIN orders o2 ON o2.checkout_id = o1.checkout_id
            JOIN order_items oi2 ON oi2.order_id = o2.id
            WHERE oi1.product_id = $1 AND oi2.product_id <> $1
            GROUP BY oi2.product_id
            ORDER BY freq DESC
            LIMIT 4
        ) co ON co.product_id = p.id
        WHERE p.is_active = TRUE
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    // 2. Fallback to same-category (or newest active) products up to 4 items
    if items.len() < 4 {
        let mut exclude_ids: Vec<Uuid> = items.iter().map(|p| p.id).collect();
        exclude_ids.push(product_id);
        let needed = (4 - items.len()) as i64;

        let fallback = sqlx::query_as::<_, ProductSummaryDto>(
            r#"
            SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
                   p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
            FROM products p
            WHERE p.is_active = TRUE
              AND NOT (p.id = ANY($1))
            ORDER BY (p.category_id = (SELECT category_id FROM products WHERE id = $2)) DESC NULLS LAST,
                     p.created_at DESC
            LIMIT $3
            "#,
        )
        .bind(&exclude_ids)
        .bind(product_id)
        .bind(needed)
        .fetch_all(pool)
        .await?;

        items.extend(fallback);
    }

    if let Some(redis) = &state.redis {
        redis.set_json_ex(&cache_key, &items, 60).await;
    }

    Ok(Json(items))
}

#[utoipa::path(
    get,
    path = "/api/v1/products/{id}/questions",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    responses((status = 200, description = "Product Q&A list", body = [ProductQuestionDto]))
)]
pub async fn list_product_questions(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductQuestionDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductQuestionDto>(
        r#"
        SELECT q.id, q.product_id, q.buyer_id, u.display_name AS buyer_name,
               q.question, q.answer, q.answered_at, q.created_at
        FROM product_questions q
        JOIN users u ON u.id = q.buyer_id
        WHERE q.product_id = $1
        ORDER BY q.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    post,
    path = "/api/v1/products/{id}/questions",
    tag = "Catalog",
    params(("id" = Uuid, Path, description = "Product ID")),
    request_body = AskQuestionRequest,
    responses((status = 201, description = "Question posted", body = ProductQuestionDto))
)]
pub async fn ask_product_question(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<AskQuestionRequest>,
) -> Result<(StatusCode, Json<ProductQuestionDto>), AppError> {
    let question = payload.question.trim().to_string();
    if question.len() < 4 {
        return Err(AppError::BadRequest(
            "question must be at least 4 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO product_questions (id, product_id, buyer_id, question) VALUES ($1, $2, $3, $4)",
    )
    .bind(id)
    .bind(product_id)
    .bind(auth.user_id)
    .bind(&question)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, ProductQuestionDto>(
        r#"
        SELECT q.id, q.product_id, q.buyer_id, u.display_name AS buyer_name,
               q.question, q.answer, q.answered_at, q.created_at
        FROM product_questions q
        JOIN users u ON u.id = q.buyer_id
        WHERE q.id = $1
        "#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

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

fn default_bundle_qty() -> i32 {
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

fn default_size_unit() -> String {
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

pub async fn get_product_availability(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductAvailabilityDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, bool, i32, bool, bool)> = sqlx::query_as(
        r#"
        SELECT p.shop_id, p.is_active, p.stock, COALESCE(p.is_preorder, FALSE), COALESCE(s.is_vacation_mode, FALSE)
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.id = $1
        "#,
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;
    let (shop_id, is_active, stock, is_preorder, shop_vacation_mode) =
        row.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let upcoming_holidays_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM shop_holidays WHERE shop_id = $1 AND holiday_date >= CURRENT_DATE AND holiday_date <= CURRENT_DATE + INTERVAL '14 days'",
    )
    .bind(shop_id)
    .fetch_one(&pool)
    .await?;

    let estimated_dispatch_days = if shop_vacation_mode {
        5
    } else if is_preorder {
        7
    } else if upcoming_holidays_count > 0 {
        3
    } else {
        1
    };

    Ok(Json(ProductAvailabilityDto {
        product_id,
        in_stock: is_active && stock > 0,
        stock,
        is_preorder,
        estimated_dispatch_days,
        shop_vacation_mode,
        upcoming_holidays_count,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionUpvoteResponse {
    pub question_id: Uuid,
    pub upvotes: i32,
}

pub async fn upvote_product_question(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, question_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<QuestionUpvoteResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM product_questions WHERE id = $1 AND product_id = $2)",
    )
    .bind(question_id)
    .bind(product_id)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(AppError::NotFound("question not found".to_string()));
    }

    let inserted = sqlx::query(
        "INSERT INTO product_question_votes (question_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(question_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    let upvotes: i32 = if inserted.rows_affected() > 0 {
        sqlx::query_scalar(
            "UPDATE product_questions SET upvotes = upvotes + 1 WHERE id = $1 RETURNING upvotes",
        )
        .bind(question_id)
        .fetch_one(&mut *tx)
        .await?
    } else {
        sqlx::query_scalar("SELECT upvotes FROM product_questions WHERE id = $1")
            .bind(question_id)
            .fetch_one(&mut *tx)
            .await?
    };
    tx.commit().await?;

    Ok(Json(QuestionUpvoteResponse {
        question_id,
        upvotes,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductCareGuideDto {
    pub product_id: Uuid,
    pub care_instructions: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertCareGuideRequest {
    pub care_instructions: String,
}

pub async fn get_product_care_guide(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductCareGuideDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ProductCareGuideDto>(
        "SELECT id AS product_id, care_instructions FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(dto))
}

pub async fn upsert_product_care_guide(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertCareGuideRequest>,
) -> Result<Json<ProductCareGuideDto>, AppError> {
    auth.require_seller_or_admin()?;
    let care = payload
        .care_instructions
        .trim()
        .chars()
        .take(2000)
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

    let dto = sqlx::query_as::<_, ProductCareGuideDto>(
        "UPDATE products SET care_instructions = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, care_instructions",
    )
    .bind(&care)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BuyerProductNoteDto {
    pub product_id: Uuid,
    pub note: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertProductNoteRequest {
    pub note: String,
}

pub async fn get_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Option<BuyerProductNoteDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, BuyerProductNoteDto>(
        "SELECT product_id, note, updated_at FROM user_product_notes WHERE user_id = $1 AND product_id = $2",
    )
    .bind(auth.user_id)
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertProductNoteRequest>,
) -> Result<Json<BuyerProductNoteDto>, AppError> {
    let note = payload.note.trim().chars().take(500).collect::<String>();
    if note.is_empty() {
        return Err(AppError::BadRequest("note cannot be empty".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, BuyerProductNoteDto>(
        r#"
        INSERT INTO user_product_notes (user_id, product_id, note, updated_at)
        VALUES ($1, $2, $3, NOW())
        ON CONFLICT (user_id, product_id)
        DO UPDATE SET note = EXCLUDED.note, updated_at = NOW()
        RETURNING product_id, note, updated_at
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .bind(&note)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn delete_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_product_notes WHERE user_id = $1 AND product_id = $2")
        .bind(auth.user_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RestockEtaDto {
    pub product_id: Uuid,
    pub restock_eta_date: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRestockEtaRequest {
    pub restock_eta_date: Option<String>,
}

pub async fn get_product_restock_eta(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<RestockEtaDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, RestockEtaDto>(
        "SELECT id AS product_id, TO_CHAR(restock_eta_date, 'YYYY-MM-DD') AS restock_eta_date FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(dto))
}

pub async fn upsert_product_restock_eta(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertRestockEtaRequest>,
) -> Result<Json<RestockEtaDto>, AppError> {
    auth.require_seller_or_admin()?;
    let parsed_date = match payload.restock_eta_date.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => Some(
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| AppError::BadRequest("restock_eta_date must be YYYY-MM-DD".to_string()))?,
        ),
        _ => None,
    };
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

    let dto = sqlx::query_as::<_, RestockEtaDto>(
        "UPDATE products SET restock_eta_date = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, TO_CHAR(restock_eta_date, 'YYYY-MM-DD') AS restock_eta_date",
    )
    .bind(parsed_date)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BrandSummaryDto {
    pub brand_name: String,
    pub product_count: i64,
}

pub async fn list_brands(
    State(state): State<AppState>,
) -> Result<Json<Vec<BrandSummaryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BrandSummaryDto>(
        r#"
        SELECT brand_name, COUNT(*)::BIGINT AS product_count
        FROM products
        WHERE is_active = TRUE AND brand_name <> ''
        GROUP BY brand_name
        ORDER BY product_count DESC, brand_name ASC
        LIMIT 50
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductHighlightDto {
    pub id: Uuid,
    pub bullet_text: String,
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertHighlightsRequest {
    pub highlights: Vec<String>,
}

pub async fn list_product_highlights(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductHighlightDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductHighlightDto>(
        "SELECT id, bullet_text, position FROM product_highlights WHERE product_id = $1 ORDER BY position ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_highlights(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertHighlightsRequest>,
) -> Result<Json<Vec<ProductHighlightDto>>, AppError> {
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
    sqlx::query("DELETE FROM product_highlights WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for (idx, raw) in payload.highlights.iter().take(8).enumerate() {
        let text = raw.trim().chars().take(200).collect::<String>();
        if text.len() < 2 {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_highlights (id, product_id, bullet_text, position) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(&text)
        .bind(idx as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_highlights(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductBoxItemDto {
    pub item_name: String,
    pub quantity: i32,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertBoxContentsRequest {
    pub items: Vec<ProductBoxItemDto>,
}

pub async fn list_product_box_contents(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductBoxItemDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductBoxItemDto>(
        "SELECT item_name, quantity, position FROM product_box_contents WHERE product_id = $1 ORDER BY position ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_box_contents(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertBoxContentsRequest>,
) -> Result<Json<Vec<ProductBoxItemDto>>, AppError> {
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
    sqlx::query("DELETE FROM product_box_contents WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for (idx, it) in payload.items.iter().take(15).enumerate() {
        let name = it.item_name.trim().chars().take(120).collect::<String>();
        if name.is_empty() {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_box_contents (id, product_id, item_name, quantity, position) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(&name)
        .bind(it.quantity.max(1))
        .bind(idx as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_box_contents(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductComplianceDto {
    pub product_id: Uuid,
    pub brand_name: String,
    pub country_of_origin: String,
    pub warranty_months: i32,
    pub max_qty_per_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductComplianceRequest {
    #[serde(default)]
    pub brand_name: String,
    #[serde(default)]
    pub country_of_origin: String,
    #[serde(default)]
    pub warranty_months: i32,
}

pub async fn get_product_compliance(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductComplianceDto>(
        "SELECT id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_compliance(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateProductComplianceRequest>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    auth.require_seller_or_admin()?;
    if !(0..=120).contains(&payload.warranty_months) {
        return Err(AppError::BadRequest(
            "warranty_months must be 0..=120".to_string(),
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

    let dto = sqlx::query_as::<_, ProductComplianceDto>(
        r#"
        UPDATE products
        SET brand_name = $1, country_of_origin = $2, warranty_months = $3, updated_at = NOW()
        WHERE id = $4
        RETURNING id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order
        "#,
    )
    .bind(payload.brand_name.trim().chars().take(80).collect::<String>())
    .bind(payload.country_of_origin.trim().chars().take(60).collect::<String>())
    .bind(payload.warranty_months)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateOrderLimitsRequest {
    pub max_qty_per_order: Option<i32>,
}

pub async fn update_product_order_limits(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateOrderLimitsRequest>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    auth.require_seller_or_admin()?;
    if let Some(m) = payload.max_qty_per_order
        && !(1..=1000).contains(&m)
    {
        return Err(AppError::BadRequest(
            "max_qty_per_order must be 1..=1000".to_string(),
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

    let dto = sqlx::query_as::<_, ProductComplianceDto>(
        "UPDATE products SET max_qty_per_order = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order",
    )
    .bind(payload.max_qty_per_order)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReportListingIssueRequest {
    pub issue_kind: String,
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductListingIssueDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub issue_kind: String,
    pub details: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

pub async fn report_product_listing_issue(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<ReportListingIssueRequest>,
) -> Result<(StatusCode, Json<ProductListingIssueDto>), AppError> {
    let kind = payload.issue_kind.trim().to_lowercase();
    if !matches!(
        kind.as_str(),
        "wrong_image" | "wrong_category" | "missing_specs" | "inaccurate_description" | "other"
    ) {
        return Err(AppError::BadRequest(
            "issue_kind must be wrong_image, wrong_category, missing_specs, inaccurate_description, or other"
                .to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let title: Option<String> = sqlx::query_scalar("SELECT title FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_optional(pool)
        .await?;
    let product_title =
        title.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO product_listing_issues (id, product_id, reporter_id, issue_kind, details) VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
    )
    .bind(id)
    .bind(product_id)
    .bind(auth.user_id)
    .bind(&kind)
    .bind(payload.details.trim().chars().take(500).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProductListingIssueDto {
            id,
            product_id,
            product_title,
            issue_kind: kind,
            details: payload.details.trim().to_string(),
            status: "open".to_string(),
            created_at,
        }),
    ))
}

pub async fn list_seller_listing_issues(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductListingIssueDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductListingIssueDto>(
        r#"
        SELECT i.id, i.product_id, p.title AS product_title, i.issue_kind, i.details, i.status, i.created_at
        FROM product_listing_issues i
        JOIN products p ON p.id = i.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY i.created_at DESC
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
pub struct ProductHealthScoreDto {
    pub product_id: Uuid,
    pub title: String,
    pub quality_score: i32,
    pub has_image: bool,
    pub has_highlights: bool,
    pub has_specs: bool,
    pub has_care_guide: bool,
    pub has_seo: bool,
}

pub async fn get_seller_product_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductHealthScoreDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductHealthScoreDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            (
                (CASE WHEN COALESCE(p.image_url, '') <> '' THEN 20 ELSE 0 END)
                + (CASE WHEN LENGTH(COALESCE(p.description, '')) >= 20 THEN 15 ELSE 0 END)
                + (CASE WHEN p.stock > 0 THEN 15 ELSE 0 END)
                + (CASE WHEN EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id) THEN 15 ELSE 0 END)
                + (CASE WHEN EXISTS (SELECT 1 FROM product_specs sp WHERE sp.product_id = p.id) THEN 15 ELSE 0 END)
                + (CASE WHEN COALESCE(p.care_instructions, '') <> '' THEN 10 ELSE 0 END)
                + (CASE WHEN COALESCE(p.seo_title, '') <> '' THEN 10 ELSE 0 END)
            )::INT AS quality_score,
            (COALESCE(p.image_url, '') <> '') AS has_image,
            EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id) AS has_highlights,
            EXISTS (SELECT 1 FROM product_specs sp WHERE sp.product_id = p.id) AS has_specs,
            (COALESCE(p.care_instructions, '') <> '') AS has_care_guide,
            (COALESCE(p.seo_title, '') <> '') AS has_seo
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY quality_score ASC, p.created_at DESC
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
pub struct ProductAccessoryDto {
    pub accessory_product_id: Uuid,
    pub title: String,
    pub slug: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AccessoryInput {
    pub accessory_product_id: Uuid,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertAccessoriesRequest {
    pub accessories: Vec<AccessoryInput>,
}

pub async fn list_product_accessories(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductAccessoryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductAccessoryDto>(
        r#"
        SELECT pa.accessory_product_id, p.title, p.slug, p.price_cents, TRIM(p.currency) AS currency, p.stock, pa.note
        FROM product_accessories pa
        JOIN products p ON p.id = pa.accessory_product_id
        WHERE pa.product_id = $1 AND p.is_active = TRUE
        ORDER BY pa.created_at ASC
        "#,
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_accessories(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertAccessoriesRequest>,
) -> Result<Json<Vec<ProductAccessoryDto>>, AppError> {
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
    sqlx::query("DELETE FROM product_accessories WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for item in payload.accessories.iter().take(10) {
        if item.accessory_product_id == product_id {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_accessories (product_id, accessory_product_id, note) VALUES ($1, $2, $3) ON CONFLICT (product_id, accessory_product_id) DO UPDATE SET note = EXCLUDED.note",
        )
        .bind(product_id)
        .bind(item.accessory_product_id)
        .bind(item.note.trim().chars().take(120).collect::<String>())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_accessories(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductDimensionsDto {
    pub product_id: Uuid,
    pub weight_grams: i32,
    pub length_cm: f64,
    pub width_cm: f64,
    pub height_cm: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDimensionsRequest {
    pub weight_grams: i32,
    pub length_cm: f64,
    pub width_cm: f64,
    pub height_cm: f64,
}

pub async fn get_product_dimensions(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductDimensionsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductDimensionsDto>(
        "SELECT id AS product_id, weight_grams, length_cm, width_cm, height_cm FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_dimensions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateDimensionsRequest>,
) -> Result<Json<ProductDimensionsDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.weight_grams < 0 || payload.length_cm < 0.0 || payload.width_cm < 0.0 || payload.height_cm < 0.0 {
        return Err(AppError::BadRequest(
            "weight and dimensions must be non-negative".to_string(),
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

    let dto = sqlx::query_as::<_, ProductDimensionsDto>(
        "UPDATE products SET weight_grams = $1, length_cm = $2, width_cm = $3, height_cm = $4, updated_at = NOW() WHERE id = $5 RETURNING id AS product_id, weight_grams, length_cm, width_cm, height_cm",
    )
    .bind(payload.weight_grams)
    .bind(payload.length_cm)
    .bind(payload.width_cm)
    .bind(payload.height_cm)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn duplicate_product_sku(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<(StatusCode, Json<ProductSummaryDto>), AppError> {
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

    let new_id = Uuid::now_v7();
    let suffix = &new_id.simple().to_string()[24..];
    let mut tx = pool.begin().await?;

    let cloned = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        INSERT INTO products (
            id, shop_id, category_id, title, slug, description, image_url, price_cents, currency,
            stock, is_active, brand_name, country_of_origin, warranty_months, care_instructions,
            weight_grams, length_cm, width_cm, height_cm
        )
        SELECT
            $1, shop_id, category_id, title || ' (Copy)', slug || '-copy-' || $2, description,
            image_url, price_cents, currency, 0, TRUE, brand_name, country_of_origin,
            warranty_months, care_instructions, weight_grams, length_cm, width_cm, height_cm
        FROM products
        WHERE id = $3
        RETURNING id, shop_id, category_id, title, slug, description, image_url, price_cents,
                  TRIM(currency) AS currency, stock, is_active, created_at
        "#,
    )
    .bind(new_id)
    .bind(suffix)
    .bind(product_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO product_highlights (id, product_id, bullet_text, position) SELECT gen_random_uuid(), $1, bullet_text, position FROM product_highlights WHERE product_id = $2",
    )
    .bind(new_id)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO product_box_contents (id, product_id, item_name, quantity, position) SELECT gen_random_uuid(), $1, item_name, quantity, position FROM product_box_contents WHERE product_id = $2",
    )
    .bind(new_id)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(cloned)))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRestockItem {
    pub product_id: Uuid,
    pub add_stock: i32,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRestockRequest {
    pub items: Vec<BatchRestockItem>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchRestockResponse {
    pub updated_count: usize,
    pub total_units_added: i64,
}

pub async fn batch_restock_inventory(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BatchRestockRequest>,
) -> Result<Json<BatchRestockResponse>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.items.is_empty() || payload.items.len() > 50 {
        return Err(AppError::BadRequest(
            "items must contain 1..=50 SKUs".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let mut updated_count = 0usize;
    let mut total_units_added = 0i64;

    for item in &payload.items {
        if item.add_stock <= 0 || item.add_stock > 100_000 {
            return Err(AppError::BadRequest(
                "add_stock must be 1..=100000".to_string(),
            ));
        }
        let info: Option<(Uuid, i32, String)> = sqlx::query_as(
            "SELECT s.owner_id, p.stock, p.title FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1 FOR UPDATE OF p",
        )
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (owner_id, prev_stock, title) =
            info.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
        if owner_id != auth.user_id && auth.role != "admin" {
            return Err(AppError::Forbidden(
                "you do not own one or more products".to_string(),
            ));
        }

        let new_stock = prev_stock + item.add_stock;
        sqlx::query("UPDATE products SET stock = $1, updated_at = NOW() WHERE id = $2")
            .bind(new_stock)
            .bind(item.product_id)
            .execute(&mut *tx)
            .await?;

        let reason = if item.reason.trim().is_empty() {
            "batch_restock"
        } else {
            item.reason.trim()
        };
        sqlx::query(
            "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(item.product_id)
        .bind(item.add_stock)
        .bind(reason)
        .execute(&mut *tx)
        .await?;

        if prev_stock <= 0 && new_stock > 0 {
            let subs: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM stock_subscriptions WHERE product_id = $1 AND notified_at IS NULL",
            )
            .bind(item.product_id)
            .fetch_all(&mut *tx)
            .await?;
            for uid in subs {
                let ev = serde_json::json!({
                    "product_id": item.product_id,
                    "buyer_id": uid,
                    "notification_title": format!("Back in Stock: {title}"),
                    "notification_body": format!("{title} has been restocked ({new_stock} units).")
                });
                let _ = enqueue_event(
                    &mut tx,
                    "product",
                    item.product_id,
                    &state.config.kafka_topic_orders,
                    "BackInStockAlert",
                    &ev,
                )
                .await;
            }
            sqlx::query(
                "UPDATE stock_subscriptions SET notified_at = NOW() WHERE product_id = $1 AND notified_at IS NULL",
            )
            .bind(item.product_id)
            .execute(&mut *tx)
            .await?;
        }

        updated_count += 1;
        total_units_added += i64::from(item.add_stock);
    }

    tx.commit().await?;
    Ok(Json(BatchRestockResponse {
        updated_count,
        total_units_added,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogCoverageDto {
    pub total_active_products: i64,
    pub brand_pct: f64,
    pub warranty_pct: f64,
    pub dimensions_pct: f64,
    pub highlights_pct: f64,
    pub accessories_pct: f64,
}

pub async fn get_seller_catalog_coverage(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CatalogCoverageDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total, brand_pct, warranty_pct, dimensions_pct, highlights_pct, accessories_pct): (
        i64,
        f64,
        f64,
        f64,
        f64,
        f64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.brand_name <> '') / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.warranty_months > 0) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.weight_grams > 0) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id)) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM product_accessories a WHERE a.product_id = p.id)) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0)
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    Ok(Json(CatalogCoverageDto {
        total_active_products: total,
        brand_pct,
        warranty_pct,
        dimensions_pct,
        highlights_pct,
        accessories_pct,
    }))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductShippingAttributesDto {
    pub product_id: Uuid,
    pub is_fragile: bool,
    pub requires_cold_chain: bool,
    pub max_stack_units: i32,
    pub handling_notes: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShippingAttributesRequest {
    pub is_fragile: bool,
    pub requires_cold_chain: bool,
    #[serde(default = "default_max_stack")]
    pub max_stack_units: i32,
    #[serde(default)]
    pub handling_notes: String,
}

fn default_max_stack() -> i32 {
    10
}

pub async fn get_product_shipping_attributes(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductShippingAttributesDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductShippingAttributesDto>(
        "SELECT id AS product_id, is_fragile, requires_cold_chain, max_stack_units, handling_notes FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_shipping_attributes(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateShippingAttributesRequest>,
) -> Result<Json<ProductShippingAttributesDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.max_stack_units < 1 || payload.max_stack_units > 500 {
        return Err(AppError::BadRequest(
            "max_stack_units must be between 1 and 500".to_string(),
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

    let dto = sqlx::query_as::<_, ProductShippingAttributesDto>(
        r#"
        UPDATE products
        SET is_fragile = $1,
            requires_cold_chain = $2,
            max_stack_units = $3,
            handling_notes = $4,
            updated_at = NOW()
        WHERE id = $5
        RETURNING id AS product_id, is_fragile, requires_cold_chain, max_stack_units, handling_notes
        "#,
    )
    .bind(payload.is_fragile)
    .bind(payload.requires_cold_chain)
    .bind(payload.max_stack_units)
    .bind(payload.handling_notes.trim().chars().take(240).collect::<String>())
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductSafetyNoticeDto {
    pub product_id: Uuid,
    pub severity: String,
    pub headline: String,
    pub details: String,
    pub is_active: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSafetyNoticeRequest {
    pub severity: String,
    pub headline: String,
    #[serde(default)]
    pub details: String,
    #[serde(default = "default_active_true")]
    pub is_active: bool,
}

fn default_active_true() -> bool {
    true
}

pub async fn get_product_safety_notice(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Option<ProductSafetyNoticeDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductSafetyNoticeDto>(
        "SELECT product_id, severity, headline, details, is_active, updated_at FROM product_safety_notices WHERE product_id = $1 AND is_active = TRUE",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_product_safety_notice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertSafetyNoticeRequest>,
) -> Result<Json<ProductSafetyNoticeDto>, AppError> {
    auth.require_seller_or_admin()?;
    let sev = payload.severity.trim().to_lowercase();
    if !matches!(sev.as_str(), "info" | "warning" | "recall") {
        return Err(AppError::BadRequest(
            "severity must be info, warning, or recall".to_string(),
        ));
    }
    let headline = payload.headline.trim();
    if headline.len() < 4 {
        return Err(AppError::BadRequest(
            "headline must be at least 4 characters".to_string(),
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

    let dto = sqlx::query_as::<_, ProductSafetyNoticeDto>(
        r#"
        INSERT INTO product_safety_notices (product_id, severity, headline, details, is_active, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (product_id)
        DO UPDATE SET severity = EXCLUDED.severity,
                      headline = EXCLUDED.headline,
                      details = EXCLUDED.details,
                      is_active = EXCLUDED.is_active,
                      updated_at = NOW()
        RETURNING product_id, severity, headline, details, is_active, updated_at
        "#,
    )
    .bind(product_id)
    .bind(&sev)
    .bind(headline.chars().take(160).collect::<String>())
    .bind(payload.details.trim().chars().take(500).collect::<String>())
    .bind(payload.is_active)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductDocumentDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub doc_type: String,
    pub title: String,
    pub file_url: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddProductDocumentRequest {
    #[serde(default = "default_doc_type")]
    pub doc_type: String,
    pub title: String,
    pub file_url: String,
}

fn default_doc_type() -> String {
    "manual".to_string()
}

pub async fn list_product_documents(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductDocumentDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductDocumentDto>(
        "SELECT id, product_id, doc_type, title, file_url, created_at FROM product_documents WHERE product_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_product_document(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<AddProductDocumentRequest>,
) -> Result<(StatusCode, Json<ProductDocumentDto>), AppError> {
    auth.require_seller_or_admin()?;
    let doc_type = payload.doc_type.trim().to_lowercase();
    if !matches!(
        doc_type.as_str(),
        "manual" | "spec_sheet" | "warranty_card" | "safety_sheet"
    ) {
        return Err(AppError::BadRequest(
            "doc_type must be manual, spec_sheet, warranty_card, or safety_sheet".to_string(),
        ));
    }
    let title = payload.title.trim();
    let url = payload.file_url.trim();
    if title.len() < 2
        || (!url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/'))
    {
        return Err(AppError::BadRequest(
            "valid title and http(s)/relative file_url required".to_string(),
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

    let dto = sqlx::query_as::<_, ProductDocumentDto>(
        "INSERT INTO product_documents (id, product_id, doc_type, title, file_url) VALUES ($1, $2, $3, $4, $5) RETURNING id, product_id, doc_type, title, file_url, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(&doc_type)
    .bind(title.chars().take(120).collect::<String>())
    .bind(url)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_product_document(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, doc_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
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

    sqlx::query("DELETE FROM product_documents WHERE id = $1 AND product_id = $2")
        .bind(doc_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductCertificationDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub cert_code: String,
    pub issuer: String,
    pub certificate_number: String,
    pub verified_until: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CertificationInput {
    pub cert_code: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub certificate_number: String,
    pub verified_until: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertCertificationsRequest {
    pub certifications: Vec<CertificationInput>,
}

pub async fn list_product_certifications(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductCertificationDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductCertificationDto>(
        "SELECT id, product_id, cert_code, issuer, certificate_number, TO_CHAR(verified_until, 'YYYY-MM-DD') AS verified_until FROM product_certifications WHERE product_id = $1 ORDER BY created_at ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_certifications(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertCertificationsRequest>,
) -> Result<Json<Vec<ProductCertificationDto>>, AppError> {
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
    sqlx::query("DELETE FROM product_certifications WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for item in payload.certifications.iter().take(12) {
        let code = item.cert_code.trim();
        if code.is_empty() {
            continue;
        }
        let parsed_date = item
            .verified_until
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
        sqlx::query(
            "INSERT INTO product_certifications (id, product_id, cert_code, issuer, certificate_number, verified_until) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(code.chars().take(40).collect::<String>())
        .bind(item.issuer.trim().chars().take(80).collect::<String>())
        .bind(item.certificate_number.trim().chars().take(80).collect::<String>())
        .bind(parsed_date)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_certifications(State(state), Path(product_id)).await
}
