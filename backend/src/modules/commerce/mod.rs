use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{delete, get, patch, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        // Task 3: Admin Shop Moderation & Verification
        .route("/api/v1/admin/shops", get(admin_list_shops))
        .route(
            "/api/v1/admin/shops/{id}/status",
            patch(admin_update_shop_status),
        )
        .route(
            "/api/v1/admin/shops/{id}/verify",
            patch(admin_verify_shop),
        )
        // Task 4: Flash Sales
        .route(
            "/api/v1/flash-sales",
            get(list_flash_sales).post(create_flash_sale),
        )
        // Task 5: Loyalty Points & Wallet Credits
        .route("/api/v1/wallet", get(get_my_wallet))
        .route("/api/v1/wallet/tier", get(get_my_loyalty_tier))
        .route("/api/v1/wallet/topup", post(topup_wallet_dev))
        // Task 6: CSV Bulk Product Import & Order Export
        .route(
            "/api/v1/seller/products/import-csv",
            post(import_products_csv),
        )
        .route("/api/v1/seller/orders/export-csv", get(export_orders_csv))
        .route("/api/v1/seller/orders/export.csv", get(export_orders_csv))
        // Task 7: Carrier Parcel Tracking
        .route("/api/v1/orders/{id}/shipment", get(get_order_shipment))
        .route(
            "/api/v1/seller/orders/{id}/shipment/advance",
            post(advance_order_shipment),
        )
        // Task 8: Seller Payout Settlements + Admin Payout Lifecycle
        .route("/api/v1/seller/settlements", get(list_seller_settlements))
        .route(
            "/api/v1/seller/settlements/export-csv",
            get(export_settlements_csv),
        )
        .route("/api/v1/admin/settlements", get(admin_list_settlements))
        .route(
            "/api/v1/admin/settlements/{id}/status",
            patch(admin_update_settlement_status),
        )
        // Batch 4: Immutable Admin & Seller Audit Logs + Batch 13 Export & Outbound Webhooks
        .route("/api/v1/admin/audit-logs", get(admin_list_audit_logs))
        .route(
            "/api/v1/admin/audit-logs/export.csv",
            get(export_audit_logs_csv),
        )
        .route(
            "/api/v1/seller/webhooks",
            get(list_shop_webhooks).post(create_shop_webhook),
        )
        .route("/api/v1/seller/webhooks/{id}", delete(delete_shop_webhook))
        .route(
            "/api/v1/seller/webhooks/{id}/deliveries",
            get(list_webhook_deliveries),
        )
        .route("/api/v1/seller/webhooks/{id}/test", post(test_shop_webhook))
        .route(
            "/api/v1/seller/webhooks/deliveries/{id}/retry",
            post(retry_webhook_delivery),
        )
        // Batch 14: Digital Gift Cards & B2B Merchant API Keys
        .route("/api/v1/gift-cards", post(create_gift_card))
        .route("/api/v1/gift-cards/redeem", post(redeem_gift_card))
        .route(
            "/api/v1/seller/api-keys",
            get(list_api_keys).post(create_api_key),
        )
        .route("/api/v1/seller/api-keys/{id}", delete(revoke_api_key))
        // Batch 7: Admin User Directory (500 Users)
        .route("/api/v1/admin/users", get(admin_list_users))
        .route(
            "/api/v1/admin/users/{id}/role",
            patch(admin_update_user_role),
        )
        .route(
            "/api/v1/admin/users/{id}/suspend",
            patch(admin_update_user_suspension),
        )
        // Batch 10: Funnel & Category GMV Analytics
        .route("/api/v1/analytics/events", post(record_analytics_event))
        .route("/api/v1/admin/analytics/funnel", get(get_analytics_funnel))
        .route("/api/v1/admin/analytics/cohorts", get(get_monthly_cohorts))
        // Batch 17: Admin IP Blocklist Rules
        .route(
            "/api/v1/admin/security/ip-rules",
            get(list_ip_rules).post(create_ip_rule),
        )
        .route(
            "/api/v1/admin/security/ip-rules/{id}",
            delete(delete_ip_rule),
        )
        // Batch 18: Order Disputes, Refund-Rate & Top-Search Analytics, Runtime Feature Flags
        .route("/api/v1/orders/{id}/dispute", post(open_order_dispute))
        .route("/api/v1/admin/disputes", get(admin_list_disputes))
        .route("/api/v1/admin/disputes/{id}", patch(admin_resolve_dispute))
        .route(
            "/api/v1/admin/analytics/refund-rates",
            get(get_refund_rate_analytics),
        )
        .route(
            "/api/v1/admin/analytics/top-searches",
            get(get_top_search_analytics),
        )
        .route("/api/v1/admin/feature-flags", get(list_feature_flags))
        .route(
            "/api/v1/admin/feature-flags/{key}",
            patch(update_feature_flag),
        )
        // Batch 19: Support Tickets & Webhook Delivery Health Summary
        .route("/api/v1/tickets", get(list_tickets).post(create_ticket))
        .route(
            "/api/v1/tickets/{id}/messages",
            get(list_ticket_messages).post(add_ticket_message),
        )
        .route(
            "/api/v1/admin/tickets/{id}/status",
            patch(admin_update_ticket_status),
        )
        .route("/api/v1/seller/webhooks/health", get(get_webhook_health))
        // Batch 20: Storefront Banners, My Vouchers, Content Reports & Executive Summary
        .route("/api/v1/banners", get(list_active_banners))
        .route("/api/v1/admin/banners", post(create_banner))
        .route("/api/v1/admin/banners/{id}", delete(delete_banner))
        .route("/api/v1/coupons/mine", get(list_my_vouchers))
        .route("/api/v1/reports", post(create_content_report))
        .route("/api/v1/admin/reports", get(admin_list_content_reports))
        .route(
            "/api/v1/admin/reports/{id}",
            patch(admin_resolve_content_report),
        )
        .route(
            "/api/v1/admin/analytics/executive-summary",
            get(get_executive_summary),
        )
        // Batch 21: Auctions, Recurring Subscriptions & Affiliate Links
        .route("/api/v1/auctions", get(list_auctions).post(create_auction))
        .route("/api/v1/auctions/{id}/bid", post(place_auction_bid))
        .route(
            "/api/v1/subscriptions",
            get(list_my_subscriptions).post(create_subscription),
        )
        .route("/api/v1/subscriptions/{id}", patch(update_subscription_status))
        .route(
            "/api/v1/affiliates/links",
            get(list_my_affiliate_links).post(create_affiliate_link),
        )
        .route("/api/v1/affiliates/r/{code}", get(resolve_affiliate_link))
        // Batch 22: B2B RFQ, Points Redemption & Seller Canned Replies
        .route("/api/v1/rfq", post(create_rfq_quote))
        .route("/api/v1/seller/rfq", get(list_seller_rfq_quotes))
        .route("/api/v1/seller/rfq/{id}", patch(resolve_rfq_quote))
        .route("/api/v1/wallet/redeem-points", post(redeem_loyalty_points))
        .route(
            "/api/v1/seller/canned-replies",
            get(list_canned_replies).post(create_canned_reply),
        )
        .route(
            "/api/v1/seller/canned-replies/{id}",
            delete(delete_canned_reply),
        )
        // Batch 23: Digital Warranties, Cart Promo Rules, Supplier POs & Coupon ROI
        .route("/api/v1/warranties", get(list_my_warranties).post(register_warranty))
        .route(
            "/api/v1/promos/cart-rules",
            get(list_cart_promo_rules).post(create_cart_promo_rule),
        )
        .route("/api/v1/cart/estimate-promo", post(estimate_cart_promo))
        .route(
            "/api/v1/seller/purchase-orders",
            get(list_supplier_pos).post(create_supplier_po),
        )
        .route(
            "/api/v1/seller/purchase-orders/{id}/receive",
            post(receive_supplier_po),
        )
        .route("/api/v1/seller/analytics/coupon-roi", get(get_coupon_roi_analytics))
        // Batch 24: Flash Polls & Deadlock-Free P2P Wallet Transfer
        .route("/api/v1/polls", get(list_flash_polls).post(create_flash_poll))
        .route("/api/v1/polls/{id}/vote", post(vote_flash_poll))
        .route("/api/v1/wallet/transfer", post(transfer_wallet_credit))
        // Batch 25: Shipping Vouchers, Wallet Withdrawals & User Growth Analytics
        .route(
            "/api/v1/shipping-vouchers",
            get(list_shipping_vouchers).post(create_shipping_voucher),
        )
        .route(
            "/api/v1/shipping-vouchers/{id}/claim",
            post(claim_shipping_voucher),
        )
        .route(
            "/api/v1/wallet/withdrawals",
            get(list_my_withdrawals).post(request_wallet_withdrawal),
        )
        .route(
            "/api/v1/admin/withdrawals/{id}",
            patch(admin_process_withdrawal),
        )
        .route(
            "/api/v1/admin/analytics/user-growth",
            get(get_user_growth_analytics),
        )
        // Batch 26: Daily Check-In Streak, Seller KYC & Webhook Secret Rotation
        .route(
            "/api/v1/wallet/checkin",
            get(get_checkin_status).post(daily_wallet_checkin),
        )
        .route("/api/v1/seller/kyc", post(submit_shop_kyc))
        .route("/api/v1/admin/kyc", get(admin_list_kyc))
        .route("/api/v1/admin/kyc/{id}", patch(admin_review_kyc))
        .route(
            "/api/v1/seller/webhooks/{id}/rotate-secret",
            post(rotate_webhook_secret),
        )
        // Batch 27: Category Performance Analytics & Data Export DLP Logs
        .route(
            "/api/v1/admin/analytics/category-performance",
            get(get_category_performance),
        )
        .route(
            "/api/v1/admin/security/export-logs",
            get(list_data_export_logs).post(record_data_export_event),
        )
        // Batch 28: Gift Registries & Payment Methods Mix Analytics
        .route(
            "/api/v1/registries",
            get(list_my_registries).post(create_gift_registry),
        )
        .route(
            "/api/v1/registries/{id}/items",
            post(add_gift_registry_item),
        )
        .route(
            "/api/v1/registries/share/{code}",
            get(get_shared_gift_registry),
        )
        .route(
            "/api/v1/admin/analytics/payment-methods",
            get(get_payment_methods_analytics),
        )
        // Batch 30: Repeat Purchase & Buyer Retention Analytics
        .route(
            "/api/v1/admin/analytics/repeat-buyers",
            get(get_repeat_buyers_analytics),
        )
        // Batch 32: Warranty Claims, Admin Force-Revoke Sessions & Shop Quality Scorecard
        .route("/api/v1/warranties/{id}/claims", post(create_warranty_claim))
        .route("/api/v1/warranties/claims", get(list_warranty_claims))
        .route(
            "/api/v1/seller/warranty-claims/{id}",
            patch(resolve_warranty_claim),
        )
        .route(
            "/api/v1/admin/users/{id}/revoke-sessions",
            post(admin_revoke_user_sessions),
        )
        .route(
            "/api/v1/admin/analytics/shop-quality",
            get(get_shop_quality_scorecard),
        )
        // Batch 33: Audit Log Filtered Search, Saved Billing Methods & Monthly AOV Trend
        .route("/api/v1/admin/audit-logs/search", get(search_audit_logs))
        .route(
            "/api/v1/billing/methods",
            get(list_billing_methods).post(create_billing_method),
        )
        .route("/api/v1/billing/methods/{id}", delete(delete_billing_method))
        .route(
            "/api/v1/admin/analytics/aov-trend",
            get(get_monthly_aov_trend),
        )
        // Batch 34: Admin User Activity Snapshot & Geo Sales Analytics
        .route(
            "/api/v1/admin/users/{id}/activity",
            get(admin_user_activity_snapshot),
        )
        .route(
            "/api/v1/admin/analytics/geo-sales",
            get(get_geo_sales_analytics),
        )
        // Batch 35: Admin Account Hygiene & 2FA Adoption Audit
        .route(
            "/api/v1/admin/security/account-hygiene",
            get(admin_account_hygiene),
        )
        // Batch 36: SecOps Incidents Digest & Category Stock-Out Risk Report
        .route(
            "/api/v1/admin/security/incidents",
            get(admin_security_incidents),
        )
        .route(
            "/api/v1/admin/analytics/stockout-risk",
            get(get_category_stockout_risk),
        )
        // Batch 37: Webhooks TLS Audit & New vs Returning Buyer Revenue Split
        .route(
            "/api/v1/admin/security/webhooks-audit",
            get(admin_webhooks_audit),
        )
        .route(
            "/api/v1/admin/analytics/revenue-split",
            get(get_revenue_split_analytics),
        )
        // Batch 38: Refresh Tokens Summary & Order Status Funnel
        .route(
            "/api/v1/admin/security/refresh-tokens-summary",
            get(admin_refresh_tokens_summary),
        )
        .route(
            "/api/v1/admin/analytics/order-status-funnel",
            get(get_order_status_funnel),
        )
        // Batch 39 & 40: Role Distribution Audit & Top Shops 30d GMV Leaderboard
        .route(
            "/api/v1/admin/security/role-distribution",
            get(admin_role_distribution),
        )
        .route(
            "/api/v1/admin/analytics/top-shops-gmv",
            get(get_top_shops_gmv_leaderboard),
        )
}

mod admin_ops;
mod integrations;
mod analytics;
mod growth;
mod community;
mod insights;

pub use admin_ops::*;
pub use integrations::*;
pub use analytics::*;
pub use growth::*;
pub use community::*;
pub use insights::*;
