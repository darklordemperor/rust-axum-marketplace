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

pub(super) const CATALOG_CACHE_KEY: &str = "catalog:products:default";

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

mod products;
mod engagement;
mod merchandising;
mod enrichment;
mod inventory_and_trust;

pub use products::*;
pub use engagement::*;
pub use merchandising::*;
pub use enrichment::*;
pub use inventory_and_trust::*;
