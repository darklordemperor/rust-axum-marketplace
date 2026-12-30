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

mod storefront;
mod analytics;
mod operations;
mod engagement;
mod policies_and_growth;

pub use storefront::*;
pub use analytics::*;
pub use operations::*;
pub use engagement::*;
pub use policies_and_growth::*;
