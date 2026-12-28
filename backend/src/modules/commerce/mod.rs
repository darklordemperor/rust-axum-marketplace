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

#[derive(Debug, Deserialize, IntoParams)]
pub struct AdminUsersQuery {
    pub q: Option<String>,
    pub role: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminUserDto {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub email_verified: bool,
    pub totp_enabled: bool,
    pub is_suspended: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminUserListResponse {
    pub items: Vec<AdminUserDto>,
    pub page: i64,
    pub page_size: i64,
    pub total: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserRoleRequest {
    pub role: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserSuspensionRequest {
    pub is_suspended: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VerifyShopRequest {
    pub is_verified: bool,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AuditLogDto {
    pub id: Uuid,
    pub actor_id: Uuid,
    pub actor_role: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<Uuid>,
    pub metadata: serde_json::Value,
    pub request_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[allow(clippy::too_many_arguments)]
pub async fn record_audit_log(
    pool: &sqlx::PgPool,
    actor_id: Uuid,
    actor_role: &str,
    action: &str,
    resource_type: &str,
    resource_id: Option<Uuid>,
    metadata: serde_json::Value,
    request_id: Option<&str>,
) {
    let _ = sqlx::query(
        r#"
        INSERT INTO audit_logs (id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(actor_id)
    .bind(actor_role)
    .bind(action)
    .bind(resource_type)
    .bind(resource_id)
    .bind(metadata)
    .bind(request_id)
    .execute(pool)
    .await;
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AdminShopDto {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub slug: String,
    pub status: String,
    pub is_verified: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShopStatusRequest {
    pub status: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct FlashSaleDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub original_price_cents: i64,
    pub sale_price_cents: i64,
    pub max_qty: i32,
    pub sold_qty: i32,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFlashSaleRequest {
    pub product_id: Uuid,
    pub sale_price_cents: i64,
    pub max_qty: i32,
    pub duration_hours: Option<i64>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WalletLedgerDto {
    pub id: Uuid,
    pub delta_cents: i64,
    pub delta_points: i32,
    pub reason: String,
    pub reference_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WalletResponse {
    pub balance_cents: i64,
    pub points: i32,
    pub ledger: Vec<WalletLedgerDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WalletTopupRequest {
    pub amount_cents: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CsvImportRequest {
    pub shop_id: Uuid,
    pub csv_text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CsvImportResponse {
    pub imported: usize,
    pub skipped: usize,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShipmentDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub carrier: String,
    pub tracking_number: String,
    pub stage: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SettlementDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub order_id: Uuid,
    pub kind: String,
    pub gross_cents: i64,
    pub platform_fee_cents: i64,
    pub net_payout_cents: i64,
    pub status: String,
    pub payout_reference: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub paid_out_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSettlementStatusRequest {
    pub status: String,
    pub payout_reference: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/shops",
    tag = "Commerce",
    responses((status = 200, description = "All shops for admin moderation", body = [AdminShopDto]))
)]
pub async fn admin_list_shops(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<AdminShopDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, AdminShopDto>(
        "SELECT id, owner_id, name, slug, status, is_verified, created_at FROM shops ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/shops/{id}/status",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Shop ID")),
    request_body = UpdateShopStatusRequest,
    responses((status = 200, description = "Shop moderation status updated", body = AdminShopDto))
)]
pub async fn admin_update_shop_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpdateShopStatusRequest>,
) -> Result<Json<AdminShopDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let status = payload.status.trim().to_lowercase();
    if status != "pending" && status != "active" && status != "suspended" {
        return Err(AppError::BadRequest(
            "status must be pending, active, or suspended".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, AdminShopDto>(
        r#"
        UPDATE shops SET status = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, owner_id, name, slug, status, is_verified, created_at
        "#,
    )
    .bind(&status)
    .bind(shop_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "shop.status_updated",
        "shop",
        Some(shop_id),
        serde_json::json!({ "status": status }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[utoipa::path(
    get,
    path = "/api/v1/flash-sales",
    tag = "Commerce",
    responses((status = 200, description = "Active time-boxed flash sales", body = [FlashSaleDto]))
)]
pub async fn list_flash_sales(
    State(state): State<AppState>,
) -> Result<Json<Vec<FlashSaleDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, FlashSaleDto>(
        r#"
        SELECT f.id, f.product_id, p.title AS product_title, p.price_cents AS original_price_cents,
               f.sale_price_cents, f.max_qty, f.sold_qty, f.starts_at, f.ends_at
        FROM flash_sales f
        JOIN products p ON p.id = f.product_id
        WHERE f.is_active = TRUE AND f.ends_at > NOW() AND f.sold_qty < f.max_qty
        ORDER BY f.ends_at ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    post,
    path = "/api/v1/flash-sales",
    tag = "Commerce",
    request_body = CreateFlashSaleRequest,
    responses((status = 201, description = "Flash sale created", body = FlashSaleDto))
)]
pub async fn create_flash_sale(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateFlashSaleRequest>,
) -> Result<(StatusCode, Json<FlashSaleDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT s.owner_id, p.title, p.price_cents FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(payload.product_id)
    .fetch_optional(pool)
    .await?;

    let (owner_id, product_title, original_price_cents) =
        info.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }
    if payload.sale_price_cents < 0 || payload.max_qty <= 0 {
        return Err(AppError::BadRequest(
            "sale_price_cents >= 0 and max_qty > 0 required".to_string(),
        ));
    }

    let id = Uuid::now_v7();
    let starts_at = Utc::now();
    let ends_at =
        starts_at + chrono::Duration::hours(payload.duration_hours.unwrap_or(24).clamp(1, 168));

    sqlx::query(
        r#"
        INSERT INTO flash_sales (id, product_id, sale_price_cents, max_qty, starts_at, ends_at)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(id)
    .bind(payload.product_id)
    .bind(payload.sale_price_cents)
    .bind(payload.max_qty)
    .bind(starts_at)
    .bind(ends_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(FlashSaleDto {
            id,
            product_id: payload.product_id,
            product_title,
            original_price_cents,
            sale_price_cents: payload.sale_price_cents,
            max_qty: payload.max_qty,
            sold_qty: 0,
            starts_at,
            ends_at,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/wallet",
    tag = "Commerce",
    responses((status = 200, description = "Buyer loyalty points and wallet credits", body = WalletResponse))
)]
pub async fn get_my_wallet(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WalletResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 0, 0) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    let (balance_cents, points): (i64, i32) =
        sqlx::query_as("SELECT balance_cents, points FROM wallet_accounts WHERE user_id = $1")
            .bind(auth.user_id)
            .fetch_one(pool)
            .await?;

    let ledger = sqlx::query_as::<_, WalletLedgerDto>(
        r#"
        SELECT id, delta_cents, delta_points, reason, reference_id, created_at
        FROM wallet_ledger
        WHERE user_id = $1
        ORDER BY created_at DESC
        LIMIT 30
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(WalletResponse {
        balance_cents,
        points,
        ledger,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/wallet/topup",
    tag = "Commerce",
    request_body = WalletTopupRequest,
    responses((status = 200, description = "Simulated wallet top-up", body = WalletResponse))
)]
pub async fn topup_wallet_dev(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<WalletTopupRequest>,
) -> Result<Json<WalletResponse>, AppError> {
    if state.config.is_production() {
        return Err(AppError::Forbidden(
            "dev wallet top-up is disabled in production".to_string(),
        ));
    }
    if payload.amount_cents <= 0 || payload.amount_cents > 10_000_000 {
        return Err(AppError::BadRequest(
            "amount_cents must be between 1 and 10,000,000".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, $2, 0)
        ON CONFLICT (user_id) DO UPDATE
        SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'simulated_topup')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    get_my_wallet(State(state), auth).await
}

#[utoipa::path(
    post,
    path = "/api/v1/seller/products/import-csv",
    tag = "Commerce",
    request_body = CsvImportRequest,
    responses((status = 200, description = "Bulk CSV product import summary", body = CsvImportResponse))
)]
pub async fn import_products_csv(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CsvImportRequest>,
) -> Result<Json<CsvImportResponse>, AppError> {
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

    let mut imported = 0usize;
    let mut skipped = 0usize;
    // Format: title,slug,price_cents,stock,description
    for (idx, line) in payload.csv_text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (idx == 0 && trimmed.to_lowercase().starts_with("title,")) {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(',').map(str::trim).collect();
        if cols.len() < 4 {
            skipped += 1;
            continue;
        }
        let Ok(price_cents) = cols[2].parse::<i64>() else {
            skipped += 1;
            continue;
        };
        let Ok(stock) = cols[3].parse::<i32>() else {
            skipped += 1;
            continue;
        };
        let desc = cols.get(4).copied().unwrap_or("");
        let res = sqlx::query(
            r#"
            INSERT INTO products (id, shop_id, title, slug, description, price_cents, currency, stock)
            VALUES ($1, $2, $3, $4, $5, $6, 'THB', $7)
            ON CONFLICT (shop_id, slug) DO UPDATE
            SET title = EXCLUDED.title, price_cents = EXCLUDED.price_cents, stock = EXCLUDED.stock, updated_at = NOW()
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(payload.shop_id)
        .bind(cols[0])
        .bind(cols[1].to_lowercase())
        .bind(desc)
        .bind(price_cents)
        .bind(stock)
        .execute(pool)
        .await;

        if res.is_ok() {
            imported += 1;
        } else {
            skipped += 1;
        }
    }

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    Ok(Json(CsvImportResponse { imported, skipped }))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/orders/export-csv",
    tag = "Commerce",
    responses((status = 200, description = "CSV export of seller orders"))
)]
pub async fn export_orders_csv(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows: Vec<(Uuid, String, i64, String, String, DateTime<Utc>)> = sqlx::query_as(
        r#"
        SELECT o.id, s.name, o.subtotal_cents, TRIM(o.currency), o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY o.created_at DESC
        LIMIT 500
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    let mut csv = String::from("order_id,shop_name,subtotal_cents,currency,status,created_at\n");
    for (id, shop, sub, cur, st, dt) in rows {
        csv.push_str(&format!(
            "{id},{},{sub},{},{},{}\n",
            crate::modules::catalog::escape_csv_cell(&shop),
            crate::modules::catalog::escape_csv_cell(&cur),
            crate::modules::catalog::escape_csv_cell(&st),
            dt.to_rfc3339()
        ));
    }

    Ok(([(CONTENT_TYPE, "text/csv; charset=utf-8")], csv))
}

#[utoipa::path(
    get,
    path = "/api/v1/orders/{id}/shipment",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Order ID")),
    responses((status = 200, description = "Order parcel tracking shipment", body = ShipmentDto))
)]
pub async fn get_order_shipment(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<ShipmentDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ShipmentDto>(
        "SELECT id, order_id, carrier, tracking_number, stage, updated_at FROM shipments WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shipment not created yet (ship order first)".to_string()))?;

    Ok(Json(row))
}

pub fn next_parcel_stage(stage: &str) -> Option<&'static str> {
    match stage {
        "packed" => Some("in_transit"),
        "in_transit" => Some("out_for_delivery"),
        "out_for_delivery" => Some("delivered"),
        _ => None,
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/seller/orders/{id}/shipment/advance",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Order ID")),
    responses((status = 200, description = "Simulated carrier moved parcel to next stage", body = ShipmentDto))
)]
pub async fn advance_order_shipment(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<ShipmentDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let current = sqlx::query_as::<_, ShipmentDto>(
        "SELECT id, order_id, carrier, tracking_number, stage, updated_at FROM shipments WHERE order_id = $1 FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("shipment not found".to_string()))?;

    let Some(next) = next_parcel_stage(&current.stage) else {
        return Ok(Json(current));
    };

    let updated = sqlx::query_as::<_, ShipmentDto>(
        "UPDATE shipments SET stage = $1, updated_at = NOW() WHERE id = $2 RETURNING id, order_id, carrier, tracking_number, stage, updated_at",
    )
    .bind(next)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;

    if next == "delivered" {
        sqlx::query("UPDATE orders SET status = 'delivered', updated_at = NOW() WHERE id = $1")
            .bind(order_id)
            .execute(&mut *tx)
            .await?;

        // Auto-create settlement (5% platform fee) + award buyer loyalty points (1 pt per 10 THB)
        let order_info: (Uuid, Uuid, i64) =
            sqlx::query_as("SELECT shop_id, buyer_id, subtotal_cents FROM orders WHERE id = $1")
                .bind(order_id)
                .fetch_one(&mut *tx)
                .await?;
        let fee = (order_info.2 * 5) / 100;
        let net = order_info.2 - fee;

        sqlx::query(
            r#"
            INSERT INTO settlements (id, shop_id, order_id, kind, gross_cents, platform_fee_cents, net_payout_cents, status)
            VALUES ($1, $2, $3, 'order_payout', $4, $5, $6, 'pending')
            ON CONFLICT (order_id, kind) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(order_info.0)
        .bind(order_id)
        .bind(order_info.2)
        .bind(fee)
        .bind(net)
        .execute(&mut *tx)
        .await?;

        let earned_pts = ((order_info.2 / 1000) as i32).max(1);
        sqlx::query(
            r#"
            INSERT INTO wallet_accounts (user_id, balance_cents, points)
            VALUES ($1, 0, $2)
            ON CONFLICT (user_id) DO UPDATE SET points = wallet_accounts.points + EXCLUDED.points, updated_at = NOW()
            "#,
        )
        .bind(order_info.1)
        .bind(earned_pts)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason, reference_id) VALUES ($1, $2, 0, $3, 'order_delivered_points', $4)",
        )
        .bind(Uuid::now_v7())
        .bind(order_info.1)
        .bind(earned_pts)
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(Json(updated))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/settlements",
    tag = "Commerce",
    responses((status = 200, description = "Seller payout settlements and platform commission ledger", body = [SettlementDto]))
)]
pub async fn list_seller_settlements(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SettlementDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SettlementDto>(
        r#"
        SELECT st.id, st.shop_id, s.name AS shop_name, st.order_id, st.kind,
               st.gross_cents, st.platform_fee_cents, st.net_payout_cents, st.status,
               st.payout_reference, st.approved_at, st.paid_out_at, st.created_at
        FROM settlements st
        JOIN shops s ON s.id = st.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY st.created_at DESC
        LIMIT 100
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/settlements/export-csv",
    tag = "Commerce",
    responses((status = 200, description = "Downloadable CSV payout statement for seller"))
)]
pub async fn export_settlements_csv(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SettlementDto>(
        r#"
        SELECT st.id, st.shop_id, s.name AS shop_name, st.order_id, st.kind,
               st.gross_cents, st.platform_fee_cents, st.net_payout_cents, st.status,
               st.payout_reference, st.approved_at, st.paid_out_at, st.created_at
        FROM settlements st
        JOIN shops s ON s.id = st.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY st.created_at DESC
        LIMIT 500
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    let mut out = String::from(
        "settlement_id,shop_name,order_id,kind,gross_cents,platform_fee_cents,net_payout_cents,status,payout_reference,created_at\n",
    );
    for r in rows {
        let shop = r.shop_name.replace(',', " ");
        let pref = r.payout_reference.unwrap_or_default().replace(',', " ");
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            r.id,
            shop,
            r.order_id,
            r.kind,
            r.gross_cents,
            r.platform_fee_cents,
            r.net_payout_cents,
            r.status,
            pref,
            r.created_at.to_rfc3339()
        ));
    }

    Ok(([(CONTENT_TYPE, "text/csv; charset=utf-8")], out))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/settlements",
    tag = "Commerce",
    responses((status = 200, description = "All platform settlements for admin payout operations", body = [SettlementDto]))
)]
pub async fn admin_list_settlements(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SettlementDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SettlementDto>(
        r#"
        SELECT st.id, st.shop_id, s.name AS shop_name, st.order_id, st.kind,
               st.gross_cents, st.platform_fee_cents, st.net_payout_cents, st.status,
               st.payout_reference, st.approved_at, st.paid_out_at, st.created_at
        FROM settlements st
        JOIN shops s ON s.id = st.shop_id
        ORDER BY st.created_at DESC
        LIMIT 200
        "#,
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

pub fn is_valid_settlement_transition(current: &str, next: &str) -> bool {
    matches!(
        (current, next),
        ("pending", "approved") | ("approved", "paid_out") | ("pending", "paid_out")
    )
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/settlements/{id}/status",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Settlement ID")),
    request_body = UpdateSettlementStatusRequest,
    responses((status = 200, description = "Settlement payout status updated", body = SettlementDto))
)]
pub async fn admin_update_settlement_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(settlement_id): Path<Uuid>,
    Json(payload): Json<UpdateSettlementStatusRequest>,
) -> Result<Json<SettlementDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let next_status = payload.status.trim().to_lowercase();
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let current: Option<String> =
        sqlx::query_scalar("SELECT status FROM settlements WHERE id = $1")
            .bind(settlement_id)
            .fetch_optional(pool)
            .await?;

    let current_status =
        current.ok_or_else(|| AppError::NotFound("settlement not found".to_string()))?;

    if !is_valid_settlement_transition(&current_status, &next_status) {
        return Err(AppError::BadRequest(format!(
            "cannot transition settlement from '{current_status}' to '{next_status}'"
        )));
    }

    let payout_ref = payload
        .payout_reference
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            if next_status == "paid_out" {
                Some(format!(
                    "PAYOUT-{}",
                    settlement_id.simple().to_string()[..10].to_uppercase()
                ))
            } else {
                None
            }
        });

    sqlx::query(
        r#"
        UPDATE settlements
        SET status = $1,
            payout_reference = COALESCE($2, payout_reference),
            approved_at = CASE WHEN $1 = 'approved' THEN COALESCE(approved_at, NOW()) ELSE approved_at END,
            paid_out_at = CASE WHEN $1 = 'paid_out' THEN COALESCE(paid_out_at, NOW()) ELSE paid_out_at END
        WHERE id = $3
        "#,
    )
    .bind(&next_status)
    .bind(&payout_ref)
    .bind(settlement_id)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, SettlementDto>(
        r#"
        SELECT st.id, st.shop_id, s.name AS shop_name, st.order_id, st.kind,
               st.gross_cents, st.platform_fee_cents, st.net_payout_cents, st.status,
               st.payout_reference, st.approved_at, st.paid_out_at, st.created_at
        FROM settlements st
        JOIN shops s ON s.id = st.shop_id
        WHERE st.id = $1
        "#,
    )
    .bind(settlement_id)
    .fetch_one(pool)
    .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "settlement.status_updated",
        "settlement",
        Some(settlement_id),
        serde_json::json!({ "status": next_status, "payout_reference": payout_ref }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize)]
pub struct AuditLogsQuery {
    pub action: Option<String>,
    pub actor_role: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/audit-logs",
    tag = "Commerce",
    responses((status = 200, description = "Immutable admin and seller activity audit log", body = [AuditLogDto]))
)]
pub async fn admin_list_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AuditLogsQuery>,
) -> Result<Json<Vec<AuditLogDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let action_like = query
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let role_filter = query
        .actor_role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let rows = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        WHERE ($1::text IS NULL OR action ILIKE $1)
          AND ($2::text IS NULL OR actor_role = $2)
        ORDER BY created_at DESC
        LIMIT 100
        "#,
    )
    .bind(&action_like)
    .bind(&role_filter)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn export_audit_logs_csv(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        ORDER BY created_at DESC
        LIMIT 1000
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let mut csv = String::from("id,actor_id,actor_role,action,resource_type,resource_id,created_at\n");
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            r.id,
            r.actor_id,
            crate::modules::catalog::escape_csv_cell(&r.actor_role),
            crate::modules::catalog::escape_csv_cell(&r.action),
            crate::modules::catalog::escape_csv_cell(&r.resource_type),
            r.resource_id.map(|u| u.to_string()).unwrap_or_default(),
            r.created_at.to_rfc3339()
        ));
    }

    Ok((
        [
            (CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"audit-logs.csv\"",
            ),
        ],
        csv,
    ))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopWebhookDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub target_url: String,
    pub events: Vec<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShopWebhookRequest {
    pub shop_id: Uuid,
    pub target_url: String,
    pub signing_secret: String,
    pub events: Option<Vec<String>>,
}

pub fn sign_outbound_webhook(secret: &str, body: &[u8]) -> String {
    format!(
        "sha256={}",
        crate::modules::orders::compute_hmac_sha256_hex(secret.as_bytes(), body)
    )
}

pub async fn list_shop_webhooks(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopWebhookDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopWebhookDto>(
        r#"
        SELECT w.id, w.shop_id, w.target_url, w.events, w.is_active, w.created_at
        FROM shop_webhooks w
        JOIN shops s ON s.id = w.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY w.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shop_webhook(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShopWebhookRequest>,
) -> Result<(StatusCode, Json<ShopWebhookDto>), AppError> {
    auth.require_seller_or_admin()?;
    let target_url = payload.target_url.trim().to_string();
    if !target_url.starts_with("http://") && !target_url.starts_with("https://") {
        return Err(AppError::BadRequest(
            "target_url must start with http:// or https://".to_string(),
        ));
    }
    if payload.signing_secret.trim().len() < 12 {
        return Err(AppError::BadRequest(
            "signing_secret must be at least 12 characters".to_string(),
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

    let events = payload
        .events
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| vec!["order.created".to_string(), "order.shipped".to_string()]);

    let dto = sqlx::query_as::<_, ShopWebhookDto>(
        r#"
        INSERT INTO shop_webhooks (id, shop_id, target_url, signing_secret, events)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, shop_id, target_url, events, is_active, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&target_url)
    .bind(payload.signing_secret.trim())
    .bind(&events)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_shop_webhook(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(webhook_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        DELETE FROM shop_webhooks w
        USING shops s
        WHERE w.shop_id = s.id
          AND w.id = $1
          AND (s.owner_id = $2 OR $3 = 'admin')
        "#,
    )
    .bind(webhook_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WebhookDeliveryDto {
    pub id: Uuid,
    pub webhook_id: Uuid,
    pub event_type: String,
    pub status_code: Option<i32>,
    pub latency_ms: i32,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn list_webhook_deliveries(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(webhook_id): Path<Uuid>,
) -> Result<Json<Vec<WebhookDeliveryDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WebhookDeliveryDto>(
        r#"
        SELECT d.id, d.webhook_id, d.event_type, d.status_code, d.latency_ms, d.error_message, d.created_at
        FROM webhook_deliveries d
        JOIN shop_webhooks w ON w.id = d.webhook_id
        JOIN shops s ON s.id = w.shop_id
        WHERE d.webhook_id = $1 AND (s.owner_id = $2 OR $3 = 'admin')
        ORDER BY d.created_at DESC
        LIMIT 30
        "#,
    )
    .bind(webhook_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn test_shop_webhook(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(webhook_id): Path<Uuid>,
) -> Result<Json<WebhookDeliveryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT s.owner_id, w.target_url, w.signing_secret FROM shop_webhooks w JOIN shops s ON s.id = w.shop_id WHERE w.id = $1",
    )
    .bind(webhook_id)
    .fetch_optional(pool)
    .await?;
    let (owner_id, target_url, secret) =
        row.ok_or_else(|| AppError::NotFound("webhook not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this webhook".to_string(),
        ));
    }

    let body = serde_json::json!({
        "event": "webhook.test",
        "webhook_id": webhook_id,
        "timestamp": Utc::now().to_rfc3339()
    })
    .to_string();
    let sig = sign_outbound_webhook(&secret, body.as_bytes());
    let started = std::time::Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_default();

    let (status_code, error_message) = match client
        .post(&target_url)
        .header("Content-Type", "application/json")
        .header("X-Marketplace-Event", "webhook.test")
        .header("X-Marketplace-Signature", sig)
        .body(body)
        .send()
        .await
    {
        Ok(resp) => (Some(i32::from(resp.status().as_u16())), None),
        Err(err) => (None, Some(err.to_string())),
    };
    let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;

    let delivery = sqlx::query_as::<_, WebhookDeliveryDto>(
        r#"
        INSERT INTO webhook_deliveries (id, webhook_id, event_type, status_code, latency_ms, error_message)
        VALUES ($1, $2, 'webhook.test', $3, $4, $5)
        RETURNING id, webhook_id, event_type, status_code, latency_ms, error_message, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(webhook_id)
    .bind(status_code)
    .bind(latency_ms)
    .bind(&error_message)
    .fetch_one(pool)
    .await?;

    let succeeded = status_code.is_some_and(|c| (200..300).contains(&c));
    record_webhook_delivery_outcome(pool, webhook_id, succeeded).await;

    Ok(Json(delivery))
}

/// Replay a failed or past webhook delivery on demand.
pub async fn retry_webhook_delivery(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(delivery_id): Path<Uuid>,
) -> Result<Json<WebhookDeliveryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        r#"
        SELECT d.webhook_id, s.owner_id, d.event_type, w.target_url, w.signing_secret
        FROM webhook_deliveries d
        JOIN shop_webhooks w ON w.id = d.webhook_id
        JOIN shops s ON s.id = w.shop_id
        WHERE d.id = $1
        "#,
    )
    .bind(delivery_id)
    .fetch_optional(pool)
    .await?;

    let (webhook_id, owner_id, event_type, target_url, secret) =
        row.ok_or_else(|| AppError::NotFound("webhook delivery not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this webhook delivery".to_string(),
        ));
    }

    let body = serde_json::json!({
        "event": event_type,
        "replayed_from_delivery_id": delivery_id,
        "timestamp": Utc::now().to_rfc3339()
    })
    .to_string();
    let sig = sign_outbound_webhook(&secret, body.as_bytes());
    let started = std::time::Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_default();

    let (status_code, error_message) = match client
        .post(&target_url)
        .header("Content-Type", "application/json")
        .header("X-Marketplace-Event", &event_type)
        .header("X-Marketplace-Signature", sig)
        .body(body)
        .send()
        .await
    {
        Ok(resp) => (Some(i32::from(resp.status().as_u16())), None),
        Err(err) => (None, Some(err.to_string())),
    };
    let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;

    let delivery = sqlx::query_as::<_, WebhookDeliveryDto>(
        r#"
        INSERT INTO webhook_deliveries (id, webhook_id, event_type, status_code, latency_ms, error_message)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, webhook_id, event_type, status_code, latency_ms, error_message, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(webhook_id)
    .bind(&event_type)
    .bind(status_code)
    .bind(latency_ms)
    .bind(&error_message)
    .fetch_one(pool)
    .await?;

    let succeeded = status_code.is_some_and(|c| (200..300).contains(&c));
    record_webhook_delivery_outcome(pool, webhook_id, succeeded).await;

    Ok(Json(delivery))
}

async fn record_webhook_delivery_outcome(pool: &sqlx::PgPool, webhook_id: Uuid, succeeded: bool) {
    if succeeded {
        let _ = sqlx::query("UPDATE shop_webhooks SET consecutive_failures = 0 WHERE id = $1")
            .bind(webhook_id)
            .execute(pool)
            .await;
    } else {
        let _ = sqlx::query(
            r#"
            UPDATE shop_webhooks
            SET consecutive_failures = consecutive_failures + 1,
                is_active = CASE WHEN consecutive_failures + 1 >= 5 THEN FALSE ELSE is_active END
            WHERE id = $1
            "#,
        )
        .bind(webhook_id)
        .execute(pool)
        .await;
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftCardRequest {
    pub amount_cents: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftCardDto {
    pub code: String,
    pub initial_cents: i64,
    pub remaining_cents: i64,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RedeemGiftCardRequest {
    pub code: String,
}

pub async fn create_gift_card(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftCardRequest>,
) -> Result<(StatusCode, Json<GiftCardDto>), AppError> {
    if payload.amount_cents < 10_000 || payload.amount_cents > 5_000_000 {
        return Err(AppError::BadRequest(
            "amount_cents must be between 10,000 (100 THB) and 5,000,000 (50,000 THB)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let raw = Uuid::now_v7().simple().to_string().to_uppercase();
    let code = format!("GIFT-{}-{}", &raw[raw.len() - 8..raw.len() - 4], &raw[raw.len() - 4..]);
    let expires_at = Utc::now() + chrono::Duration::days(365);

    let dto = sqlx::query_as::<_, GiftCardDto>(
        r#"
        INSERT INTO gift_cards (code, initial_cents, remaining_cents, created_by, expires_at)
        VALUES ($1, $2, $2, $3, $4)
        RETURNING code, initial_cents, remaining_cents, expires_at, created_at
        "#,
    )
    .bind(&code)
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn redeem_gift_card(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RedeemGiftCardRequest>,
) -> Result<Json<WalletResponse>, AppError> {
    let code = payload.code.trim().to_uppercase();
    if code.len() < 6 {
        return Err(AppError::BadRequest("invalid gift card code".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i64, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT remaining_cents, expires_at, redeemed_at FROM gift_cards WHERE UPPER(code) = $1 FOR UPDATE",
    )
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;

    let (remaining_cents, expires_at, redeemed_at) =
        row.ok_or_else(|| AppError::NotFound("gift card not found".to_string()))?;
    if redeemed_at.is_some() || remaining_cents <= 0 {
        return Err(AppError::Conflict(
            "gift card has already been redeemed".to_string(),
        ));
    }
    if expires_at < Utc::now() {
        return Err(AppError::BadRequest("gift card has expired".to_string()));
    }

    sqlx::query(
        "UPDATE gift_cards SET remaining_cents = 0, redeemed_by = $2, redeemed_at = NOW() WHERE UPPER(code) = $1",
    )
    .bind(&code)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, $2, 0)
        ON CONFLICT (user_id)
        DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(remaining_cents)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'gift_card_redeem')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(remaining_cents)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "gift_card.redeemed",
        "gift_card",
        None,
        serde_json::json!({ "code": code, "amount_cents": remaining_cents }),
        None,
    )
    .await;

    get_my_wallet(State(state), auth).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ApiKeyDto {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub scopes: Option<Vec<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedApiKeyResponse {
    pub id: Uuid,
    pub name: String,
    pub key_prefix: String,
    pub raw_key: String,
    pub scopes: Vec<String>,
}

pub async fn list_api_keys(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ApiKeyDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ApiKeyDto>(
        "SELECT id, name, key_prefix, scopes, last_used_at, created_at FROM api_keys WHERE user_id = $1 AND revoked_at IS NULL ORDER BY created_at DESC",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_api_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateApiKeyRequest>,
) -> Result<(StatusCode, Json<CreatedApiKeyResponse>), AppError> {
    auth.require_seller_or_admin()?;
    let name = payload.name.trim().to_string();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "API key name must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let raw_key = format!(
        "mk_live_{}{}",
        Uuid::now_v7().simple(),
        Uuid::now_v7().simple()
    );
    let key_prefix = raw_key[..16].to_string();
    let key_hash = crate::auth::hash_refresh_token(&raw_key);
    let scopes = payload
        .scopes
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| vec!["read:orders".to_string(), "write:products".to_string()]);
    let id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO api_keys (id, user_id, name, key_prefix, key_hash, scopes) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&name)
    .bind(&key_prefix)
    .bind(&key_hash)
    .bind(&scopes)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "api_key.created",
        "api_key",
        Some(id),
        serde_json::json!({ "name": name, "prefix": key_prefix }),
        None,
    )
    .await;

    Ok((
        StatusCode::CREATED,
        Json(CreatedApiKeyResponse {
            id,
            name,
            key_prefix,
            raw_key,
            scopes,
        }),
    ))
}

pub async fn revoke_api_key(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(key_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE id = $1 AND user_id = $2")
        .bind(key_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

/// Non-blocking HMAC-SHA256 outbound webhook dispatcher for real shop events (`order.created`, `order.shipped`).
pub fn dispatch_shop_webhooks(
    pool: sqlx::PgPool,
    shop_id: Uuid,
    event_type: &'static str,
    payload: serde_json::Value,
) {
    tokio::spawn(async move {
        let rows: Vec<(Uuid, String, String)> = match sqlx::query_as(
            "SELECT id, target_url, signing_secret FROM shop_webhooks WHERE shop_id = $1 AND is_active = TRUE AND $2 = ANY(events)",
        )
        .bind(shop_id)
        .bind(event_type)
        .fetch_all(&pool)
        .await
        {
            Ok(r) => r,
            Err(_) => return,
        };
        if rows.is_empty() {
            return;
        }
        let body = serde_json::json!({
            "event": event_type,
            "shop_id": shop_id,
            "timestamp": Utc::now().to_rfc3339(),
            "data": payload
        })
        .to_string();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap_or_default();

        for (wh_id, target_url, secret) in rows {
            let sig = sign_outbound_webhook(&secret, body.as_bytes());
            let started = std::time::Instant::now();
            let (status_code, error_message) = match client
                .post(&target_url)
                .header("Content-Type", "application/json")
                .header("X-Marketplace-Event", event_type)
                .header("X-Marketplace-Signature", sig)
                .body(body.clone())
                .send()
                .await
            {
                Ok(resp) => (Some(i32::from(resp.status().as_u16())), None),
                Err(err) => (None, Some(err.to_string())),
            };
            let latency_ms = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
            let _ = sqlx::query(
                "INSERT INTO webhook_deliveries (id, webhook_id, event_type, status_code, latency_ms, error_message) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::now_v7())
            .bind(wh_id)
            .bind(event_type)
            .bind(status_code)
            .bind(latency_ms)
            .bind(error_message)
            .execute(&pool)
            .await;

            let succeeded = status_code.is_some_and(|c| (200..300).contains(&c));
            record_webhook_delivery_outcome(&pool, wh_id, succeeded).await;
        }
    });
}

/// Auto-expires ended flash sales/coupons and prunes expired shared carts & stale refresh tokens.
pub async fn run_hygiene_cleanup_once(pool: &sqlx::PgPool) -> Result<(u64, u64, u64), AppError> {
    let expired_promos = sqlx::query(
        "UPDATE flash_sales SET is_active = FALSE WHERE is_active = TRUE AND ends_at < NOW()",
    )
    .execute(pool)
    .await?
    .rows_affected()
        + sqlx::query(
            "UPDATE coupons SET is_active = FALSE WHERE is_active = TRUE AND expires_at IS NOT NULL AND expires_at < NOW()",
        )
        .execute(pool)
        .await?
        .rows_affected();

    let pruned_carts = sqlx::query("DELETE FROM shared_carts WHERE expires_at < NOW()")
        .execute(pool)
        .await?
        .rows_affected();

    let pruned_tokens = sqlx::query(
        "DELETE FROM refresh_tokens WHERE (revoked_at IS NOT NULL AND revoked_at < NOW() - INTERVAL '7 days') OR expires_at < NOW() - INTERVAL '7 days'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    Ok((expired_promos, pruned_carts, pruned_tokens))
}

pub fn spawn_hygiene_worker(
    state: AppState,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(600));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("hygiene worker stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {}
            }
            let Some(pool) = &state.db else {
                continue;
            };
            if let Ok((p, c, t)) = run_hygiene_cleanup_once(pool).await
                && (p + c + t) > 0
            {
                tracing::info!(
                    expired_promos = p,
                    pruned_carts = c,
                    pruned_tokens = t,
                    "hygiene cleanup completed"
                );
            }
        }
    })
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    tag = "Commerce",
    params(AdminUsersQuery),
    responses((status = 200, description = "Paginated admin user directory", body = AdminUserListResponse))
)]
pub async fn admin_list_users(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<AdminUsersQuery>,
) -> Result<Json<AdminUserListResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let q_like = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let role_filter = query
        .role
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let items = sqlx::query_as::<_, AdminUserDto>(
        r#"
        SELECT id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        FROM users
        WHERE ($1::text IS NULL OR email ILIKE $1 OR display_name ILIKE $1)
          AND ($2::text IS NULL OR role = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&q_like)
    .bind(&role_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM users
        WHERE ($1::text IS NULL OR email ILIKE $1 OR display_name ILIKE $1)
          AND ($2::text IS NULL OR role = $2)
        "#,
    )
    .bind(&q_like)
    .bind(&role_filter)
    .fetch_one(pool)
    .await?;

    Ok(Json(AdminUserListResponse {
        items,
        page,
        page_size,
        total,
    }))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{id}/role",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "User ID")),
    request_body = UpdateUserRoleRequest,
    responses((status = 200, description = "User role updated", body = AdminUserDto))
)]
pub async fn admin_update_user_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
    Json(payload): Json<UpdateUserRoleRequest>,
) -> Result<Json<AdminUserDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let role = payload.role.trim().to_lowercase();
    if role != "buyer" && role != "seller" && role != "admin" {
        return Err(AppError::BadRequest(
            "role must be buyer, seller, or admin".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, AdminUserDto>(
        r#"
        UPDATE users SET role = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        "#,
    )
    .bind(&role)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "user.role_updated",
        "user",
        Some(user_id),
        serde_json::json!({ "role": role }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/users/{id}/suspend",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "User ID")),
    request_body = UpdateUserSuspensionRequest,
    responses((status = 200, description = "User suspension status updated", body = AdminUserDto))
)]
pub async fn admin_update_user_suspension(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(user_id): Path<Uuid>,
    Json(payload): Json<UpdateUserSuspensionRequest>,
) -> Result<Json<AdminUserDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    if user_id == auth.user_id && payload.is_suspended {
        return Err(AppError::BadRequest(
            "admins cannot suspend their own account".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, AdminUserDto>(
        r#"
        UPDATE users SET is_suspended = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, email, display_name, role, email_verified, totp_enabled, is_suspended, created_at
        "#,
    )
    .bind(payload.is_suspended)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    if payload.is_suspended {
        let _ = sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .execute(pool)
        .await;
    }

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        if payload.is_suspended {
            "user.suspended"
        } else {
            "user.unsuspended"
        },
        "user",
        Some(user_id),
        serde_json::json!({ "is_suspended": payload.is_suspended }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[utoipa::path(
    patch,
    path = "/api/v1/admin/shops/{id}/verify",
    tag = "Commerce",
    params(("id" = Uuid, Path, description = "Shop ID")),
    request_body = VerifyShopRequest,
    responses((status = 200, description = "Shop verification badge updated", body = AdminShopDto))
)]
pub async fn admin_verify_shop(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<VerifyShopRequest>,
) -> Result<Json<AdminShopDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, AdminShopDto>(
        r#"
        UPDATE shops SET is_verified = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING id, owner_id, name, slug, status, is_verified, created_at
        "#,
    )
    .bind(payload.is_verified)
    .bind(shop_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        if payload.is_verified {
            "shop.verified"
        } else {
            "shop.unverified"
        },
        "shop",
        Some(shop_id),
        serde_json::json!({ "is_verified": payload.is_verified }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordAnalyticsEventRequest {
    pub session_id: String,
    /// `"view_product" | "add_to_cart" | "checkout_started" | "order_paid"`
    pub event_type: String,
    pub product_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    #[serde(default)]
    pub value_cents: i64,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryGmvDto {
    pub category_name: String,
    pub orders_count: i64,
    pub gmv_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FunnelAnalyticsDto {
    pub views: i64,
    pub add_to_carts: i64,
    pub checkouts_started: i64,
    pub orders_paid: i64,
    pub conversion_rate_pct: f64,
    pub average_order_value_cents: i64,
    pub repeat_buyer_rate_pct: f64,
    pub top_categories: Vec<CategoryGmvDto>,
}

pub async fn record_analytics_event(
    State(state): State<AppState>,
    Json(payload): Json<RecordAnalyticsEventRequest>,
) -> Result<StatusCode, AppError> {
    let ev = payload.event_type.trim().to_lowercase();
    if !matches!(
        ev.as_str(),
        "view_product" | "add_to_cart" | "checkout_started" | "order_paid"
    ) {
        return Err(AppError::BadRequest(
            "event_type must be view_product, add_to_cart, checkout_started, or order_paid"
                .to_string(),
        ));
    }
    let session = payload.session_id.trim();
    if session.is_empty() || session.len() > 128 {
        return Err(AppError::BadRequest(
            "session_id is required (1..128 chars)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO analytics_events (id, session_id, event_type, product_id, order_id, value_cents)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(session)
    .bind(&ev)
    .bind(payload.product_id)
    .bind(payload.order_id)
    .bind(payload.value_cents.max(0))
    .execute(pool)
    .await?;

    Ok(StatusCode::CREATED)
}

#[derive(Debug, Deserialize)]
pub struct FunnelQuery {
    pub days: Option<i64>,
}

pub async fn get_analytics_funnel(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<FunnelQuery>,
) -> Result<Json<FunnelAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let days = query.days.unwrap_or(30).clamp(1, 365);

    let views: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'view_product' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let add_to_carts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'add_to_cart' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let checkouts_started: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM analytics_events WHERE event_type = 'checkout_started' AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;
    let orders_paid: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;

    let average_order_value_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(AVG(subtotal_cents)::BIGINT, 0) FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - ($1 || ' days')::interval",
    )
    .bind(days)
    .fetch_one(&pool)
    .await?;

    let total_buyers: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT buyer_id) FROM orders WHERE status NOT IN ('cancelled', 'refunded')",
    )
    .fetch_one(&pool)
    .await?;
    let repeat_buyers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT buyer_id FROM orders WHERE status NOT IN ('cancelled', 'refunded') GROUP BY buyer_id HAVING COUNT(*) >= 2) sub",
    )
    .fetch_one(&pool)
    .await?;

    let top_categories = sqlx::query_as::<_, CategoryGmvDto>(
        r#"
        SELECT COALESCE(c.name, 'Uncategorized') AS category_name,
               COUNT(DISTINCT oi.order_id) AS orders_count,
               COALESCE(SUM(oi.unit_price_cents * oi.quantity), 0)::BIGINT AS gmv_cents
        FROM order_items oi
        JOIN orders o ON o.id = oi.order_id
        JOIN products p ON p.id = oi.product_id
        LEFT JOIN categories c ON c.id = p.category_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
        GROUP BY COALESCE(c.name, 'Uncategorized')
        ORDER BY gmv_cents DESC
        LIMIT 6
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let conversion_rate_pct = if views > 0 {
        ((orders_paid as f64 / views as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };
    let repeat_buyer_rate_pct = if total_buyers > 0 {
        ((repeat_buyers as f64 / total_buyers as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(FunnelAnalyticsDto {
        views,
        add_to_carts,
        checkouts_started,
        orders_paid,
        conversion_rate_pct,
        average_order_value_cents,
        repeat_buyer_rate_pct,
        top_categories,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoyaltyTierDto {
    pub tier: &'static str,
    pub cashback_pct: i32,
    pub lifetime_spend_cents: i64,
    pub next_tier: Option<&'static str>,
    pub cents_to_next_tier: i64,
}

/// Computes Buyer Loyalty Tier (Bronze / Silver / Gold / Platinum) from lifetime completed spend.
pub async fn get_my_loyalty_tier(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<LoyaltyTierDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let lifetime_spend_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(subtotal_cents), 0)::BIGINT FROM orders WHERE buyer_id = $1 AND status IN ('paid', 'processing', 'shipped', 'delivered')",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let (tier, cashback_pct, next_tier, threshold) = if lifetime_spend_cents >= 5_000_000 {
        ("Platinum", 5, None, 5_000_000i64)
    } else if lifetime_spend_cents >= 1_500_000 {
        ("Gold", 3, Some("Platinum"), 5_000_000i64)
    } else if lifetime_spend_cents >= 300_000 {
        ("Silver", 2, Some("Gold"), 1_500_000i64)
    } else {
        ("Bronze", 1, Some("Silver"), 300_000i64)
    };

    let cents_to_next_tier = if next_tier.is_some() {
        (threshold - lifetime_spend_cents).max(0)
    } else {
        0
    };

    Ok(Json(LoyaltyTierDto {
        tier,
        cashback_pct,
        lifetime_spend_cents,
        next_tier,
        cents_to_next_tier,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyCohortDto {
    pub cohort_month: String,
    pub new_buyers: i64,
    pub repeat_buyers: i64,
    pub retention_pct: f64,
    pub monthly_gmv_cents: i64,
}

/// Monthly Buyer Cohort Retention & GMV analytics.
pub async fn get_monthly_cohorts(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyCohortDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawCohort {
        cohort_month: String,
        new_buyers: i64,
        repeat_buyers: i64,
        monthly_gmv_cents: i64,
    }

    let rows = sqlx::query_as::<_, RawCohort>(
        r#"
        WITH buyer_stats AS (
            SELECT
                buyer_id,
                TO_CHAR(DATE_TRUNC('month', MIN(created_at)), 'YYYY-MM') AS cohort_month,
                COUNT(*) AS order_cnt,
                COALESCE(SUM(subtotal_cents), 0)::BIGINT AS total_cents
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        )
        SELECT
            cohort_month,
            COUNT(*)::BIGINT AS new_buyers,
            COUNT(*) FILTER (WHERE order_cnt >= 2)::BIGINT AS repeat_buyers,
            COALESCE(SUM(total_cents), 0)::BIGINT AS monthly_gmv_cents
        FROM buyer_stats
        GROUP BY cohort_month
        ORDER BY cohort_month DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let retention_pct = if r.new_buyers > 0 {
                ((r.repeat_buyers as f64 / r.new_buyers as f64) * 10_000.0).round() / 100.0
            } else {
                0.0
            };
            MonthlyCohortDto {
                cohort_month: r.cohort_month,
                new_buyers: r.new_buyers,
                repeat_buyers: r.repeat_buyers,
                retention_pct,
                monthly_gmv_cents: r.monthly_gmv_cents,
            }
        })
        .collect();

    Ok(Json(out))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct IpRuleDto {
    pub id: Uuid,
    pub ip_address: String,
    pub action: String,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateIpRuleRequest {
    pub ip_address: String,
    #[serde(default = "default_ip_action")]
    pub action: String,
    #[serde(default)]
    pub reason: String,
}

fn default_ip_action() -> String {
    "block".to_string()
}

pub async fn list_ip_rules(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<IpRuleDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, IpRuleDto>(
        "SELECT id, ip_address, action, reason, created_at FROM ip_rules ORDER BY created_at DESC LIMIT 100",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_ip_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateIpRuleRequest>,
) -> Result<(StatusCode, Json<IpRuleDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let ip = payload.ip_address.trim().to_string();
    if ip.is_empty() || ip.len() > 64 {
        return Err(AppError::BadRequest("invalid ip_address".to_string()));
    }
    let action = payload.action.trim().to_lowercase();
    if action != "block" && action != "allow" {
        return Err(AppError::BadRequest(
            "action must be 'block' or 'allow'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, IpRuleDto>(
        r#"
        INSERT INTO ip_rules (id, ip_address, action, reason, created_by)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (ip_address)
        DO UPDATE SET action = EXCLUDED.action, reason = EXCLUDED.reason
        RETURNING id, ip_address, action, reason, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&ip)
    .bind(&action)
    .bind(payload.reason.trim())
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    state.metrics.set_ip_blocked(ip.clone(), action == "block");

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "security.ip_rule_upserted",
        "ip_rule",
        Some(dto.id),
        serde_json::json!({ "ip_address": ip, "action": action }),
        None,
    )
    .await;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_ip_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(rule_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    if let Some(ip) = sqlx::query_scalar::<_, String>(
        "DELETE FROM ip_rules WHERE id = $1 RETURNING ip_address",
    )
    .bind(rule_id)
    .fetch_optional(pool)
    .await?
    {
        state.metrics.set_ip_blocked(ip, false);
    }

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderDisputeDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub buyer_id: Uuid,
    pub reason: String,
    pub status: String,
    pub resolution_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OpenDisputeRequest {
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveDisputeRequest {
    pub decision: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn open_order_dispute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<OpenDisputeRequest>,
) -> Result<(StatusCode, Json<OrderDisputeDto>), AppError> {
    let reason = payload.reason.trim().to_string();
    if reason.len() < 5 {
        return Err(AppError::BadRequest(
            "dispute reason must be at least 5 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id {
        return Err(AppError::Forbidden(
            "you can only dispute your own orders".to_string(),
        ));
    }
    if !matches!(status.as_str(), "paid" | "processing" | "shipped" | "delivered") {
        return Err(AppError::BadRequest(format!(
            "cannot open dispute for order in status '{status}'"
        )));
    }

    let dto = sqlx::query_as::<_, OrderDisputeDto>(
        r#"
        INSERT INTO order_disputes (id, order_id, buyer_id, reason, status)
        VALUES ($1, $2, $3, $4, 'open')
        ON CONFLICT (order_id) DO NOTHING
        RETURNING id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(auth.user_id)
    .bind(&reason)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::Conflict("a dispute already exists for this order".to_string()))?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_disputes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderDisputeDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderDisputeDto>(
        "SELECT id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at FROM order_disputes ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_resolve_dispute(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(dispute_id): Path<Uuid>,
    Json(payload): Json<ResolveDisputeRequest>,
) -> Result<Json<OrderDisputeDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let decision = payload.decision.trim().to_lowercase();
    if decision != "refund_buyer" && decision != "release_seller" {
        return Err(AppError::BadRequest(
            "decision must be 'refund_buyer' or 'release_seller'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let existing: Option<(Uuid, Uuid, String, i64)> = sqlx::query_as(
        r#"
        SELECT d.order_id, d.buyer_id, d.status, o.subtotal_cents
        FROM order_disputes d
        JOIN orders o ON o.id = d.order_id
        WHERE d.id = $1
        FOR UPDATE
        "#,
    )
    .bind(dispute_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (order_id, buyer_id, cur_status, subtotal_cents) =
        existing.ok_or_else(|| AppError::NotFound("dispute not found".to_string()))?;
    if cur_status != "open" {
        return Err(AppError::Conflict("dispute already resolved".to_string()));
    }

    let dto = sqlx::query_as::<_, OrderDisputeDto>(
        r#"
        UPDATE order_disputes
        SET status = $1, resolution_note = $2, resolved_by = $3, resolved_at = NOW()
        WHERE id = $4
        RETURNING id, order_id, buyer_id, reason, status, resolution_note, created_at, resolved_at
        "#,
    )
    .bind(&decision)
    .bind(payload.resolution_note.trim())
    .bind(auth.user_id)
    .bind(dispute_id)
    .fetch_one(&mut *tx)
    .await?;

    if decision == "refund_buyer" && subtotal_cents > 0 {
        sqlx::query("UPDATE orders SET status = 'refunded', updated_at = NOW() WHERE id = $1")
            .bind(order_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            r#"
            INSERT INTO wallet_accounts (user_id, balance_cents, points)
            VALUES ($1, $2, 0)
            ON CONFLICT (user_id)
            DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
            "#,
        )
        .bind(buyer_id)
        .bind(subtotal_cents)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'dispute_refund')",
        )
        .bind(Uuid::now_v7())
        .bind(buyer_id)
        .bind(subtotal_cents)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "dispute.resolved",
        "order_dispute",
        Some(dispute_id),
        serde_json::json!({ "order_id": order_id, "decision": decision }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopRefundRateDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub total_orders: i64,
    pub refunded_or_cancelled: i64,
    pub refund_rate_pct: f64,
    pub refunded_cents: i64,
}

pub async fn get_refund_rate_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopRefundRateDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawRefund {
        shop_id: Uuid,
        shop_name: String,
        total_orders: i64,
        refunded_or_cancelled: i64,
        refunded_cents: i64,
    }

    let rows = sqlx::query_as::<_, RawRefund>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS total_orders,
            COUNT(o.id) FILTER (WHERE o.status IN ('cancelled', 'refunded'))::BIGINT AS refunded_or_cancelled,
            COALESCE(SUM(CASE WHEN o.status IN ('cancelled', 'refunded') THEN o.subtotal_cents ELSE 0 END), 0)::BIGINT AS refunded_cents
        FROM shops s
        LEFT JOIN orders o ON o.shop_id = s.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY s.id, s.name
        HAVING COUNT(o.id) > 0
        ORDER BY refunded_or_cancelled DESC, total_orders DESC
        LIMIT 20
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let refund_rate_pct = if r.total_orders > 0 {
                ((r.refunded_or_cancelled as f64 / r.total_orders as f64) * 10_000.0).round()
                    / 100.0
            } else {
                0.0
            };
            ShopRefundRateDto {
                shop_id: r.shop_id,
                shop_name: r.shop_name,
                total_orders: r.total_orders,
                refunded_or_cancelled: r.refunded_or_cancelled,
                refund_rate_pct,
                refunded_cents: r.refunded_cents,
            }
        })
        .collect();

    Ok(Json(out))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SearchTermStatDto {
    pub query: String,
    pub search_count: i64,
    pub avg_results: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TopSearchAnalyticsDto {
    pub top_queries: Vec<SearchTermStatDto>,
    pub zero_result_gaps: Vec<SearchTermStatDto>,
}

pub async fn get_top_search_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TopSearchAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let top_queries = sqlx::query_as::<_, SearchTermStatDto>(
        r#"
        SELECT query, COUNT(*)::BIGINT AS search_count, COALESCE(AVG(result_count)::BIGINT, 0) AS avg_results
        FROM search_logs
        GROUP BY query
        ORDER BY search_count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let zero_result_gaps = sqlx::query_as::<_, SearchTermStatDto>(
        r#"
        SELECT query, COUNT(*)::BIGINT AS search_count, 0::BIGINT AS avg_results
        FROM search_logs
        WHERE result_count = 0
        GROUP BY query
        ORDER BY search_count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(TopSearchAnalyticsDto {
        top_queries,
        zero_result_gaps,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct FeatureFlagDto {
    pub key: String,
    pub enabled: bool,
    pub description: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFeatureFlagRequest {
    pub enabled: bool,
}

pub async fn list_feature_flags(
    State(state): State<AppState>,
) -> Result<Json<Vec<FeatureFlagDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, FeatureFlagDto>(
        "SELECT key, enabled, description, updated_at FROM feature_flags ORDER BY key ASC",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn update_feature_flag(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(key): Path<String>,
    Json(payload): Json<UpdateFeatureFlagRequest>,
) -> Result<Json<FeatureFlagDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, FeatureFlagDto>(
        "UPDATE feature_flags SET enabled = $1, updated_at = NOW() WHERE key = $2 RETURNING key, enabled, description, updated_at",
    )
    .bind(payload.enabled)
    .bind(key.trim())
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("feature flag not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "feature_flag.updated",
        "feature_flag",
        None,
        serde_json::json!({ "key": row.key, "enabled": row.enabled }),
        None,
    )
    .await;

    Ok(Json(row))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SupportTicketDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub subject: String,
    pub category: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTicketRequest {
    pub subject: String,
    #[serde(default = "default_ticket_category")]
    pub category: String,
    pub message: String,
}

fn default_ticket_category() -> String {
    "general".to_string()
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TicketMessageDto {
    pub id: Uuid,
    pub ticket_id: Uuid,
    pub sender_id: Uuid,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddTicketMessageRequest {
    pub body: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTicketStatusRequest {
    pub status: String,
}

pub async fn list_tickets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SupportTicketDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = if auth.role == "admin" {
        sqlx::query_as::<_, SupportTicketDto>(
            "SELECT id, user_id, subject, category, status, created_at, updated_at FROM support_tickets ORDER BY updated_at DESC LIMIT 50",
        )
        .fetch_all(&pool)
        .await?
    } else {
        sqlx::query_as::<_, SupportTicketDto>(
            "SELECT id, user_id, subject, category, status, created_at, updated_at FROM support_tickets WHERE user_id = $1 ORDER BY updated_at DESC LIMIT 50",
        )
        .bind(auth.user_id)
        .fetch_all(&pool)
        .await?
    };

    Ok(Json(rows))
}

pub async fn create_ticket(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateTicketRequest>,
) -> Result<(StatusCode, Json<SupportTicketDto>), AppError> {
    let subject = payload.subject.trim().to_string();
    let msg = payload.message.trim().to_string();
    if subject.len() < 3 || msg.len() < 3 {
        return Err(AppError::BadRequest(
            "subject and initial message must be at least 3 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let ticket_id = Uuid::now_v7();
    let mut tx = pool.begin().await?;
    let dto = sqlx::query_as::<_, SupportTicketDto>(
        r#"
        INSERT INTO support_tickets (id, user_id, subject, category, status)
        VALUES ($1, $2, $3, $4, 'open')
        RETURNING id, user_id, subject, category, status, created_at, updated_at
        "#,
    )
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&subject)
    .bind(payload.category.trim())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO ticket_messages (id, ticket_id, sender_id, body) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&msg)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_ticket_messages(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
) -> Result<Json<Vec<TicketMessageDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM support_tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(&pool)
            .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("cannot view this ticket".to_string()));
    }

    let rows = sqlx::query_as::<_, TicketMessageDto>(
        "SELECT id, ticket_id, sender_id, body, created_at FROM ticket_messages WHERE ticket_id = $1 ORDER BY created_at ASC",
    )
    .bind(ticket_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_ticket_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(payload): Json<AddTicketMessageRequest>,
) -> Result<(StatusCode, Json<TicketMessageDto>), AppError> {
    let body = payload.body.trim().to_string();
    if body.is_empty() {
        return Err(AppError::BadRequest("message body is required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM support_tickets WHERE id = $1")
            .bind(ticket_id)
            .fetch_optional(pool)
            .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("cannot reply to this ticket".to_string()));
    }

    let dto = sqlx::query_as::<_, TicketMessageDto>(
        "INSERT INTO ticket_messages (id, ticket_id, sender_id, body) VALUES ($1, $2, $3, $4) RETURNING id, ticket_id, sender_id, body, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(ticket_id)
    .bind(auth.user_id)
    .bind(&body)
    .fetch_one(pool)
    .await?;

    let _ = sqlx::query("UPDATE support_tickets SET updated_at = NOW() WHERE id = $1")
        .bind(ticket_id)
        .execute(pool)
        .await;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_update_ticket_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(ticket_id): Path<Uuid>,
    Json(payload): Json<UpdateTicketStatusRequest>,
) -> Result<Json<SupportTicketDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if !matches!(st.as_str(), "open" | "in_progress" | "resolved" | "closed") {
        return Err(AppError::BadRequest(
            "status must be open, in_progress, resolved, or closed".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SupportTicketDto>(
        "UPDATE support_tickets SET status = $1, updated_at = NOW() WHERE id = $2 RETURNING id, user_id, subject, category, status, created_at, updated_at",
    )
    .bind(&st)
    .bind(ticket_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("ticket not found".to_string()))?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WebhookHealthSummaryDto {
    pub active_webhooks: i64,
    pub disabled_webhooks: i64,
    pub total_deliveries: i64,
    pub success_rate_pct: f64,
    pub avg_latency_ms: i64,
    pub supported_events: Vec<&'static str>,
}

pub async fn get_webhook_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WebhookHealthSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_webhooks, disabled_webhooks): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE w.is_active = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE w.is_active = FALSE)::BIGINT
        FROM shop_webhooks w
        JOIN shops s ON s.id = w.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let (total_deliveries, succeeded, avg_latency_ms): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(d.id)::BIGINT,
            COUNT(d.id) FILTER (WHERE d.status_code BETWEEN 200 AND 299)::BIGINT,
            COALESCE(AVG(d.latency_ms)::BIGINT, 0)
        FROM webhook_deliveries d
        JOIN shop_webhooks w ON w.id = d.webhook_id
        JOIN shops s ON s.id = w.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let success_rate_pct = if total_deliveries > 0 {
        ((succeeded as f64 / total_deliveries as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(WebhookHealthSummaryDto {
        active_webhooks,
        disabled_webhooks,
        total_deliveries,
        success_rate_pct,
        avg_latency_ms,
        supported_events: vec![
            "order.created",
            "order.shipped",
            "order.cancelled",
            "webhook.test",
        ],
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct StorefrontBannerDto {
    pub id: Uuid,
    pub title: String,
    pub subtitle: String,
    pub cta_label: String,
    pub cta_url: String,
    pub position: i32,
    pub is_active: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBannerRequest {
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_cta_label")]
    pub cta_label: String,
    #[serde(default = "default_cta_url")]
    pub cta_url: String,
    #[serde(default)]
    pub position: i32,
}

fn default_cta_label() -> String {
    "Shop Now".to_string()
}

fn default_cta_url() -> String {
    "/".to_string()
}

pub async fn list_active_banners(
    State(state): State<AppState>,
) -> Result<Json<Vec<StorefrontBannerDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, StorefrontBannerDto>(
        "SELECT id, title, subtitle, cta_label, cta_url, position, is_active FROM storefront_banners WHERE is_active = TRUE ORDER BY position ASC, created_at DESC LIMIT 10",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_banner(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateBannerRequest>,
) -> Result<(StatusCode, Json<StorefrontBannerDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let title = payload.title.trim().to_string();
    if title.len() < 3 {
        return Err(AppError::BadRequest(
            "banner title must be at least 3 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, StorefrontBannerDto>(
        r#"
        INSERT INTO storefront_banners (id, title, subtitle, cta_label, cta_url, position, is_active)
        VALUES ($1, $2, $3, $4, $5, $6, TRUE)
        RETURNING id, title, subtitle, cta_label, cta_url, position, is_active
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&title)
    .bind(payload.subtitle.trim())
    .bind(payload.cta_label.trim())
    .bind(payload.cta_url.trim())
    .bind(payload.position)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_banner(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(banner_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM storefront_banners WHERE id = $1")
        .bind(banner_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MyVoucherDto {
    pub id: Uuid,
    pub code: String,
    pub discount_type: String,
    pub discount_percent: i16,
    pub fixed_discount_cents: i64,
    pub is_private: bool,
    pub expires_at: Option<DateTime<Utc>>,
}

pub async fn list_my_vouchers(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MyVoucherDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MyVoucherDto>(
        r#"
        SELECT
            id,
            code,
            discount_type,
            discount_percent,
            fixed_discount_cents,
            (assigned_user_id IS NOT NULL) AS is_private,
            expires_at
        FROM coupons
        WHERE is_active = TRUE
          AND (expires_at IS NULL OR expires_at > NOW())
          AND (assigned_user_id IS NULL OR assigned_user_id = $1)
        ORDER BY is_private DESC, created_at DESC
        LIMIT 25
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ContentReportDto {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_type: String,
    pub target_id: Uuid,
    pub reason: String,
    pub status: String,
    pub resolution_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateContentReportRequest {
    pub target_type: String,
    pub target_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveContentReportRequest {
    pub status: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn create_content_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateContentReportRequest>,
) -> Result<(StatusCode, Json<ContentReportDto>), AppError> {
    let target_type = payload.target_type.trim().to_lowercase();
    if target_type != "product" && target_type != "review" {
        return Err(AppError::BadRequest(
            "target_type must be 'product' or 'review'".to_string(),
        ));
    }
    let reason = payload.reason.trim().to_string();
    if reason.len() < 4 {
        return Err(AppError::BadRequest(
            "reason must be at least 4 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ContentReportDto>(
        r#"
        INSERT INTO content_reports (id, reporter_id, target_type, target_id, reason, status)
        VALUES ($1, $2, $3, $4, $5, 'open')
        RETURNING id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&target_type)
    .bind(payload.target_id)
    .bind(&reason)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_content_reports(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ContentReportDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ContentReportDto>(
        "SELECT id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at FROM content_reports ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_resolve_content_report(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(report_id): Path<Uuid>,
    Json(payload): Json<ResolveContentReportRequest>,
) -> Result<Json<ContentReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let status = payload.status.trim().to_lowercase();
    if status != "dismissed" && status != "action_taken" {
        return Err(AppError::BadRequest(
            "status must be 'dismissed' or 'action_taken'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ContentReportDto>(
        r#"
        UPDATE content_reports
        SET status = $1, resolution_note = $2, resolved_by = $3, resolved_at = NOW()
        WHERE id = $4
        RETURNING id, reporter_id, target_type, target_id, reason, status, resolution_note, created_at
        "#,
    )
    .bind(&status)
    .bind(payload.resolution_note.trim())
    .bind(auth.user_id)
    .bind(report_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("content report not found".to_string()))?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "moderation.report_resolved",
        "content_report",
        Some(report_id),
        serde_json::json!({ "status": status }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExecutiveSummaryDto {
    pub total_users: i64,
    pub active_shops: i64,
    pub active_products: i64,
    pub gmv_30d_cents: i64,
    pub open_disputes: i64,
    pub open_tickets: i64,
    pub open_reports: i64,
}

pub async fn get_executive_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ExecutiveSummaryDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let total_users: i64 = sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM users")
        .fetch_one(&pool)
        .await?;
    let active_shops: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM shops WHERE status = 'active'")
            .fetch_one(&pool)
            .await?;
    let active_products: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM products WHERE is_active = TRUE")
            .fetch_one(&pool)
            .await?;
    let gmv_30d_cents: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(subtotal_cents), 0)::BIGINT FROM orders WHERE status IN ('paid', 'processing', 'shipped', 'delivered') AND created_at >= NOW() - INTERVAL '30 days'",
    )
    .fetch_one(&pool)
    .await?;
    let open_disputes: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM order_disputes WHERE status = 'open'")
            .fetch_one(&pool)
            .await?;
    let open_tickets: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM support_tickets WHERE status IN ('open', 'in_progress')",
    )
    .fetch_one(&pool)
    .await?;
    let open_reports: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM content_reports WHERE status = 'open'")
            .fetch_one(&pool)
            .await?;

    Ok(Json(ExecutiveSummaryDto {
        total_users,
        active_shops,
        active_products,
        gmv_30d_cents,
        open_disputes,
        open_tickets,
        open_reports,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductAuctionDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub start_price_cents: i64,
    pub current_price_cents: i64,
    pub min_increment_cents: i64,
    pub highest_bidder_id: Option<Uuid>,
    pub ends_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAuctionRequest {
    pub product_id: Uuid,
    pub start_price_cents: i64,
    #[serde(default = "default_bid_inc")]
    pub min_increment_cents: i64,
    #[serde(default = "default_auction_hours")]
    pub duration_hours: i64,
}

fn default_bid_inc() -> i64 {
    1000
}

fn default_auction_hours() -> i64 {
    24
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PlaceBidRequest {
    pub amount_cents: i64,
}

pub async fn list_auctions(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProductAuctionDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductAuctionDto>(
        r#"
        SELECT a.id, a.shop_id, a.product_id, p.title AS product_title,
               a.start_price_cents, a.current_price_cents, a.min_increment_cents,
               a.highest_bidder_id, a.ends_at, a.status
        FROM product_auctions a
        JOIN products p ON p.id = a.product_id
        WHERE a.status = 'active' AND a.ends_at > NOW()
        ORDER BY a.ends_at ASC
        LIMIT 25
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_auction(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAuctionRequest>,
) -> Result<(StatusCode, Json<ProductAuctionDto>), AppError> {
    auth.require_seller_or_admin()?;
    if payload.start_price_cents <= 0 || payload.min_increment_cents <= 0 {
        return Err(AppError::BadRequest(
            "start_price_cents and min_increment_cents must be positive".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let prod: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT p.shop_id, s.owner_id, p.title FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(payload.product_id)
    .fetch_optional(pool)
    .await?;
    let (shop_id, owner_id, product_title) =
        prod.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let id = Uuid::now_v7();
    let ends_at = Utc::now() + chrono::Duration::hours(payload.duration_hours.clamp(1, 168));
    sqlx::query(
        r#"
        INSERT INTO product_auctions (id, shop_id, product_id, start_price_cents, current_price_cents, min_increment_cents, ends_at, status)
        VALUES ($1, $2, $3, $4, $4, $5, $6, 'active')
        "#,
    )
    .bind(id)
    .bind(shop_id)
    .bind(payload.product_id)
    .bind(payload.start_price_cents)
    .bind(payload.min_increment_cents)
    .bind(ends_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProductAuctionDto {
            id,
            shop_id,
            product_id: payload.product_id,
            product_title,
            start_price_cents: payload.start_price_cents,
            current_price_cents: payload.start_price_cents,
            min_increment_cents: payload.min_increment_cents,
            highest_bidder_id: None,
            ends_at,
            status: "active".to_string(),
        }),
    ))
}

pub async fn place_auction_bid(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(auction_id): Path<Uuid>,
    Json(payload): Json<PlaceBidRequest>,
) -> Result<Json<ProductAuctionDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT current_price_cents, min_increment_cents, ends_at, status FROM product_auctions WHERE id = $1 FOR UPDATE",
    )
    .bind(auction_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (cur_price, min_inc, ends_at, status) =
        row.ok_or_else(|| AppError::NotFound("auction not found".to_string()))?;
    if status != "active" || ends_at <= Utc::now() {
        return Err(AppError::Conflict("auction has already ended".to_string()));
    }
    let min_allowed = cur_price + min_inc;
    if payload.amount_cents < min_allowed {
        return Err(AppError::BadRequest(format!(
            "bid must be at least {min_allowed} cents"
        )));
    }

    sqlx::query(
        "INSERT INTO auction_bids (id, auction_id, bidder_id, amount_cents) VALUES ($1, $2, $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(auction_id)
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE product_auctions SET current_price_cents = $1, highest_bidder_id = $2 WHERE id = $3",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .bind(auction_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let dto = sqlx::query_as::<_, ProductAuctionDto>(
        r#"
        SELECT a.id, a.shop_id, a.product_id, p.title AS product_title,
               a.start_price_cents, a.current_price_cents, a.min_increment_cents,
               a.highest_bidder_id, a.ends_at, a.status
        FROM product_auctions a
        JOIN products p ON p.id = a.product_id
        WHERE a.id = $1
        "#,
    )
    .bind(auction_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SubscriptionDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub quantity: i32,
    pub interval_days: i32,
    pub status: String,
    pub next_run_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSubscriptionRequest {
    pub product_id: Uuid,
    #[serde(default = "default_sub_qty")]
    pub quantity: i32,
    #[serde(default = "default_sub_days")]
    pub interval_days: i32,
}

fn default_sub_qty() -> i32 {
    1
}

fn default_sub_days() -> i32 {
    30
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSubscriptionRequest {
    pub status: String,
}

pub async fn list_my_subscriptions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SubscriptionDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SubscriptionDto>(
        r#"
        SELECT s.id, s.product_id, p.title AS product_title, s.quantity, s.interval_days, s.status, s.next_run_at
        FROM product_subscriptions s
        JOIN products p ON p.id = s.product_id
        WHERE s.user_id = $1
        ORDER BY s.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_subscription(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSubscriptionRequest>,
) -> Result<(StatusCode, Json<SubscriptionDto>), AppError> {
    if payload.quantity <= 0 || !(7..=180).contains(&payload.interval_days) {
        return Err(AppError::BadRequest(
            "quantity must be positive and interval_days between 7 and 180".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let title: Option<String> = sqlx::query_scalar("SELECT title FROM products WHERE id = $1")
        .bind(payload.product_id)
        .fetch_optional(pool)
        .await?;
    let product_title = title.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let id = Uuid::now_v7();
    let next_run_at = Utc::now() + chrono::Duration::days(i64::from(payload.interval_days));
    sqlx::query(
        "INSERT INTO product_subscriptions (id, user_id, product_id, quantity, interval_days, status, next_run_at) VALUES ($1, $2, $3, $4, $5, 'active', $6)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.product_id)
    .bind(payload.quantity)
    .bind(payload.interval_days)
    .bind(next_run_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(SubscriptionDto {
            id,
            product_id: payload.product_id,
            product_title,
            quantity: payload.quantity,
            interval_days: payload.interval_days,
            status: "active".to_string(),
            next_run_at,
        }),
    ))
}

pub async fn update_subscription_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(sub_id): Path<Uuid>,
    Json(payload): Json<UpdateSubscriptionRequest>,
) -> Result<Json<SubscriptionDto>, AppError> {
    let st = payload.status.trim().to_lowercase();
    if !matches!(st.as_str(), "active" | "paused" | "cancelled") {
        return Err(AppError::BadRequest(
            "status must be active, paused, or cancelled".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let updated = sqlx::query(
        "UPDATE product_subscriptions SET status = $1, updated_at = NOW() WHERE id = $2 AND user_id = $3",
    )
    .bind(&st)
    .bind(sub_id)
    .bind(auth.user_id)
    .execute(pool)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound("subscription not found".to_string()));
    }

    let dto = sqlx::query_as::<_, SubscriptionDto>(
        r#"
        SELECT s.id, s.product_id, p.title AS product_title, s.quantity, s.interval_days, s.status, s.next_run_at
        FROM product_subscriptions s
        JOIN products p ON p.id = s.product_id
        WHERE s.id = $1
        "#,
    )
    .bind(sub_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AffiliateLinkDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub code: String,
    pub commission_pct: i32,
    pub clicks: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAffiliateLinkRequest {
    pub product_id: Uuid,
}

pub async fn list_my_affiliate_links(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<AffiliateLinkDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, AffiliateLinkDto>(
        "SELECT id, product_id, code, commission_pct, clicks, created_at FROM affiliate_links WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_affiliate_link(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAffiliateLinkRequest>,
) -> Result<(StatusCode, Json<AffiliateLinkDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let id = Uuid::now_v7();
    let raw = id.simple().to_string().to_uppercase();
    let code = format!("AFF-{}", &raw[raw.len() - 8..]);

    let dto = sqlx::query_as::<_, AffiliateLinkDto>(
        "INSERT INTO affiliate_links (id, user_id, product_id, code, commission_pct) VALUES ($1, $2, $3, $4, 5) RETURNING id, product_id, code, commission_pct, clicks, created_at",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.product_id)
    .bind(&code)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn resolve_affiliate_link(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<AffiliateLinkDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, AffiliateLinkDto>(
        "UPDATE affiliate_links SET clicks = clicks + 1 WHERE UPPER(code) = UPPER($1) RETURNING id, product_id, code, commission_pct, clicks, created_at",
    )
    .bind(code.trim())
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("affiliate link not found".to_string()))?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RfqQuoteDto {
    pub id: Uuid,
    pub buyer_id: Uuid,
    pub shop_id: Uuid,
    pub product_id: Uuid,
    pub requested_qty: i32,
    pub target_unit_price_cents: i64,
    pub quoted_unit_price_cents: Option<i64>,
    pub status: String,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRfqRequest {
    pub product_id: Uuid,
    pub requested_qty: i32,
    pub target_unit_price_cents: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveRfqRequest {
    pub status: String,
    pub quoted_unit_price_cents: Option<i64>,
}

pub async fn create_rfq_quote(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateRfqRequest>,
) -> Result<(StatusCode, Json<RfqQuoteDto>), AppError> {
    if payload.requested_qty <= 0 || payload.target_unit_price_cents <= 0 {
        return Err(AppError::BadRequest(
            "requested_qty and target_unit_price_cents must be positive".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop_id: Option<Uuid> = sqlx::query_scalar("SELECT shop_id FROM products WHERE id = $1")
        .bind(payload.product_id)
        .fetch_optional(pool)
        .await?;
    let shop_id = shop_id.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let dto = sqlx::query_as::<_, RfqQuoteDto>(
        r#"
        INSERT INTO rfq_quotes (id, buyer_id, shop_id, product_id, requested_qty, target_unit_price_cents, status, note)
        VALUES ($1, $2, $3, $4, $5, $6, 'pending', $7)
        RETURNING id, buyer_id, shop_id, product_id, requested_qty, target_unit_price_cents, quoted_unit_price_cents, status, note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(shop_id)
    .bind(payload.product_id)
    .bind(payload.requested_qty)
    .bind(payload.target_unit_price_cents)
    .bind(payload.note.trim())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_seller_rfq_quotes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<RfqQuoteDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, RfqQuoteDto>(
        r#"
        SELECT r.id, r.buyer_id, r.shop_id, r.product_id, r.requested_qty, r.target_unit_price_cents,
               r.quoted_unit_price_cents, r.status, r.note, r.created_at
        FROM rfq_quotes r
        JOIN shops s ON s.id = r.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY r.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn resolve_rfq_quote(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(rfq_id): Path<Uuid>,
    Json(payload): Json<ResolveRfqRequest>,
) -> Result<Json<RfqQuoteDto>, AppError> {
    auth.require_seller_or_admin()?;
    let st = payload.status.trim().to_lowercase();
    if st != "quoted" && st != "rejected" {
        return Err(AppError::BadRequest(
            "status must be 'quoted' or 'rejected'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM rfq_quotes r JOIN shops s ON s.id = r.shop_id WHERE r.id = $1",
    )
    .bind(rfq_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("RFQ not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this RFQ".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, RfqQuoteDto>(
        r#"
        UPDATE rfq_quotes
        SET status = $1, quoted_unit_price_cents = $2, updated_at = NOW()
        WHERE id = $3
        RETURNING id, buyer_id, shop_id, product_id, requested_qty, target_unit_price_cents, quoted_unit_price_cents, status, note, created_at
        "#,
    )
    .bind(&st)
    .bind(payload.quoted_unit_price_cents)
    .bind(rfq_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RedeemPointsRequest {
    pub points: i64,
}

/// Converts loyalty points into wallet credit atomically (100 points = 1,000 cents / 10 THB).
pub async fn redeem_loyalty_points(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RedeemPointsRequest>,
) -> Result<Json<WalletResponse>, AppError> {
    if payload.points < 100 || payload.points % 100 != 0 {
        return Err(AppError::BadRequest(
            "points must be a multiple of 100 (minimum 100 pts)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let credit_cents = (payload.points / 100) * 1000;
    let pts_i32 = i32::try_from(payload.points)
        .map_err(|_| AppError::BadRequest("points value out of range".to_string()))?;
    let mut tx = pool.begin().await?;
    let current_pts: Option<i64> =
        sqlx::query_scalar("SELECT points::BIGINT FROM wallet_accounts WHERE user_id = $1 FOR UPDATE")
            .bind(auth.user_id)
            .fetch_optional(&mut *tx)
            .await?;

    let available = current_pts.unwrap_or(0);
    if available < payload.points {
        return Err(AppError::Conflict(format!(
            "insufficient loyalty points (have {available}, need {})",
            payload.points
        )));
    }

    sqlx::query(
        "UPDATE wallet_accounts SET points = points - $1, balance_cents = balance_cents + $2, updated_at = NOW() WHERE user_id = $3",
    )
    .bind(pts_i32)
    .bind(credit_cents)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, $4, 'points_redeemed')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(credit_cents)
    .bind(-pts_i32)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    get_my_wallet(State(state), auth).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CannedReplyDto {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCannedReplyRequest {
    pub title: String,
    pub body: String,
}

pub async fn list_canned_replies(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CannedReplyDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CannedReplyDto>(
        "SELECT id, title, body, created_at FROM seller_canned_replies WHERE seller_id = $1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_canned_reply(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCannedReplyRequest>,
) -> Result<(StatusCode, Json<CannedReplyDto>), AppError> {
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

    let dto = sqlx::query_as::<_, CannedReplyDto>(
        "INSERT INTO seller_canned_replies (id, seller_id, title, body) VALUES ($1, $2, $3, $4) RETURNING id, title, body, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&title)
    .bind(&body)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_canned_reply(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(reply_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM seller_canned_replies WHERE id = $1 AND seller_id = $2")
        .bind(reply_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WarrantyDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub serial_number: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterWarrantyRequest {
    pub order_id: Uuid,
    pub product_id: Uuid,
    pub serial_number: String,
}

pub async fn list_my_warranties(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WarrantyDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WarrantyDto>(
        r#"
        SELECT w.id, w.order_id, w.product_id, p.title AS product_title, w.serial_number, w.expires_at, w.created_at
        FROM product_warranties w
        JOIN products p ON p.id = w.product_id
        WHERE w.user_id = $1
        ORDER BY w.created_at DESC
        LIMIT 30
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn register_warranty(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RegisterWarrantyRequest>,
) -> Result<(StatusCode, Json<WarrantyDto>), AppError> {
    let serial = payload.serial_number.trim().to_uppercase();
    if serial.len() < 4 || serial.len() > 64 {
        return Err(AppError::BadRequest(
            "serial_number must be 4..64 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owns: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM orders WHERE id = $1 AND buyer_id = $2)",
    )
    .bind(payload.order_id)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;
    if !owns {
        return Err(AppError::Forbidden(
            "order does not belong to current user".to_string(),
        ));
    }

    let id = Uuid::now_v7();
    let expires_at = Utc::now() + chrono::Duration::days(365);
    sqlx::query(
        "INSERT INTO product_warranties (id, user_id, order_id, product_id, serial_number, expires_at) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(payload.order_id)
    .bind(payload.product_id)
    .bind(&serial)
    .bind(expires_at)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, WarrantyDto>(
        "SELECT w.id, w.order_id, w.product_id, p.title AS product_title, w.serial_number, w.expires_at, w.created_at FROM product_warranties w JOIN products p ON p.id = w.product_id WHERE w.id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CartPromoRuleDto {
    pub id: Uuid,
    pub title: String,
    pub min_subtotal_cents: i64,
    pub discount_cents: i64,
    pub is_active: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCartPromoRuleRequest {
    pub title: String,
    pub min_subtotal_cents: i64,
    pub discount_cents: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EstimateCartPromoRequest {
    pub subtotal_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EstimateCartPromoResponse {
    pub subtotal_cents: i64,
    pub applied_rule_title: Option<String>,
    pub discount_cents: i64,
    pub final_cents: i64,
}

pub async fn list_cart_promo_rules(
    State(state): State<AppState>,
) -> Result<Json<Vec<CartPromoRuleDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CartPromoRuleDto>(
        "SELECT id, title, min_subtotal_cents, discount_cents, is_active FROM cart_promo_rules WHERE is_active = TRUE ORDER BY min_subtotal_cents ASC",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_cart_promo_rule(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateCartPromoRuleRequest>,
) -> Result<(StatusCode, Json<CartPromoRuleDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    if payload.min_subtotal_cents <= 0 || payload.discount_cents <= 0 {
        return Err(AppError::BadRequest(
            "min_subtotal_cents and discount_cents must be positive".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, CartPromoRuleDto>(
        "INSERT INTO cart_promo_rules (id, title, min_subtotal_cents, discount_cents, is_active) VALUES ($1, $2, $3, $4, TRUE) RETURNING id, title, min_subtotal_cents, discount_cents, is_active",
    )
    .bind(Uuid::now_v7())
    .bind(payload.title.trim())
    .bind(payload.min_subtotal_cents)
    .bind(payload.discount_cents)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn estimate_cart_promo(
    State(state): State<AppState>,
    Json(payload): Json<EstimateCartPromoRequest>,
) -> Result<Json<EstimateCartPromoResponse>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let best: Option<(String, i64)> = sqlx::query_as(
        "SELECT title, discount_cents FROM cart_promo_rules WHERE is_active = TRUE AND min_subtotal_cents <= $1 ORDER BY discount_cents DESC LIMIT 1",
    )
    .bind(payload.subtotal_cents)
    .fetch_optional(&pool)
    .await?;

    let (applied_rule_title, discount_cents) = match best {
        Some((t, d)) => (Some(t), d.min(payload.subtotal_cents)),
        None => (None, 0),
    };

    Ok(Json(EstimateCartPromoResponse {
        subtotal_cents: payload.subtotal_cents,
        applied_rule_title,
        discount_cents,
        final_cents: (payload.subtotal_cents - discount_cents).max(0),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SupplierPoDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub product_id: Uuid,
    pub supplier_name: String,
    pub quantity: i32,
    pub unit_cost_cents: i64,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub received_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSupplierPoRequest {
    pub product_id: Uuid,
    pub supplier_name: String,
    pub quantity: i32,
    pub unit_cost_cents: i64,
}

pub async fn list_supplier_pos(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SupplierPoDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SupplierPoDto>(
        r#"
        SELECT po.id, po.shop_id, po.product_id, po.supplier_name, po.quantity, po.unit_cost_cents, po.status, po.created_at, po.received_at
        FROM supplier_pos po
        JOIN shops s ON s.id = po.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY po.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_supplier_po(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSupplierPoRequest>,
) -> Result<(StatusCode, Json<SupplierPoDto>), AppError> {
    auth.require_seller_or_admin()?;
    if payload.quantity <= 0 || payload.unit_cost_cents < 0 {
        return Err(AppError::BadRequest(
            "quantity must be positive and unit_cost_cents non-negative".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let prod: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.shop_id, s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(payload.product_id)
    .fetch_optional(pool)
    .await?;
    let (shop_id, owner_id) =
        prod.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, SupplierPoDto>(
        r#"
        INSERT INTO supplier_pos (id, shop_id, product_id, supplier_name, quantity, unit_cost_cents, status)
        VALUES ($1, $2, $3, $4, $5, $6, 'ordered')
        RETURNING id, shop_id, product_id, supplier_name, quantity, unit_cost_cents, status, created_at, received_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(payload.product_id)
    .bind(payload.supplier_name.trim())
    .bind(payload.quantity)
    .bind(payload.unit_cost_cents)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn receive_supplier_po(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(po_id): Path<Uuid>,
) -> Result<Json<SupplierPoDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Uuid, i32, String)> = sqlx::query_as(
        "SELECT s.owner_id, po.product_id, po.quantity, po.status FROM supplier_pos po JOIN shops s ON s.id = po.shop_id WHERE po.id = $1 FOR UPDATE OF po",
    )
    .bind(po_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (owner_id, product_id, quantity, status) =
        row.ok_or_else(|| AppError::NotFound("purchase order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this purchase order".to_string(),
        ));
    }
    if status != "ordered" {
        return Err(AppError::Conflict(format!(
            "purchase order already in status '{status}'"
        )));
    }

    sqlx::query("UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2")
        .bind(quantity)
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO stock_movements (id, product_id, delta, reason, reference_id) VALUES ($1, $2, $3, 'po_received', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(quantity)
    .bind(po_id)
    .execute(&mut *tx)
    .await?;

    let dto = sqlx::query_as::<_, SupplierPoDto>(
        "UPDATE supplier_pos SET status = 'received', received_at = NOW() WHERE id = $1 RETURNING id, shop_id, product_id, supplier_name, quantity, unit_cost_cents, status, created_at, received_at",
    )
    .bind(po_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CouponRoiDto {
    pub coupon_code: String,
    pub redemptions: i64,
    pub total_discount_cents: i64,
    pub attributed_gmv_cents: i64,
    pub roi_multiple: f64,
}

pub async fn get_coupon_roi_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CouponRoiDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawCouponRoi {
        coupon_code: String,
        redemptions: i64,
        total_discount_cents: i64,
        attributed_gmv_cents: i64,
    }

    let rows = sqlx::query_as::<_, RawCouponRoi>(
        r#"
        SELECT
            coupon_code,
            COUNT(*)::BIGINT AS redemptions,
            COALESCE(SUM(discount_cents), 0)::BIGINT AS total_discount_cents,
            COALESCE(SUM(total_cents), 0)::BIGINT AS attributed_gmv_cents
        FROM checkouts
        WHERE coupon_code IS NOT NULL
        GROUP BY coupon_code
        ORDER BY attributed_gmv_cents DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let roi_multiple = if r.total_discount_cents > 0 {
                ((r.attributed_gmv_cents as f64 / r.total_discount_cents as f64) * 100.0).round()
                    / 100.0
            } else {
                0.0
            };
            CouponRoiDto {
                coupon_code: r.coupon_code,
                redemptions: r.redemptions,
                total_discount_cents: r.total_discount_cents,
                attributed_gmv_cents: r.attributed_gmv_cents,
                roi_multiple,
            }
        })
        .collect();

    Ok(Json(out))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct FlashPollDto {
    pub id: Uuid,
    pub question: String,
    pub product_id: Option<Uuid>,
    pub votes_count: i64,
    pub ends_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFlashPollRequest {
    pub question: String,
    pub product_id: Option<Uuid>,
    #[serde(default = "default_poll_hours")]
    pub duration_hours: i64,
}

fn default_poll_hours() -> i64 {
    48
}

pub async fn list_flash_polls(
    State(state): State<AppState>,
) -> Result<Json<Vec<FlashPollDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, FlashPollDto>(
        r#"
        SELECT p.id, p.question, p.product_id, COUNT(v.user_id)::BIGINT AS votes_count, p.ends_at
        FROM flash_polls p
        LEFT JOIN flash_poll_votes v ON v.poll_id = p.id
        WHERE p.is_active = TRUE AND p.ends_at > NOW()
        GROUP BY p.id
        ORDER BY votes_count DESC, p.created_at DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_flash_poll(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateFlashPollRequest>,
) -> Result<(StatusCode, Json<FlashPollDto>), AppError> {
    auth.require_seller_or_admin()?;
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
    let ends_at = Utc::now() + chrono::Duration::hours(payload.duration_hours.clamp(1, 336));
    sqlx::query(
        "INSERT INTO flash_polls (id, question, product_id, ends_at, is_active) VALUES ($1, $2, $3, $4, TRUE)",
    )
    .bind(id)
    .bind(&question)
    .bind(payload.product_id)
    .bind(ends_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(FlashPollDto {
            id,
            question,
            product_id: payload.product_id,
            votes_count: 0,
            ends_at,
        }),
    ))
}

pub async fn vote_flash_poll(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(poll_id): Path<Uuid>,
) -> Result<Json<FlashPollDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO flash_poll_votes (poll_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(poll_id)
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, FlashPollDto>(
        r#"
        SELECT p.id, p.question, p.product_id, COUNT(v.user_id)::BIGINT AS votes_count, p.ends_at
        FROM flash_polls p
        LEFT JOIN flash_poll_votes v ON v.poll_id = p.id
        WHERE p.id = $1
        GROUP BY p.id
        "#,
    )
    .bind(poll_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("poll not found".to_string()))?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WalletTransferRequest {
    pub recipient_email: String,
    pub amount_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WalletTransferResponse {
    pub recipient_email: String,
    pub transferred_cents: i64,
    pub sender_new_balance_cents: i64,
}

/// Deadlock-free atomic P2P wallet transfer locking accounts in deterministic UUID order.
pub async fn transfer_wallet_credit(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<WalletTransferRequest>,
) -> Result<Json<WalletTransferResponse>, AppError> {
    if payload.amount_cents < 100 || payload.amount_cents > 5_000_000 {
        return Err(AppError::BadRequest(
            "amount_cents must be between 100 (1 THB) and 5,000,000 (50,000 THB)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let recipient_id: Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE LOWER(email) = LOWER($1)")
            .bind(payload.recipient_email.trim())
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("recipient email not found".to_string()))?;

    if recipient_id == auth.user_id {
        return Err(AppError::BadRequest(
            "cannot transfer wallet credit to yourself".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    // Ensure both wallet rows exist, then lock in deterministic UUID order to prevent deadlocks
    for uid in [auth.user_id, recipient_id] {
        sqlx::query(
            "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 0, 0) ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    }
    let (first_id, second_id) = if auth.user_id < recipient_id {
        (auth.user_id, recipient_id)
    } else {
        (recipient_id, auth.user_id)
    };
    let _ = sqlx::query("SELECT user_id FROM wallet_accounts WHERE user_id IN ($1, $2) ORDER BY user_id ASC FOR UPDATE")
        .bind(first_id)
        .bind(second_id)
        .fetch_all(&mut *tx)
        .await?;

    let sender_bal: i64 =
        sqlx::query_scalar("SELECT balance_cents FROM wallet_accounts WHERE user_id = $1")
            .bind(auth.user_id)
            .fetch_one(&mut *tx)
            .await?;
    if sender_bal < payload.amount_cents {
        return Err(AppError::Conflict("insufficient wallet balance".to_string()));
    }

    let sender_new_balance_cents: i64 = sqlx::query_scalar(
        "UPDATE wallet_accounts SET balance_cents = balance_cents - $1, updated_at = NOW() WHERE user_id = $2 RETURNING balance_cents",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE wallet_accounts SET balance_cents = balance_cents + $1, updated_at = NOW() WHERE user_id = $2",
    )
    .bind(payload.amount_cents)
    .bind(recipient_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'p2p_transfer_out')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(-payload.amount_cents)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'p2p_transfer_in')",
    )
    .bind(Uuid::now_v7())
    .bind(recipient_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(WalletTransferResponse {
        recipient_email: payload.recipient_email.trim().to_lowercase(),
        transferred_cents: payload.amount_cents,
        sender_new_balance_cents,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShippingVoucherDto {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub max_discount_cents: i64,
    pub min_order_cents: i64,
    pub max_claims: i32,
    pub claimed_count: i32,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShippingVoucherRequest {
    pub code: String,
    pub title: String,
    pub max_discount_cents: i64,
    #[serde(default)]
    pub min_order_cents: i64,
    #[serde(default = "default_max_claims")]
    pub max_claims: i32,
}

fn default_max_claims() -> i32 {
    500
}

pub async fn list_shipping_vouchers(
    State(state): State<AppState>,
) -> Result<Json<Vec<ShippingVoucherDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShippingVoucherDto>(
        "SELECT id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at FROM shipping_vouchers WHERE is_active = TRUE AND expires_at > NOW() ORDER BY created_at DESC LIMIT 20",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shipping_voucher(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShippingVoucherRequest>,
) -> Result<(StatusCode, Json<ShippingVoucherDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let code = payload.code.trim().to_uppercase();
    if code.len() < 3 || payload.max_discount_cents <= 0 {
        return Err(AppError::BadRequest(
            "code (3+ chars) and positive max_discount_cents required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ShippingVoucherDto>(
        r#"
        INSERT INTO shipping_vouchers (id, code, title, max_discount_cents, min_order_cents, max_claims, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6, NOW() + INTERVAL '60 days')
        RETURNING id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&code)
    .bind(payload.title.trim())
    .bind(payload.max_discount_cents)
    .bind(payload.min_order_cents.max(0))
    .bind(payload.max_claims.max(1))
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn claim_shipping_voucher(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(voucher_id): Path<Uuid>,
) -> Result<Json<ShippingVoucherDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i32, i32, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT claimed_count, max_claims, is_active, expires_at FROM shipping_vouchers WHERE id = $1 FOR UPDATE",
    )
    .bind(voucher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (claimed, max_claims, active, expires_at) =
        row.ok_or_else(|| AppError::NotFound("shipping voucher not found".to_string()))?;
    if !active || expires_at <= Utc::now() {
        return Err(AppError::Conflict("voucher has expired".to_string()));
    }
    if claimed >= max_claims {
        return Err(AppError::Conflict("voucher quota exhausted".to_string()));
    }

    let inserted = sqlx::query(
        "INSERT INTO user_shipping_vouchers (voucher_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(voucher_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(AppError::Conflict(
            "you have already claimed this shipping voucher".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ShippingVoucherDto>(
        "UPDATE shipping_vouchers SET claimed_count = claimed_count + 1 WHERE id = $1 RETURNING id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at",
    )
    .bind(voucher_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WalletWithdrawalDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub amount_cents: i64,
    pub bank_account: String,
    pub status: String,
    pub admin_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub processed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWithdrawalRequest {
    pub amount_cents: i64,
    pub bank_account: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ProcessWithdrawalRequest {
    pub status: String,
    #[serde(default)]
    pub admin_note: String,
}

pub async fn list_my_withdrawals(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WalletWithdrawalDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = if auth.role == "admin" {
        sqlx::query_as::<_, WalletWithdrawalDto>(
            "SELECT id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at FROM wallet_withdrawals ORDER BY created_at DESC LIMIT 50",
        )
        .fetch_all(&pool)
        .await?
    } else {
        sqlx::query_as::<_, WalletWithdrawalDto>(
            "SELECT id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at FROM wallet_withdrawals WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
        )
        .bind(auth.user_id)
        .fetch_all(&pool)
        .await?
    };

    Ok(Json(rows))
}

pub async fn request_wallet_withdrawal(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateWithdrawalRequest>,
) -> Result<(StatusCode, Json<WalletWithdrawalDto>), AppError> {
    if payload.amount_cents < 10_000 {
        return Err(AppError::BadRequest(
            "minimum withdrawal is 10,000 cents (100 THB)".to_string(),
        ));
    }
    let bank = payload.bank_account.trim().to_string();
    if bank.len() < 6 {
        return Err(AppError::BadRequest(
            "valid bank_account is required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let bal: Option<i64> = sqlx::query_scalar(
        "SELECT balance_cents FROM wallet_accounts WHERE user_id = $1 FOR UPDATE",
    )
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if bal.unwrap_or(0) < payload.amount_cents {
        return Err(AppError::Conflict("insufficient wallet balance".to_string()));
    }

    sqlx::query(
        "UPDATE wallet_accounts SET balance_cents = balance_cents - $1, updated_at = NOW() WHERE user_id = $2",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'withdrawal_hold')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(-payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    let dto = sqlx::query_as::<_, WalletWithdrawalDto>(
        "INSERT INTO wallet_withdrawals (id, user_id, amount_cents, bank_account, status) VALUES ($1, $2, $3, $4, 'pending') RETURNING id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .bind(&bank)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_process_withdrawal(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(withdrawal_id): Path<Uuid>,
    Json(payload): Json<ProcessWithdrawalRequest>,
) -> Result<Json<WalletWithdrawalDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if st != "approved" && st != "rejected" {
        return Err(AppError::BadRequest(
            "status must be 'approved' or 'rejected'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT user_id, amount_cents, status FROM wallet_withdrawals WHERE id = $1 FOR UPDATE",
    )
    .bind(withdrawal_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (uid, amount_cents, cur_status) =
        row.ok_or_else(|| AppError::NotFound("withdrawal not found".to_string()))?;
    if cur_status != "pending" {
        return Err(AppError::Conflict("withdrawal already processed".to_string()));
    }

    if st == "rejected" {
        sqlx::query(
            "UPDATE wallet_accounts SET balance_cents = balance_cents + $1, updated_at = NOW() WHERE user_id = $2",
        )
        .bind(amount_cents)
        .bind(uid)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'withdrawal_rejected_refund')",
        )
        .bind(Uuid::now_v7())
        .bind(uid)
        .bind(amount_cents)
        .execute(&mut *tx)
        .await?;
    }

    let dto = sqlx::query_as::<_, WalletWithdrawalDto>(
        "UPDATE wallet_withdrawals SET status = $1, admin_note = $2, processed_at = NOW() WHERE id = $3 RETURNING id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at",
    )
    .bind(&st)
    .bind(payload.admin_note.trim())
    .bind(withdrawal_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserGrowthPointDto {
    pub month: String,
    pub new_buyers: i64,
    pub new_sellers: i64,
    pub total_new: i64,
}

pub async fn get_user_growth_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<UserGrowthPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, UserGrowthPointDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', created_at), 'YYYY-MM') AS month,
            COUNT(*) FILTER (WHERE role = 'buyer')::BIGINT AS new_buyers,
            COUNT(*) FILTER (WHERE role = 'seller')::BIGINT AS new_sellers,
            COUNT(*)::BIGINT AS total_new
        FROM users
        WHERE created_at >= NOW() - INTERVAL '6 months'
        GROUP BY DATE_TRUNC('month', created_at)
        ORDER BY DATE_TRUNC('month', created_at) DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckinStatusDto {
    pub checked_in_today: bool,
    pub streak_days: i32,
    pub points_awarded_today: i32,
}

pub async fn get_checkin_status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CheckinStatusDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let today = Utc::now().date_naive();
    let row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT streak_days, points_awarded FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(today)
    .fetch_optional(&pool)
    .await?;

    if let Some((streak_days, points_awarded_today)) = row {
        return Ok(Json(CheckinStatusDto {
            checked_in_today: true,
            streak_days,
            points_awarded_today,
        }));
    }

    let yesterday = today - chrono::Duration::days(1);
    let prev_streak: i32 = sqlx::query_scalar(
        "SELECT streak_days FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(yesterday)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(0);

    Ok(Json(CheckinStatusDto {
        checked_in_today: false,
        streak_days: prev_streak,
        points_awarded_today: 0,
    }))
}

pub async fn daily_wallet_checkin(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CheckinStatusDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let today = Utc::now().date_naive();
    let yesterday = today - chrono::Duration::days(1);

    let mut tx = pool.begin().await?;
    let prev_streak: i32 = sqlx::query_scalar(
        "SELECT streak_days FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(yesterday)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(0);

    let new_streak = prev_streak + 1;
    let pts = (10 * new_streak.min(5)).max(10); // 10..50 pts

    let inserted = sqlx::query(
        "INSERT INTO daily_checkins (user_id, checkin_date, streak_days, points_awarded) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(today)
    .bind(new_streak)
    .bind(pts)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    if inserted == 0 {
        tx.commit().await?;
        return get_checkin_status(State(state), auth).await;
    }

    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, 0, $2)
        ON CONFLICT (user_id)
        DO UPDATE SET points = wallet_accounts.points + EXCLUDED.points, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(pts)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, 0, $3, 'daily_checkin')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(pts)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(CheckinStatusDto {
        checked_in_today: true,
        streak_days: new_streak,
        points_awarded_today: pts,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopKycDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub registration_number: String,
    pub document_url: String,
    pub status: String,
    pub reviewer_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitKycRequest {
    pub shop_id: Uuid,
    pub registration_number: String,
    pub document_url: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewKycRequest {
    pub status: String,
    #[serde(default)]
    pub reviewer_note: String,
}

pub async fn submit_shop_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<SubmitKycRequest>,
) -> Result<(StatusCode, Json<ShopKycDto>), AppError> {
    auth.require_seller_or_admin()?;
    let reg = payload.registration_number.trim().to_string();
    let doc = payload.document_url.trim().to_string();
    if reg.len() < 5 || !doc.starts_with("http") {
        return Err(AppError::BadRequest(
            "valid registration_number and http(s) document_url required".to_string(),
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

    let dto = sqlx::query_as::<_, ShopKycDto>(
        "INSERT INTO shop_kyc_submissions (id, shop_id, registration_number, document_url, status) VALUES ($1, $2, $3, $4, 'pending') RETURNING id, shop_id, registration_number, document_url, status, reviewer_note, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&reg)
    .bind(&doc)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopKycDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopKycDto>(
        "SELECT id, shop_id, registration_number, document_url, status, reviewer_note, created_at FROM shop_kyc_submissions ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_review_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(kyc_id): Path<Uuid>,
    Json(payload): Json<ReviewKycRequest>,
) -> Result<Json<ShopKycDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if st != "approved" && st != "rejected" {
        return Err(AppError::BadRequest(
            "status must be 'approved' or 'rejected'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let dto = sqlx::query_as::<_, ShopKycDto>(
        "UPDATE shop_kyc_submissions SET status = $1, reviewer_note = $2, reviewed_by = $3, reviewed_at = NOW() WHERE id = $4 RETURNING id, shop_id, registration_number, document_url, status, reviewer_note, created_at",
    )
    .bind(&st)
    .bind(payload.reviewer_note.trim())
    .bind(auth.user_id)
    .bind(kyc_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("KYC submission not found".to_string()))?;

    if st == "approved" {
        sqlx::query("UPDATE shops SET is_verified = TRUE WHERE id = $1")
            .bind(dto.shop_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "shop.kyc_reviewed",
        "shop",
        Some(dto.shop_id),
        serde_json::json!({ "kyc_id": kyc_id, "status": st }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RotateWebhookSecretResponse {
    pub webhook_id: Uuid,
    pub new_signing_secret: String,
}

pub async fn rotate_webhook_secret(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(webhook_id): Path<Uuid>,
) -> Result<Json<RotateWebhookSecretResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM shop_webhooks w JOIN shops s ON s.id = w.shop_id WHERE w.id = $1",
    )
    .bind(webhook_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("webhook not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this webhook".to_string(),
        ));
    }

    let new_secret = format!("whsec_{}", Uuid::now_v7().simple());
    sqlx::query("UPDATE shop_webhooks SET signing_secret = $1 WHERE id = $2")
        .bind(&new_secret)
        .bind(webhook_id)
        .execute(pool)
        .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "webhook.secret_rotated",
        "shop_webhook",
        Some(webhook_id),
        serde_json::json!({ "rotated": true }),
        None,
    )
    .await;

    Ok(Json(RotateWebhookSecretResponse {
        webhook_id,
        new_signing_secret: new_secret,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryPerformanceDto {
    pub category_name: String,
    pub active_products: i64,
    pub units_sold: i64,
    pub gmv_cents: i64,
    pub avg_rating: f64,
}

pub async fn get_category_performance(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CategoryPerformanceDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CategoryPerformanceDto>(
        r#"
        SELECT
            c.name AS category_name,
            COUNT(DISTINCT p.id) FILTER (WHERE p.is_active = TRUE)::BIGINT AS active_products,
            COALESCE(SUM(CASE WHEN o.status IN ('paid', 'processing', 'shipped', 'delivered') THEN oi.quantity ELSE 0 END), 0)::BIGINT AS units_sold,
            COALESCE(SUM(CASE WHEN o.status IN ('paid', 'processing', 'shipped', 'delivered') THEN oi.unit_price_cents * oi.quantity ELSE 0 END), 0)::BIGINT AS gmv_cents,
            COALESCE(ROUND(AVG(r.rating)::NUMERIC, 2)::FLOAT8, 0.0) AS avg_rating
        FROM categories c
        LEFT JOIN products p ON p.category_id = c.id
        LEFT JOIN order_items oi ON oi.product_id = p.id
        LEFT JOIN orders o ON o.id = oi.order_id
        LEFT JOIN reviews r ON r.product_id = p.id
        GROUP BY c.id, c.name
        ORDER BY gmv_cents DESC, active_products DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DataExportLogDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub export_kind: String,
    pub row_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordDataExportRequest {
    pub export_kind: String,
    #[serde(default)]
    pub row_count: i32,
}

pub async fn list_data_export_logs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DataExportLogDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DataExportLogDto>(
        "SELECT id, user_id, export_kind, row_count, created_at FROM data_export_logs ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn record_data_export_event(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RecordDataExportRequest>,
) -> Result<(StatusCode, Json<DataExportLogDto>), AppError> {
    let kind = payload.export_kind.trim().to_string();
    if kind.is_empty() || kind.len() > 64 {
        return Err(AppError::BadRequest("valid export_kind required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, DataExportLogDto>(
        "INSERT INTO data_export_logs (id, user_id, export_kind, row_count) VALUES ($1, $2, $3, $4) RETURNING id, user_id, export_kind, row_count, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&kind)
    .bind(payload.row_count.max(0))
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftRegistryDto {
    pub id: Uuid,
    pub title: String,
    pub occasion: String,
    pub share_code: String,
    pub item_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftRegistryRequest {
    pub title: String,
    #[serde(default = "default_occasion")]
    pub occasion: String,
}

fn default_occasion() -> String {
    "birthday".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddRegistryItemRequest {
    pub product_id: Uuid,
    #[serde(default = "default_reg_qty")]
    pub desired_qty: i32,
}

fn default_reg_qty() -> i32 {
    1
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SharedRegistryItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub price_cents: i64,
    pub desired_qty: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharedGiftRegistryResponse {
    pub title: String,
    pub occasion: String,
    pub share_code: String,
    pub items: Vec<SharedRegistryItemDto>,
}

pub async fn list_my_registries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GiftRegistryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GiftRegistryDto>(
        r#"
        SELECT r.id, r.title, r.occasion, r.share_code, COUNT(i.product_id)::BIGINT AS item_count, r.created_at
        FROM gift_registries r
        LEFT JOIN gift_registry_items i ON i.registry_id = r.id
        WHERE r.user_id = $1
        GROUP BY r.id
        ORDER BY r.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_gift_registry(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftRegistryRequest>,
) -> Result<(StatusCode, Json<GiftRegistryDto>), AppError> {
    let title = payload.title.trim().to_string();
    if title.len() < 2 {
        return Err(AppError::BadRequest(
            "registry title must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let id = Uuid::now_v7();
    let raw = id.simple().to_string().to_uppercase();
    let share_code = format!("REG-{}", &raw[raw.len() - 8..]);
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO gift_registries (id, user_id, title, occasion, share_code) VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&title)
    .bind(payload.occasion.trim())
    .bind(&share_code)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(GiftRegistryDto {
            id,
            title,
            occasion: payload.occasion,
            share_code,
            item_count: 0,
            created_at,
        }),
    ))
}

pub async fn add_gift_registry_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(registry_id): Path<Uuid>,
    Json(payload): Json<AddRegistryItemRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owns: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM gift_registries WHERE id = $1 AND user_id = $2)",
    )
    .bind(registry_id)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;
    if !owns {
        return Err(AppError::Forbidden("you do not own this registry".to_string()));
    }

    sqlx::query(
        "INSERT INTO gift_registry_items (registry_id, product_id, desired_qty) VALUES ($1, $2, $3) ON CONFLICT (registry_id, product_id) DO UPDATE SET desired_qty = EXCLUDED.desired_qty",
    )
    .bind(registry_id)
    .bind(payload.product_id)
    .bind(payload.desired_qty.max(1))
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_shared_gift_registry(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<SharedGiftRegistryResponse>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let reg: Option<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, title, occasion, share_code FROM gift_registries WHERE UPPER(share_code) = UPPER($1)",
    )
    .bind(code.trim())
    .fetch_optional(&pool)
    .await?;
    let (reg_id, title, occasion, share_code) =
        reg.ok_or_else(|| AppError::NotFound("gift registry not found".to_string()))?;

    let items = sqlx::query_as::<_, SharedRegistryItemDto>(
        "SELECT i.product_id, p.title, p.price_cents, i.desired_qty FROM gift_registry_items i JOIN products p ON p.id = i.product_id WHERE i.registry_id = $1",
    )
    .bind(reg_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(SharedGiftRegistryResponse {
        title,
        occasion,
        share_code,
        items,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentMethodsAnalyticsDto {
    pub total_checkouts: i64,
    pub paid_checkouts: i64,
    pub wallet_assisted_checkouts: i64,
    pub coupon_assisted_checkouts: i64,
    pub total_wallet_used_cents: i64,
    pub total_coupon_discount_cents: i64,
}

pub async fn get_payment_methods_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PaymentMethodsAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (
        total_checkouts,
        paid_checkouts,
        wallet_assisted_checkouts,
        coupon_assisted_checkouts,
        total_wallet_used_cents,
        total_coupon_discount_cents,
    ): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE payment_status = 'paid')::BIGINT,
            COUNT(*) FILTER (WHERE wallet_used_cents > 0)::BIGINT,
            COUNT(*) FILTER (WHERE coupon_code IS NOT NULL)::BIGINT,
            COALESCE(SUM(wallet_used_cents), 0)::BIGINT,
            COALESCE(SUM(discount_cents), 0)::BIGINT
        FROM checkouts
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(PaymentMethodsAnalyticsDto {
        total_checkouts,
        paid_checkouts,
        wallet_assisted_checkouts,
        coupon_assisted_checkouts,
        total_wallet_used_cents,
        total_coupon_discount_cents,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RepeatBuyersAnalyticsDto {
    pub total_buyers: i64,
    pub repeat_buyers: i64,
    pub repeat_buyer_rate_pct: f64,
    pub repeat_revenue_share_pct: f64,
    pub avg_days_between_orders: f64,
}

pub async fn get_repeat_buyers_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RepeatBuyersAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_buyers, repeat_buyers, repeat_revenue_share_pct, avg_days_between_orders): (
        i64,
        i64,
        f64,
        f64,
    ) = sqlx::query_as(
        r#"
        WITH buyer_stats AS (
            SELECT
                buyer_id,
                COUNT(*)::BIGINT AS order_count,
                COALESCE(SUM(subtotal_cents), 0)::BIGINT AS total_cents,
                CASE
                    WHEN COUNT(*) >= 2 THEN
                        EXTRACT(EPOCH FROM (MAX(created_at) - MIN(created_at))) / 86400.0 / (COUNT(*) - 1)
                    ELSE NULL
                END AS avg_gap_days
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        )
        SELECT
            COUNT(*)::BIGINT AS total_buyers,
            COUNT(*) FILTER (WHERE order_count >= 2)::BIGINT AS repeat_buyers,
            COALESCE(
                ROUND(
                    100.0 * SUM(total_cents) FILTER (WHERE order_count >= 2)
                    / NULLIF(SUM(total_cents), 0),
                    2
                )::FLOAT8,
                0.0
            ) AS repeat_revenue_share_pct,
            COALESCE(ROUND(AVG(avg_gap_days)::NUMERIC, 2)::FLOAT8, 0.0) AS avg_days_between_orders
        FROM buyer_stats
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let repeat_buyer_rate_pct = if total_buyers > 0 {
        (((repeat_buyers as f64 / total_buyers as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(RepeatBuyersAnalyticsDto {
        total_buyers,
        repeat_buyers,
        repeat_buyer_rate_pct,
        repeat_revenue_share_pct,
        avg_days_between_orders,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WarrantyClaimDto {
    pub id: Uuid,
    pub warranty_id: Uuid,
    pub buyer_id: Uuid,
    pub issue_description: String,
    pub status: String,
    pub resolution_note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWarrantyClaimRequest {
    pub issue_description: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveWarrantyClaimRequest {
    pub status: String,
    #[serde(default)]
    pub resolution_note: String,
}

pub async fn create_warranty_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(warranty_id): Path<Uuid>,
    Json(payload): Json<CreateWarrantyClaimRequest>,
) -> Result<(StatusCode, Json<WarrantyClaimDto>), AppError> {
    let desc = payload.issue_description.trim().to_string();
    if desc.len() < 5 || desc.len() > 1000 {
        return Err(AppError::BadRequest(
            "issue_description must be 5..1000 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let w_info: Option<(Uuid, DateTime<Utc>)> =
        sqlx::query_as("SELECT user_id, expires_at FROM product_warranties WHERE id = $1")
            .bind(warranty_id)
            .fetch_optional(pool)
            .await?;
    let (owner_uid, expires_at) =
        w_info.ok_or_else(|| AppError::NotFound("warranty not found".to_string()))?;
    if owner_uid != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this warranty".to_string(),
        ));
    }
    if expires_at < Utc::now() {
        return Err(AppError::BadRequest("warranty has expired".to_string()));
    }

    let dto = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        INSERT INTO warranty_claims (id, warranty_id, buyer_id, issue_description)
        VALUES ($1, $2, $3, $4)
        RETURNING id, warranty_id, buyer_id, issue_description, status, resolution_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(warranty_id)
    .bind(auth.user_id)
    .bind(&desc)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn list_warranty_claims(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WarrantyClaimDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        SELECT c.id, c.warranty_id, c.buyer_id, c.issue_description, c.status, c.resolution_note, c.created_at
        FROM warranty_claims c
        JOIN product_warranties w ON w.id = c.warranty_id
        JOIN products p ON p.id = w.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE c.buyer_id = $1 OR s.owner_id = $1 OR $2 = 'admin'
        ORDER BY c.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn resolve_warranty_claim(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(claim_id): Path<Uuid>,
    Json(payload): Json<ResolveWarrantyClaimRequest>,
) -> Result<Json<WarrantyClaimDto>, AppError> {
    auth.require_seller_or_admin()?;
    let next_status = payload.status.trim().to_lowercase();
    if !matches!(next_status.as_str(), "approved" | "rejected" | "replaced") {
        return Err(AppError::BadRequest(
            "status must be approved, rejected, or replaced".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT s.owner_id
        FROM warranty_claims c
        JOIN product_warranties w ON w.id = c.warranty_id
        JOIN products p ON p.id = w.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE c.id = $1
        "#,
    )
    .bind(claim_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("warranty claim not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this warranty claim".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, WarrantyClaimDto>(
        r#"
        UPDATE warranty_claims
        SET status = $1, resolution_note = $2, updated_at = NOW()
        WHERE id = $3
        RETURNING id, warranty_id, buyer_id, issue_description, status, resolution_note, created_at
        "#,
    )
    .bind(&next_status)
    .bind(payload.resolution_note.trim())
    .bind(claim_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevokeUserSessionsResponse {
    pub user_id: Uuid,
    pub revoked_count: u64,
}

pub async fn admin_revoke_user_sessions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target_user_id): Path<Uuid>,
) -> Result<Json<RevokeUserSessionsResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let res = sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(target_user_id)
    .execute(pool)
    .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "security.force_revoke_sessions",
        "user",
        Some(target_user_id),
        serde_json::json!({ "revoked_count": res.rows_affected() }),
        None,
    )
    .await;

    Ok(Json(RevokeUserSessionsResponse {
        user_id: target_user_id,
        revoked_count: res.rows_affected(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopQualityScoreDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub total_orders: i64,
    pub fulfillment_rate_pct: f64,
    pub cancel_rate_pct: f64,
    pub return_rate_pct: f64,
}

pub async fn get_shop_quality_scorecard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopQualityScoreDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopQualityScoreDto>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS total_orders,
            COALESCE(
                ROUND(100.0 * COUNT(o.id) FILTER (WHERE o.status IN ('shipped', 'delivered')) / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS fulfillment_rate_pct,
            COALESCE(
                ROUND(100.0 * COUNT(o.id) FILTER (WHERE o.status = 'cancelled') / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS cancel_rate_pct,
            COALESCE(
                ROUND(100.0 * COUNT(DISTINCT r.order_id) / NULLIF(COUNT(o.id), 0), 2)::FLOAT8,
                0.0
            ) AS return_rate_pct
        FROM shops s
        LEFT JOIN orders o ON o.shop_id = s.id
        LEFT JOIN return_requests r ON r.order_id = o.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY s.id, s.name
        ORDER BY total_orders DESC, fulfillment_rate_pct DESC
        LIMIT 15
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct AuditLogSearchQuery {
    pub action: Option<String>,
    pub actor_role: Option<String>,
    pub resource_type: Option<String>,
    pub limit: Option<i64>,
}

pub async fn search_audit_logs(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<AuditLogSearchQuery>,
) -> Result<Json<Vec<AuditLogDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let action_pattern = q.action.as_deref().map(|s| format!("{}%", s.trim()));
    let rows = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        WHERE ($1::TEXT IS NULL OR action ILIKE $1)
          AND ($2::TEXT IS NULL OR actor_role = $2)
          AND ($3::TEXT IS NULL OR resource_type = $3)
        ORDER BY created_at DESC
        LIMIT $4
        "#,
    )
    .bind(action_pattern)
    .bind(q.actor_role.as_deref().map(str::trim))
    .bind(q.resource_type.as_deref().map(str::trim))
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BillingMethodDto {
    pub id: Uuid,
    pub kind: String,
    pub label: String,
    pub masked_last4: String,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBillingMethodRequest {
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub masked_last4: String,
    #[serde(default)]
    pub is_default: bool,
}

pub async fn list_billing_methods(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<BillingMethodDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BillingMethodDto>(
        "SELECT id, kind, label, masked_last4, is_default, created_at FROM user_billing_methods WHERE user_id = $1 ORDER BY is_default DESC, created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_billing_method(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateBillingMethodRequest>,
) -> Result<(StatusCode, Json<BillingMethodDto>), AppError> {
    let kind = payload.kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "promptpay" | "card" | "bank_transfer") {
        return Err(AppError::BadRequest(
            "kind must be promptpay, card, or bank_transfer".to_string(),
        ));
    }
    let label = payload.label.trim().to_string();
    if label.len() < 2 || label.len() > 80 {
        return Err(AppError::BadRequest(
            "label must be 2..80 characters".to_string(),
        ));
    }
    let last4: String = payload
        .masked_last4
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(4)
        .collect();

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    if payload.is_default {
        sqlx::query("UPDATE user_billing_methods SET is_default = FALSE WHERE user_id = $1")
            .bind(auth.user_id)
            .execute(&mut *tx)
            .await?;
    }
    let dto = sqlx::query_as::<_, BillingMethodDto>(
        r#"
        INSERT INTO user_billing_methods (id, user_id, kind, label, masked_last4, is_default)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, kind, label, masked_last4, is_default, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&kind)
    .bind(&label)
    .bind(&last4)
    .bind(payload.is_default)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_billing_method(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_billing_methods WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyAovPointDto {
    pub month: String,
    pub order_count: i64,
    pub gmv_cents: i64,
    pub aov_cents: i64,
}

pub async fn get_monthly_aov_trend(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyAovPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MonthlyAovPointDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', created_at), 'YYYY-MM') AS month,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(subtotal_cents), 0)::BIGINT AS gmv_cents,
            COALESCE(AVG(subtotal_cents)::BIGINT, 0)::BIGINT AS aov_cents
        FROM orders
        WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
          AND created_at >= NOW() - INTERVAL '6 months'
        GROUP BY DATE_TRUNC('month', created_at)
        ORDER BY DATE_TRUNC('month', created_at) DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminUserActivityDto {
    pub user_id: Uuid,
    pub email: String,
    pub role: String,
    pub is_suspended: bool,
    pub totp_enabled: bool,
    pub total_orders: i64,
    pub total_disputes: i64,
    pub total_tickets: i64,
    pub recent_logins_count: i64,
}

pub async fn admin_user_activity_snapshot(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(target_id): Path<Uuid>,
) -> Result<Json<AdminUserActivityDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let user_row: Option<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT email, role, is_suspended, totp_enabled FROM users WHERE id = $1",
    )
    .bind(target_id)
    .fetch_optional(&pool)
    .await?;
    let (email, role, is_suspended, totp_enabled) =
        user_row.ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    let (total_orders, total_disputes, total_tickets, recent_logins_count): (i64, i64, i64, i64) =
        sqlx::query_as(
            r#"
            SELECT
                (SELECT COUNT(*)::BIGINT FROM orders WHERE buyer_id = $1),
                (SELECT COUNT(*)::BIGINT FROM order_disputes WHERE buyer_id = $1),
                (SELECT COUNT(*)::BIGINT FROM support_tickets WHERE user_id = $1),
                (SELECT COUNT(*)::BIGINT FROM login_history WHERE user_id = $1 AND created_at >= NOW() - INTERVAL '30 days')
            "#,
        )
        .bind(target_id)
        .fetch_one(&pool)
        .await?;

    Ok(Json(AdminUserActivityDto {
        user_id: target_id,
        email,
        role,
        is_suspended,
        totp_enabled,
        total_orders,
        total_disputes,
        total_tickets,
        recent_logins_count,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GeoSalesCityDto {
    pub city: String,
    pub order_count: i64,
    pub gmv_cents: i64,
}

pub async fn get_geo_sales_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GeoSalesCityDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GeoSalesCityDto>(
        r#"
        SELECT
            COALESCE(NULLIF(TRIM(a.city), ''), 'Unspecified') AS city,
            COUNT(DISTINCT o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_cents
        FROM orders o
        LEFT JOIN LATERAL (
            SELECT city FROM addresses WHERE user_id = o.buyer_id ORDER BY is_default DESC, created_at DESC LIMIT 1
        ) a ON TRUE
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
        GROUP BY COALESCE(NULLIF(TRIM(a.city), ''), 'Unspecified')
        ORDER BY gmv_cents DESC, order_count DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountHygieneDto {
    pub total_users: i64,
    pub unverified_accounts: i64,
    pub suspended_accounts: i64,
    pub totp_enabled_accounts: i64,
    pub totp_adoption_pct: f64,
    pub admin_count: i64,
}

pub async fn admin_account_hygiene(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AccountHygieneDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_users, unverified_accounts, suspended_accounts, totp_enabled_accounts, admin_count): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(email_verified, FALSE) = FALSE)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(is_suspended, FALSE) = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE COALESCE(totp_enabled, FALSE) = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE role = 'admin')::BIGINT
        FROM users
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let totp_adoption_pct = if total_users > 0 {
        (((totp_enabled_accounts as f64 / total_users as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(AccountHygieneDto {
        total_users,
        unverified_accounts,
        suspended_accounts,
        totp_enabled_accounts,
        totp_adoption_pct,
        admin_count,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecurityIncidentsDigestDto {
    pub suspended_users_count: i64,
    pub recent_security_events_count: i64,
    pub recent_events: Vec<AuditLogDto>,
}

pub async fn admin_security_incidents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecurityIncidentsDigestDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let suspended_users_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM users WHERE COALESCE(is_suspended, FALSE) = TRUE",
    )
    .fetch_one(&pool)
    .await?;

    let recent_events = sqlx::query_as::<_, AuditLogDto>(
        r#"
        SELECT id, actor_id, actor_role, action, resource_type, resource_id, metadata, request_id, created_at
        FROM audit_logs
        WHERE action LIKE 'security.%' OR action LIKE 'infra.%'
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(SecurityIncidentsDigestDto {
        suspended_users_count,
        recent_security_events_count: recent_events.len() as i64,
        recent_events,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryStockoutRiskDto {
    pub category_id: Uuid,
    pub category_name: String,
    pub total_products: i64,
    pub out_of_stock_count: i64,
    pub low_stock_count: i64,
    pub out_of_stock_pct: f64,
}

pub async fn get_category_stockout_risk(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CategoryStockoutRiskDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CategoryStockoutRiskDto>(
        r#"
        SELECT
            c.id AS category_id,
            c.name AS category_name,
            COUNT(p.id)::BIGINT AS total_products,
            COUNT(p.id) FILTER (WHERE p.stock = 0)::BIGINT AS out_of_stock_count,
            COUNT(p.id) FILTER (WHERE p.stock > 0 AND p.stock <= p.min_stock_threshold)::BIGINT AS low_stock_count,
            COALESCE(
                ROUND(100.0 * COUNT(p.id) FILTER (WHERE p.stock = 0) / NULLIF(COUNT(p.id), 0), 2)::FLOAT8,
                0.0
            ) AS out_of_stock_pct
        FROM categories c
        LEFT JOIN products p ON p.category_id = c.id AND p.is_active = TRUE
        GROUP BY c.id, c.name
        ORDER BY out_of_stock_pct DESC, low_stock_count DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WebhooksAuditDto {
    pub total_webhooks: i64,
    pub active_webhooks: i64,
    pub disabled_webhooks: i64,
    pub non_https_webhooks: i64,
}

pub async fn admin_webhooks_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<WebhooksAuditDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_webhooks, active_webhooks, disabled_webhooks, non_https_webhooks): (
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE is_active = TRUE)::BIGINT,
            COUNT(*) FILTER (WHERE is_active = FALSE)::BIGINT,
            COUNT(*) FILTER (WHERE target_url NOT ILIKE 'https://%')::BIGINT
        FROM shop_webhooks
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(WebhooksAuditDto {
        total_webhooks,
        active_webhooks,
        disabled_webhooks,
        non_https_webhooks,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RevenueSplitDto {
    pub new_buyer_orders_30d: i64,
    pub new_buyer_gmv_30d_cents: i64,
    pub returning_buyer_orders_30d: i64,
    pub returning_buyer_gmv_30d_cents: i64,
    pub returning_revenue_pct: f64,
}

pub async fn get_revenue_split_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RevenueSplitDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (
        new_buyer_orders_30d,
        new_buyer_gmv_30d_cents,
        returning_buyer_orders_30d,
        returning_buyer_gmv_30d_cents,
    ): (i64, i64, i64, i64) = sqlx::query_as(
        r#"
        WITH first_orders AS (
            SELECT buyer_id, MIN(created_at) AS first_at
            FROM orders
            WHERE status IN ('paid', 'processing', 'shipped', 'delivered')
            GROUP BY buyer_id
        ),
        recent AS (
            SELECT
                o.subtotal_cents,
                (o.created_at = f.first_at) AS is_first
            FROM orders o
            JOIN first_orders f ON f.buyer_id = o.buyer_id
            WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
              AND o.created_at >= NOW() - INTERVAL '30 days'
        )
        SELECT
            COUNT(*) FILTER (WHERE is_first)::BIGINT,
            COALESCE(SUM(subtotal_cents) FILTER (WHERE is_first), 0)::BIGINT,
            COUNT(*) FILTER (WHERE NOT is_first)::BIGINT,
            COALESCE(SUM(subtotal_cents) FILTER (WHERE NOT is_first), 0)::BIGINT
        FROM recent
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let total_gmv = new_buyer_gmv_30d_cents + returning_buyer_gmv_30d_cents;
    let returning_revenue_pct = if total_gmv > 0 {
        (((returning_buyer_gmv_30d_cents as f64 / total_gmv as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(RevenueSplitDto {
        new_buyer_orders_30d,
        new_buyer_gmv_30d_cents,
        returning_buyer_orders_30d,
        returning_buyer_gmv_30d_cents,
        returning_revenue_pct,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RefreshTokensSummaryDto {
    pub active_tokens: i64,
    pub revoked_tokens: i64,
    pub expired_tokens: i64,
}

pub async fn admin_refresh_tokens_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RefreshTokensSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_tokens, revoked_tokens, expired_tokens): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE revoked_at IS NULL AND expires_at > NOW())::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NULL AND expires_at <= NOW())::BIGINT
        FROM refresh_tokens
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(RefreshTokensSummaryDto {
        active_tokens,
        revoked_tokens,
        expired_tokens,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderStatusFunnelItemDto {
    pub status: String,
    pub order_count: i64,
    pub total_cents: i64,
}

pub async fn get_order_status_funnel(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderStatusFunnelItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderStatusFunnelItemDto>(
        r#"
        SELECT
            o.status,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS total_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY o.status
        ORDER BY order_count DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RoleCountDto {
    pub role: String,
    pub count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RoleDistributionDto {
    pub roles: Vec<RoleCountDto>,
    pub role_changes_30d: i64,
}

pub async fn admin_role_distribution(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RoleDistributionDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let roles = sqlx::query_as::<_, RoleCountDto>(
        "SELECT role, COUNT(*)::BIGINT AS count FROM users GROUP BY role ORDER BY count DESC",
    )
    .fetch_all(&pool)
    .await?;

    let role_changes_30d: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM audit_logs WHERE action ILIKE '%role%' AND created_at >= NOW() - INTERVAL '30 days'",
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(RoleDistributionDto {
        roles,
        role_changes_30d,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TopShopGmvDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub order_count: i64,
    pub gmv_30d_cents: i64,
}

pub async fn get_top_shops_gmv_leaderboard(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TopShopGmvDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TopShopGmvDto>(
        r#"
        SELECT
            s.id AS shop_id,
            s.name AS shop_name,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_30d_cents
        FROM shops s
        JOIN orders o ON o.shop_id = s.id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND o.created_at >= NOW() - INTERVAL '30 days'
        GROUP BY s.id, s.name
        ORDER BY gmv_30d_cents DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
