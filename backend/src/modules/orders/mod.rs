use std::{collections::BTreeMap, time::Duration};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    auth::AuthUser, error::AppError, infra::outbox::enqueue_event,
    modules::commerce::record_audit_log, state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/cart", get(get_cart).delete(clear_cart))
        .route("/api/v1/cart/items", put(upsert_cart_items))
        .route("/api/v1/cart/items/{product_id}", delete(remove_cart_item))
        .route("/api/v1/cart/share", post(create_shared_cart))
        .route("/api/v1/cart/shared/{code}", get(get_shared_cart))
        .route("/api/v1/checkouts", post(create_checkout))
        .route("/api/v1/webhooks/payments", post(handle_payment_webhook))
        .route(
            "/api/v1/dev/payments/{id}/simulate",
            post(simulate_payment_intent_dev),
        )
        .route(
            "/api/v1/admin/payments/expire-stale",
            post(expire_stale_payment_intents),
        )
        .route("/api/v1/orders", get(list_my_orders))
        .route("/api/v1/orders/summary-stats", get(get_buyer_summary_stats))
        .route("/api/v1/orders/buy-again", get(list_buy_again_products))
        .route("/api/v1/orders/{id}/invoice", get(get_order_invoice))
        .route("/api/v1/orders/{id}/timeline", get(get_order_timeline))
        .route(
            "/api/v1/orders/{id}/tracking-events",
            get(list_tracking_checkpoints).post(add_tracking_checkpoint),
        )
        .route("/api/v1/orders/{id}/confirm-receipt", post(confirm_order_receipt))
        .route("/api/v1/orders/{id}/delivery-slot", patch(update_order_delivery_slot))
        .route("/api/v1/orders/{id}/gift-message", patch(update_order_gift_message))
        .route("/api/v1/orders/{id}/delivery-feedback", post(submit_delivery_feedback))
        .route("/api/v1/orders/{id}/reorder", post(reorder_to_cart))
        .route("/api/v1/orders/{id}/po-number", patch(update_order_po_number))
        .route("/api/v1/orders/{id}/courier-pref", patch(update_order_courier_pref))
        .route("/api/v1/orders/{id}/handling-flags", patch(update_order_handling_flags))
        .route(
            "/api/v1/orders/{id}/invoice-recipient",
            patch(update_order_invoice_recipient),
        )
        .route(
            "/api/v1/orders/{id}/request-invoice-copy",
            post(request_invoice_copy),
        )
        .route("/api/v1/orders/{id}/cancel", post(cancel_my_order))
        .route("/api/v1/orders/{id}/return", post(request_return))
        .route("/api/v1/returns", get(list_returns))
        .route("/api/v1/seller/orders", get(list_seller_orders))
        .route(
            "/api/v1/seller/orders/{id}/packing-slip",
            get(get_seller_packing_slip),
        )
        .route(
            "/api/v1/seller/orders/{id}/status",
            patch(update_seller_order_status),
        )
        .route("/api/v1/seller/orders/{id}/ship", patch(ship_seller_order))
        .route("/api/v1/seller/orders/{id}/deliver", patch(deliver_seller_order))
        .route("/api/v1/seller/orders/{id}/note", patch(update_seller_order_note))
        .route(
            "/api/v1/seller/orders/{id}/packing-check",
            get(get_packing_check).put(upsert_packing_check),
        )
        .route(
            "/api/v1/seller/orders/{id}/delivery-proof",
            post(record_delivery_proof),
        )
        .route(
            "/api/v1/orders/{id}/delivery-proof",
            get(get_order_delivery_proof),
        )
        .route(
            "/api/v1/seller/orders/{id}/qc-media",
            post(record_order_qc_media),
        )
        .route(
            "/api/v1/orders/{id}/qc-media",
            get(get_order_qc_media),
        )
        .route("/api/v1/seller/returns/{id}", patch(resolve_return_request))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ServerCartItemDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub title: String,
    pub variant_label: Option<String>,
    pub unit_price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub shop_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertCartItemsRequest {
    pub items: Vec<CheckoutItemInput>,
    #[serde(default)]
    pub merge: bool,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct InvoiceQuery {
    pub format: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrderInvoiceDto {
    pub invoice_number: String,
    pub order_id: Uuid,
    pub shop_name: String,
    pub buyer_email: String,
    pub status: String,
    pub currency: String,
    pub subtotal_cents: i64,
    pub vat_cents: i64,
    pub total_cents: i64,
    pub issued_at: DateTime<Utc>,
    pub items: Vec<OrderItemDto>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OrderListQuery {
    pub limit: Option<i64>,
    pub cursor: Option<Uuid>,
}

/// Computes lowercase hex HMAC-SHA256 (RFC 2104) using `sha2::Sha256`.
pub fn compute_hmac_sha256_hex(secret: &[u8], message: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if secret.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(secret);
        key_block[..hashed.len()].copy_from_slice(&hashed);
    } else {
        key_block[..secret.len()].copy_from_slice(secret);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5Cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CheckoutItemInput {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCheckoutRequest {
    pub items: Vec<CheckoutItemInput>,
    pub idempotency_key: Option<String>,
    pub coupon_code: Option<String>,
    #[serde(default)]
    pub use_wallet: bool,
    #[serde(default)]
    pub simulate_payment_failure: bool,
    /// `"instant"` (default) or `"intent"` (async payment gateway flow with webhook confirmation).
    pub payment_mode: Option<String>,
    /// `"standard"` (default) or `"express"` dynamic per-shop shipping.
    pub shipping_method: Option<String>,
    /// Optional price-lock guard: if provided and differs from server-computed total, checkout returns 409 Conflict.
    pub expected_total_cents: Option<i64>,
    /// Optional gift or delivery note from the buyer.
    pub buyer_note: Option<String>,
    /// Optional gift wrapping (+35 THB / 3,500 cents per order).
    #[serde(default)]
    pub gift_wrap: bool,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderItemDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub product_id: Uuid,
    pub product_title_snapshot: String,
    pub unit_price_cents: i64,
    pub quantity: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrderDto {
    pub id: Uuid,
    pub checkout_id: Uuid,
    pub buyer_id: Uuid,
    pub shop_id: Uuid,
    pub shop_name: String,
    pub subtotal_cents: i64,
    pub currency: String,
    pub status: String,
    pub carrier: Option<String>,
    pub tracking_number: Option<String>,
    pub created_at: DateTime<Utc>,
    pub items: Vec<OrderItemDto>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckoutResponse {
    pub checkout_id: Uuid,
    pub idempotency_key: String,
    pub subtotal_cents: i64,
    pub discount_cents: i64,
    pub total_cents: i64,
    pub currency: String,
    pub coupon_code: Option<String>,
    pub payment_status: String,
    pub payment_intent_id: Option<Uuid>,
    pub payment_client_secret: Option<String>,
    pub orders: Vec<OrderDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PaymentWebhookEvent {
    pub event_type: String,
    pub payment_intent_id: Uuid,
    pub external_ref: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentWebhookResponse {
    pub payment_intent_id: Uuid,
    pub checkout_id: Uuid,
    pub status: String,
    pub already_processed: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SimulatePaymentRequest {
    /// `"succeeded"` or `"failed"`.
    pub outcome: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpireIntentsResponse {
    pub expired_count: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateOrderStatusRequest {
    pub status: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ShipOrderRequest {
    pub carrier: String,
    pub tracking_number: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateReturnRequest {
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveReturnRequest {
    pub decision: String,
    #[serde(default)]
    pub resolution_note: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReturnRequestDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub buyer_id: Uuid,
    pub shop_name: String,
    pub reason: String,
    pub status: String,
    pub resolution_note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LockedProductRow {
    id: Uuid,
    shop_id: Uuid,
    title: String,
    price_cents: i64,
    currency: String,
    stock: i32,
    low_stock_threshold: i32,
    is_active: bool,
    max_qty_per_order: Option<i32>,
}

#[derive(FromRow)]
struct OrderRow {
    id: Uuid,
    checkout_id: Uuid,
    buyer_id: Uuid,
    shop_id: Uuid,
    shop_name: String,
    subtotal_cents: i64,
    currency: String,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ExistingCheckoutRow {
    id: Uuid,
    buyer_id: Uuid,
    idempotency_key: String,
    total_cents: i64,
    discount_cents: i64,
    currency: String,
    coupon_code: Option<String>,
    payment_status: String,
}

#[derive(FromRow)]
struct LockedCouponRow {
    id: Uuid,
    shop_id: Option<Uuid>,
    code: String,
    discount_type: String,
    discount_percent: i16,
    fixed_discount_cents: i64,
    min_subtotal_cents: i64,
    max_uses: i32,
    used_count: i32,
    is_active: bool,
    expires_at: Option<DateTime<Utc>>,
}

async fn hydrate_orders(
    pool: &sqlx::PgPool,
    rows: Vec<OrderRow>,
) -> Result<Vec<OrderDto>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let order_ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let all_items = sqlx::query_as::<_, OrderItemDto>(
        r#"
        SELECT id, order_id, product_id, product_title_snapshot, unit_price_cents, quantity
        FROM order_items
        WHERE order_id = ANY($1)
        ORDER BY id ASC
        "#,
    )
    .bind(&order_ids)
    .fetch_all(pool)
    .await?;

    let mut by_order: BTreeMap<Uuid, Vec<OrderItemDto>> = BTreeMap::new();
    for item in all_items {
        by_order.entry(item.order_id).or_default().push(item);
    }

    let shipments: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT order_id, carrier, tracking_number FROM shipments WHERE order_id = ANY($1)",
    )
    .bind(&order_ids)
    .fetch_all(pool)
    .await?;
    let mut ship_by_order: BTreeMap<Uuid, (String, String)> = BTreeMap::new();
    for (oid, carrier, tracking) in shipments {
        ship_by_order.insert(oid, (carrier, tracking));
    }

    Ok(rows
        .into_iter()
        .map(|r| {
            let (carrier, tracking_number) = ship_by_order
                .remove(&r.id)
                .map(|(c, t)| (Some(c), Some(t)))
                .unwrap_or((None, None));
            OrderDto {
                items: by_order.remove(&r.id).unwrap_or_default(),
                id: r.id,
                checkout_id: r.checkout_id,
                buyer_id: r.buyer_id,
                shop_id: r.shop_id,
                shop_name: r.shop_name,
                subtotal_cents: r.subtotal_cents,
                currency: r.currency,
                status: r.status,
                carrier,
                tracking_number,
                created_at: r.created_at,
            }
        })
        .collect())
}

#[utoipa::path(
    post,
    path = "/api/v1/checkouts",
    tag = "Orders",
    request_body = CreateCheckoutRequest,
    responses(
        (status = 201, description = "Checkout completed and split into per-shop orders", body = CheckoutResponse),
        (status = 400, description = "Invalid cart items or coupon", body = crate::error::ErrorEnvelope),
        (status = 409, description = "Insufficient stock or payment failed", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn create_checkout(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<CreateCheckoutRequest>,
) -> Result<(StatusCode, Json<CheckoutResponse>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    if payload.items.is_empty() {
        return Err(AppError::BadRequest(
            "checkout must contain at least one item".to_string(),
        ));
    }

    let idempotency_key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .or_else(|| {
            payload
                .idempotency_key
                .clone()
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    if let Some(existing) = sqlx::query_as::<_, ExistingCheckoutRow>(
        r#"
        SELECT id, buyer_id, idempotency_key, total_cents, discount_cents, TRIM(currency) AS currency, coupon_code, payment_status
        FROM checkouts
        WHERE idempotency_key = $1
        "#,
    )
    .bind(&idempotency_key)
    .fetch_optional(pool)
    .await?
    {
        if existing.buyer_id != auth.user_id {
            return Err(AppError::Conflict(
                "idempotency key already used by another user".to_string(),
            ));
        }
        let rows = sqlx::query_as::<_, OrderRow>(
            r#"
            SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
                   o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
            FROM orders o
            JOIN shops s ON s.id = o.shop_id
            WHERE o.checkout_id = $1
            ORDER BY o.created_at ASC
            "#,
        )
        .bind(existing.id)
        .fetch_all(pool)
        .await?;
        let orders = hydrate_orders(pool, rows).await?;

    // Batch 15: Non-blocking live outbound webhook dispatch (`order.created`)
    for ord in &orders {
        crate::modules::commerce::dispatch_shop_webhooks(
            pool.clone(),
            ord.shop_id,
            "order.created",
            serde_json::json!({
                "order_id": ord.id,
                "subtotal_cents": ord.subtotal_cents,
                "currency": ord.currency,
                "status": ord.status
            }),
        );
    }
        let intent_info: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, client_secret FROM payment_intents WHERE checkout_id = $1",
        )
        .bind(existing.id)
        .fetch_optional(pool)
        .await?;
        return Ok((
            StatusCode::OK,
            Json(CheckoutResponse {
                checkout_id: existing.id,
                idempotency_key: existing.idempotency_key,
                subtotal_cents: existing.total_cents + existing.discount_cents,
                discount_cents: existing.discount_cents,
                total_cents: existing.total_cents,
                currency: existing.currency,
                coupon_code: existing.coupon_code,
                payment_status: existing.payment_status,
                payment_intent_id: intent_info.as_ref().map(|(id, _)| *id),
                payment_client_secret: intent_info.map(|(_, secret)| secret),
                orders,
            }),
        ));
    }

    let mut qty_by_product: BTreeMap<Uuid, i32> = BTreeMap::new();
    let mut variant_by_product: BTreeMap<Uuid, Uuid> = BTreeMap::new();
    for item in &payload.items {
        if item.quantity <= 0 {
            return Err(AppError::BadRequest(
                "item quantity must be positive".to_string(),
            ));
        }
        *qty_by_product.entry(item.product_id).or_insert(0) += item.quantity;
        if let Some(vid) = item.variant_id {
            variant_by_product.insert(item.product_id, vid);
        }
    }

    let mut tx = pool.begin().await?;

    let product_ids: Vec<Uuid> = qty_by_product.keys().copied().collect();
    let locked_products = sqlx::query_as::<_, LockedProductRow>(
        r#"
        SELECT id, shop_id, title, price_cents, TRIM(currency) AS currency, stock, low_stock_threshold, is_active, max_qty_per_order
        FROM products
        WHERE id = ANY($1)
        ORDER BY id ASC
        FOR UPDATE
        "#,
    )
    .bind(&product_ids)
    .fetch_all(&mut *tx)
    .await?;

    if locked_products.len() != product_ids.len() {
        return Err(AppError::NotFound(
            "one or more products in cart were not found".to_string(),
        ));
    }

    // Batch 16: Reject checkout if any participating shop is in Vacation Mode
    let shop_ids_check: Vec<Uuid> = locked_products.iter().map(|p| p.shop_id).collect();
    if let Some(vac_shop_name) = sqlx::query_scalar::<_, String>(
        "SELECT name FROM shops WHERE id = ANY($1) AND is_vacation_mode = TRUE LIMIT 1",
    )
    .bind(&shop_ids_check)
    .fetch_optional(&mut *tx)
    .await?
    {
        return Err(AppError::Conflict(format!(
            "shop '{vac_shop_name}' is currently in vacation mode and not accepting orders"
        )));
    }

    // Optional flash-sale price overrides & variant stock checks
    let mut unit_price_override: BTreeMap<Uuid, i64> = BTreeMap::new();
    let mut variant_labels: BTreeMap<Uuid, String> = BTreeMap::new();

    for prod in &locked_products {
        let qty = qty_by_product[&prod.id];
        if let Some(max_q) = prod.max_qty_per_order
            && qty > max_q
        {
            return Err(AppError::BadRequest(format!(
                "maximum order quantity for '{}' is {} per checkout",
                prod.title, max_q
            )));
        }
        if let Some(vid) = variant_by_product.get(&prod.id) {
            let vrow: Option<(String, i64, i32)> = sqlx::query_as(
                "SELECT label, price_cents, stock FROM product_variants WHERE id = $1 AND product_id = $2 FOR UPDATE",
            )
            .bind(vid)
            .bind(prod.id)
            .fetch_optional(&mut *tx)
            .await?;
            let (label, vprice, vstock) =
                vrow.ok_or_else(|| AppError::NotFound("product variant not found".to_string()))?;
            if vstock < qty {
                return Err(AppError::Conflict(format!(
                    "insufficient stock for variant '{label}'"
                )));
            }
            sqlx::query("UPDATE product_variants SET stock = stock - $1 WHERE id = $2")
                .bind(qty)
                .bind(vid)
                .execute(&mut *tx)
                .await?;
            unit_price_override.insert(prod.id, vprice);
            variant_labels.insert(prod.id, label);
        } else if let Some((fs_id, fs_price, fs_max, fs_sold, fs_max_per_user)) = sqlx::query_as::<
            _,
            (Uuid, i64, i32, i32, i32),
        >(
            "SELECT id, sale_price_cents, max_qty, sold_qty, max_per_user FROM flash_sales WHERE product_id = $1 AND is_active = TRUE AND starts_at <= NOW() AND ends_at > NOW() AND sold_qty < max_qty FOR UPDATE LIMIT 1",
        )
        .bind(prod.id)
        .fetch_optional(&mut *tx)
        .await?
        {
            if qty > fs_max_per_user {
                return Err(AppError::Conflict(format!(
                    "flash sale limit for '{}' is max {fs_max_per_user} per user (requested {qty})",
                    prod.title
                )));
            }
            if fs_sold + qty > fs_max {
                return Err(AppError::Conflict(format!(
                    "flash sale quota exceeded for '{}' (remaining {})",
                    prod.title,
                    (fs_max - fs_sold).max(0)
                )));
            }
            sqlx::query("UPDATE flash_sales SET sold_qty = sold_qty + $1 WHERE id = $2")
                .bind(qty)
                .bind(fs_id)
                .execute(&mut *tx)
                .await?;
            unit_price_override.insert(prod.id, fs_price);
        } else if let Some(tier_price) = sqlx::query_scalar::<_, i64>(
            "SELECT unit_price_cents FROM product_price_tiers WHERE product_id = $1 AND min_qty <= $2 ORDER BY min_qty DESC LIMIT 1",
        )
        .bind(prod.id)
        .bind(qty)
        .fetch_optional(&mut *tx)
        .await?
        {
            unit_price_override.insert(prod.id, tier_price);
        }
    }

    let mut items_by_shop: BTreeMap<Uuid, Vec<(&LockedProductRow, i32, i64)>> = BTreeMap::new();
    let mut grand_subtotal: i64 = 0;
    let currency = locked_products[0].currency.clone();

    for prod in &locked_products {
        let qty = qty_by_product[&prod.id];
        if !prod.is_active {
            return Err(AppError::BadRequest(format!(
                "product '{}' is no longer active",
                prod.title
            )));
        }
        if prod.stock < qty {
            return Err(AppError::Conflict(format!(
                "insufficient stock for '{}' (available {}, requested {})",
                prod.title, prod.stock, qty
            )));
        }
        let eff_price = unit_price_override
            .get(&prod.id)
            .copied()
            .unwrap_or(prod.price_cents);
        grand_subtotal += eff_price * i64::from(qty);
        items_by_shop
            .entry(prod.shop_id)
            .or_default()
            .push((prod, qty, eff_price));
    }

    let mut discount_cents: i64 = 0;
    let mut applied_coupon: Option<String> = None;

    if let Some(raw_code) = payload
        .coupon_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let code_upper = raw_code.to_uppercase();
        let coupon = sqlx::query_as::<_, LockedCouponRow>(
            r#"
            SELECT id, shop_id, code, discount_type, discount_percent, fixed_discount_cents, min_subtotal_cents, max_uses, used_count, is_active, expires_at
            FROM coupons
            WHERE UPPER(code) = $1
            FOR UPDATE
            "#,
        )
        .bind(&code_upper)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::BadRequest(format!("coupon '{code_upper}' not found")))?;

        if !coupon.is_active {
            return Err(AppError::BadRequest("coupon is inactive".to_string()));
        }
        if let Some(exp) = coupon.expires_at
            && exp < Utc::now()
        {
            return Err(AppError::BadRequest("coupon has expired".to_string()));
        }
        if coupon.used_count >= coupon.max_uses {
            return Err(AppError::Conflict("coupon usage limit reached".to_string()));
        }

        let eligible_subtotal: i64 = match coupon.shop_id {
            Some(sid) => items_by_shop
                .get(&sid)
                .map(|list| list.iter().map(|(_, q, ep)| ep * i64::from(*q)).sum())
                .unwrap_or(0),
            None => grand_subtotal,
        };

        if eligible_subtotal == 0 {
            return Err(AppError::BadRequest(
                "coupon does not apply to any shop in your cart".to_string(),
            ));
        }
        if eligible_subtotal < coupon.min_subtotal_cents {
            return Err(AppError::BadRequest(format!(
                "minimum spend of {} {} required for this coupon",
                coupon.min_subtotal_cents / 100,
                currency
            )));
        }

        discount_cents = if coupon.discount_type == "fixed" {
            coupon.fixed_discount_cents.min(eligible_subtotal)
        } else {
            (eligible_subtotal * i64::from(coupon.discount_percent)) / 100
        };
        applied_coupon = Some(coupon.code.clone());

        sqlx::query("UPDATE coupons SET used_count = used_count + 1 WHERE id = $1")
            .bind(coupon.id)
            .execute(&mut *tx)
            .await?;
    } else if let Some(auto_coupon) = sqlx::query_as::<_, LockedCouponRow>(
        r#"
        SELECT id, shop_id, code, discount_type, discount_percent, fixed_discount_cents, min_subtotal_cents, max_uses, used_count, is_active, expires_at
        FROM coupons
        WHERE is_active = TRUE
          AND auto_apply = TRUE
          AND shop_id IS NULL
          AND used_count < max_uses
          AND (expires_at IS NULL OR expires_at > NOW())
          AND min_subtotal_cents <= $1
        ORDER BY fixed_discount_cents DESC, discount_percent DESC
        LIMIT 1
        FOR UPDATE
        "#,
    )
    .bind(grand_subtotal)
    .fetch_optional(&mut *tx)
    .await?
    {
        discount_cents = if auto_coupon.discount_type == "fixed" {
            auto_coupon.fixed_discount_cents.min(grand_subtotal)
        } else {
            (grand_subtotal * i64::from(auto_coupon.discount_percent)) / 100
        };
        applied_coupon = Some(auto_coupon.code.clone());
        sqlx::query("UPDATE coupons SET used_count = used_count + 1 WHERE id = $1")
            .bind(auto_coupon.id)
            .execute(&mut *tx)
            .await?;
    }

    // Dynamic per-shop shipping calculation
    let is_express = payload
        .shipping_method
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("express"));
    let mut shipping_by_shop: BTreeMap<Uuid, i64> = BTreeMap::new();
    let mut total_shipping_cents: i64 = 0;
    for (shop_id, shop_items) in &items_by_shop {
        let shop_sub: i64 = shop_items.iter().map(|(_, q, ep)| ep * i64::from(*q)).sum();
        let profile: Option<(i64, i64, i64)> = sqlx::query_as(
            "SELECT standard_fee_cents, express_fee_cents, free_shipping_threshold_cents FROM shipping_profiles WHERE shop_id = $1",
        )
        .bind(shop_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (std_fee, exp_fee, free_thresh) = profile.unwrap_or((0, 12000, 100_000));
        let fee = if !is_express && shop_sub >= free_thresh {
            0
        } else if is_express {
            exp_fee
        } else {
            std_fee
        };
        shipping_by_shop.insert(*shop_id, fee);
        total_shipping_cents += fee;
    }

    if payload.simulate_payment_failure {
        tx.rollback().await?;
        return Err(AppError::Conflict(
            "simulated payment failed; cart stock was not deducted".to_string(),
        ));
    }

    let mut final_total = (grand_subtotal - discount_cents + total_shipping_cents).max(0);
    if let Some(expected) = payload.expected_total_cents
        && expected != final_total
    {
        tx.rollback().await?;
        return Err(AppError::Conflict(format!(
            "price changed since cart was loaded (expected {expected} cents, current {final_total} cents); please refresh cart"
        )));
    }
    let checkout_id = Uuid::now_v7();
    let mut wallet_used_cents: i64 = 0;

    if payload.use_wallet && final_total > 0 {
        let wbal: Option<i64> = sqlx::query_scalar(
            "SELECT balance_cents FROM wallet_accounts WHERE user_id = $1 FOR UPDATE",
        )
        .bind(auth.user_id)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(bal) = wbal
            && bal > 0
        {
            wallet_used_cents = bal.min(final_total);
            final_total -= wallet_used_cents;
            sqlx::query(
                "UPDATE wallet_accounts SET balance_cents = balance_cents - $1, updated_at = NOW() WHERE user_id = $2",
            )
            .bind(wallet_used_cents)
            .bind(auth.user_id)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason, reference_id) VALUES ($1, $2, $3, 0, 'checkout_redeem', $4)",
            )
            .bind(Uuid::now_v7())
            .bind(auth.user_id)
            .bind(-wallet_used_cents)
            .bind(checkout_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    let is_intent_mode = payload
        .payment_mode
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("intent"))
        && final_total > 0;
    let checkout_payment_status = if is_intent_mode { "pending" } else { "paid" };
    let initial_order_status = if is_intent_mode {
        "pending_payment"
    } else {
        "paid"
    };

    sqlx::query(
        r#"
        INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, discount_cents, wallet_used_cents, currency, coupon_code, payment_status)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        "#,
    )
    .bind(checkout_id)
    .bind(auth.user_id)
    .bind(&idempotency_key)
    .bind(final_total)
    .bind(discount_cents)
    .bind(wallet_used_cents)
    .bind(&currency)
    .bind(&applied_coupon)
    .bind(checkout_payment_status)
    .execute(&mut *tx)
    .await?;

    let mut payment_intent_id: Option<Uuid> = None;
    let mut payment_client_secret: Option<String> = None;
    if is_intent_mode {
        let pi_id = Uuid::now_v7();
        let secret = format!("pi_secret_{}", Uuid::now_v7().simple());
        let expires_at = Utc::now() + chrono::Duration::minutes(15);
        sqlx::query(
            r#"
            INSERT INTO payment_intents (id, checkout_id, buyer_id, provider, amount_cents, currency, status, client_secret, expires_at)
            VALUES ($1, $2, $3, 'mock_gateway', $4, $5, 'pending_payment', $6, $7)
            "#,
        )
        .bind(pi_id)
        .bind(checkout_id)
        .bind(auth.user_id)
        .bind(final_total)
        .bind(&currency)
        .bind(&secret)
        .bind(expires_at)
        .execute(&mut *tx)
        .await?;
        payment_intent_id = Some(pi_id);
        payment_client_secret = Some(secret);
    }

    let mut created_order_ids = Vec::new();
    for (shop_id, shop_items) in &items_by_shop {
        let shop_subtotal: i64 = shop_items.iter().map(|(_, q, ep)| ep * i64::from(*q)).sum();
        let order_id = Uuid::now_v7();
        created_order_ids.push(order_id);

        let shop_shipping = shipping_by_shop.get(shop_id).copied().unwrap_or(0);
        let clean_buyer_note = payload
            .buyer_note
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .chars()
            .take(500)
            .collect::<String>();
        let gift_wrap_fee: i64 = if payload.gift_wrap { 3500 } else { 0 };
        sqlx::query(
            r#"
            INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, shipping_cents, currency, status, buyer_note, gift_wrap, gift_wrap_fee_cents)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(order_id)
        .bind(checkout_id)
        .bind(auth.user_id)
        .bind(shop_id)
        .bind(shop_subtotal)
        .bind(shop_shipping)
        .bind(&currency)
        .bind(initial_order_status)
        .bind(&clean_buyer_note)
        .bind(payload.gift_wrap)
        .bind(gift_wrap_fee)
        .execute(&mut *tx)
        .await?;

        for (prod, qty, eff_price) in shop_items {
            let vid = variant_by_product.get(&prod.id).copied();
            let vlabel = variant_labels.get(&prod.id).cloned();

            sqlx::query("UPDATE products SET stock = stock - $1, updated_at = NOW() WHERE id = $2")
                .bind(qty)
                .bind(prod.id)
                .execute(&mut *tx)
                .await?;

            // Emit Low-Stock Alert to shop owner when remaining stock hits threshold
            let remaining = prod.stock - *qty;
            if remaining <= prod.low_stock_threshold
                && let Ok(Some(owner_id)) =
                    sqlx::query_scalar::<_, Uuid>("SELECT owner_id FROM shops WHERE id = $1")
                        .bind(shop_id)
                        .fetch_optional(&mut *tx)
                        .await
            {
                let alert = serde_json::json!({
                    "product_id": prod.id,
                    "shop_id": shop_id,
                    "buyer_id": owner_id,
                    "remaining_stock": remaining,
                    "threshold": prod.low_stock_threshold,
                    "notification_title": format!("Low Stock Alert: {}", prod.title),
                    "notification_body": format!("Only {} unit(s) left (threshold {}).", remaining, prod.low_stock_threshold)
                });
                let _ = enqueue_event(
                    &mut tx,
                    "product",
                    prod.id,
                    &state.config.kafka_topic_orders,
                    "LowStockAlert",
                    &alert,
                )
                .await;
            }

            sqlx::query(
                "INSERT INTO stock_movements (id, product_id, variant_id, delta, reason, reference_id) VALUES ($1, $2, $3, $4, 'checkout', $5)",
            )
            .bind(Uuid::now_v7())
            .bind(prod.id)
            .bind(vid)
            .bind(-*qty)
            .bind(order_id)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO order_items (id, order_id, product_id, variant_id, variant_label_snapshot, product_title_snapshot, unit_price_cents, quantity)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(order_id)
            .bind(prod.id)
            .bind(vid)
            .bind(vlabel)
            .bind(&prod.title)
            .bind(eff_price)
            .bind(qty)
            .execute(&mut *tx)
            .await?;
        }
    }

    // Write transactional outbox event for Kafka + Notification + Mailpit relay
    let event_payload = serde_json::json!({
        "checkout_id": checkout_id,
        "buyer_id": auth.user_id,
        "order_ids": created_order_ids,
        "total_cents": final_total,
        "discount_cents": discount_cents,
        "currency": currency,
        "notification_title": "Checkout Paid & Split",
        "notification_body": format!(
            "Paid {:.2} {} across {} shop order(s).",
            final_total as f64 / 100.0,
            currency,
            items_by_shop.len()
        )
    });
    enqueue_event(
        &mut tx,
        "checkout",
        checkout_id,
        &state.config.kafka_topic_orders,
        "CheckoutCompleted",
        &event_payload,
    )
    .await?;

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    let rows = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.checkout_id = $1
        ORDER BY o.created_at ASC
        "#,
    )
    .bind(checkout_id)
    .fetch_all(pool)
    .await?;

    let orders = hydrate_orders(pool, rows).await?;

    // Batch 15: Non-blocking live outbound webhook dispatch (`order.created`)
    for ord in &orders {
        crate::modules::commerce::dispatch_shop_webhooks(
            pool.clone(),
            ord.shop_id,
            "order.created",
            serde_json::json!({
                "order_id": ord.id,
                "subtotal_cents": ord.subtotal_cents,
                "currency": ord.currency,
                "status": ord.status
            }),
        );
    }

    // Batch 14: Real-time Anti-Fraud Checkout Risk Scoring
    let orders_10m: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE buyer_id = $1 AND created_at >= NOW() - INTERVAL '10 minutes'",
    )
    .bind(auth.user_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0);
    let age_hours: i64 = sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM (NOW() - created_at))::BIGINT / 3600 FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_one(pool)
    .await
    .unwrap_or(48);
    let total_qty: i32 = payload.items.iter().map(|i| i.quantity).sum();
    let risk = crate::infra::risk::assess_checkout_risk(&crate::infra::risk::CheckoutRiskInput {
        total_cents: final_total,
        item_count: total_qty,
        orders_last_10m: orders_10m,
        account_age_hours: age_hours,
    });
    if risk.flagged {
        state.metrics.inc_high_risk_checkout();
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "checkout.high_risk_flagged",
            "checkout",
            Some(checkout_id),
            serde_json::json!({ "score": risk.score, "reasons": risk.reasons, "total_cents": final_total }),
            None,
        )
        .await;
    }

    Ok((
        StatusCode::CREATED,
        Json(CheckoutResponse {
            checkout_id,
            idempotency_key,
            subtotal_cents: grand_subtotal,
            discount_cents,
            total_cents: final_total,
            currency,
            coupon_code: applied_coupon,
            payment_status: checkout_payment_status.to_string(),
            payment_intent_id,
            payment_client_secret,
            orders,
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/api/v1/webhooks/payments",
    tag = "Orders",
    request_body = PaymentWebhookEvent,
    responses(
        (status = 200, description = "HMAC-verified payment webhook processed idempotently", body = PaymentWebhookResponse),
        (status = 401, description = "Missing or invalid X-Payment-Signature", body = crate::error::ErrorEnvelope)
    )
)]
pub async fn handle_payment_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<PaymentWebhookResponse>, AppError> {
    let provided_sig = headers
        .get("x-payment-signature")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .ok_or_else(|| AppError::Unauthorized("missing X-Payment-Signature header".to_string()))?;

    let expected_sig =
        compute_hmac_sha256_hex(state.config.payment_webhook_secret.as_bytes(), &body);
    let provided_clean = provided_sig.strip_prefix("sha256=").unwrap_or(provided_sig);
    if !constant_time_eq(expected_sig.as_bytes(), provided_clean.as_bytes()) {
        return Err(AppError::Unauthorized(
            "invalid X-Payment-Signature".to_string(),
        ));
    }

    // Batch 11: Replay Attack Protection (optional X-Payment-Timestamp ±5 min + nonce dedup)
    if let Some(ts_hdr) = headers
        .get("x-payment-timestamp")
        .and_then(|v| v.to_str().ok())
    {
        let ts = ts_hdr
            .trim()
            .parse::<i64>()
            .map_err(|_| AppError::BadRequest("invalid X-Payment-Timestamp".to_string()))?;
        let skew = (Utc::now().timestamp() - ts).abs();
        if skew > 300 {
            state.metrics.inc_webhook_replay_blocked();
            return Err(AppError::Unauthorized(
                "webhook timestamp outside 5-minute replay window".to_string(),
            ));
        }
        let nonce_key = format!("webhook:nonce:{ts}:{expected_sig}");
        let claimed = if let Some(redis) = &state.redis {
            redis.set_nx_ex(&nonce_key, "1", 600).await
        } else {
            state.metrics.claim_webhook_nonce_local(&nonce_key)
        };
        if !claimed {
            state.metrics.inc_webhook_replay_blocked();
            return Err(AppError::Conflict(
                "duplicate payment webhook replay detected".to_string(),
            ));
        }
    }

    let event: PaymentWebhookEvent = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("invalid webhook JSON: {e}")))?;

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let pi_row: Option<(Uuid, Uuid, String, i64, String)> = sqlx::query_as(
        r#"
        SELECT checkout_id, buyer_id, status, amount_cents, TRIM(currency)
        FROM payment_intents
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(event.payment_intent_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (checkout_id, buyer_id, current_status, amount_cents, currency) =
        pi_row.ok_or_else(|| AppError::NotFound("payment intent not found".to_string()))?;

    if current_status != "pending_payment" {
        tx.commit().await?;
        return Ok(Json(PaymentWebhookResponse {
            payment_intent_id: event.payment_intent_id,
            checkout_id,
            status: current_status,
            already_processed: true,
        }));
    }

    let new_status = match event.event_type.as_str() {
        "payment_intent.succeeded" => {
            sqlx::query(
                "UPDATE payment_intents SET status = 'succeeded', external_ref = COALESCE($1, external_ref), updated_at = NOW() WHERE id = $2",
            )
            .bind(&event.external_ref)
            .bind(event.payment_intent_id)
            .execute(&mut *tx)
            .await?;

            sqlx::query("UPDATE checkouts SET payment_status = 'paid' WHERE id = $1")
                .bind(checkout_id)
                .execute(&mut *tx)
                .await?;

            sqlx::query(
                "UPDATE orders SET status = 'paid', updated_at = NOW() WHERE checkout_id = $1 AND status = 'pending_payment'",
            )
            .bind(checkout_id)
            .execute(&mut *tx)
            .await?;

            let payload = serde_json::json!({
                "checkout_id": checkout_id,
                "payment_intent_id": event.payment_intent_id,
                "buyer_id": buyer_id,
                "amount_cents": amount_cents,
                "currency": currency,
                "notification_title": "Payment Confirmed",
                "notification_body": format!("Your payment of {:.2} {} was confirmed.", amount_cents as f64 / 100.0, currency)
            });
            enqueue_event(
                &mut tx,
                "payment_intent",
                event.payment_intent_id,
                &state.config.kafka_topic_orders,
                "PaymentSucceeded",
                &payload,
            )
            .await?;

            "succeeded"
        }
        "payment_intent.failed" => {
            sqlx::query(
                "UPDATE payment_intents SET status = 'failed', external_ref = COALESCE($1, external_ref), updated_at = NOW() WHERE id = $2",
            )
            .bind(&event.external_ref)
            .bind(event.payment_intent_id)
            .execute(&mut *tx)
            .await?;

            sqlx::query("UPDATE checkouts SET payment_status = 'failed' WHERE id = $1")
                .bind(checkout_id)
                .execute(&mut *tx)
                .await?;

            let order_ids: Vec<Uuid> = sqlx::query_scalar(
                "UPDATE orders SET status = 'cancelled', updated_at = NOW() WHERE checkout_id = $1 AND status = 'pending_payment' RETURNING id",
            )
            .bind(checkout_id)
            .fetch_all(&mut *tx)
            .await?;

            for oid in order_ids {
                let items: Vec<(Uuid, Option<Uuid>, i32)> = sqlx::query_as(
                    "SELECT product_id, variant_id, quantity FROM order_items WHERE order_id = $1",
                )
                .bind(oid)
                .fetch_all(&mut *tx)
                .await?;

                for (pid, vid, qty) in items {
                    sqlx::query(
                        "UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2",
                    )
                    .bind(qty)
                    .bind(pid)
                    .execute(&mut *tx)
                    .await?;

                    if let Some(variant_id) = vid {
                        sqlx::query("UPDATE product_variants SET stock = stock + $1 WHERE id = $2")
                            .bind(qty)
                            .bind(variant_id)
                            .execute(&mut *tx)
                            .await?;
                    }

                    sqlx::query(
                        "INSERT INTO stock_movements (id, product_id, variant_id, delta, reason, reference_id) VALUES ($1, $2, $3, $4, 'payment_failed_release', $5)",
                    )
                    .bind(Uuid::now_v7())
                    .bind(pid)
                    .bind(vid)
                    .bind(qty)
                    .bind(oid)
                    .execute(&mut *tx)
                    .await?;
                }
            }

            "failed"
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "unsupported payment webhook event_type '{other}'"
            )));
        }
    };

    tx.commit().await?;

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    Ok(Json(PaymentWebhookResponse {
        payment_intent_id: event.payment_intent_id,
        checkout_id,
        status: new_status.to_string(),
        already_processed: false,
    }))
}

#[utoipa::path(
    post,
    path = "/api/v1/dev/payments/{id}/simulate",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Payment Intent ID")),
    request_body = SimulatePaymentRequest,
    responses((status = 200, description = "Dev simulator triggers signed payment webhook", body = PaymentWebhookResponse))
)]
pub async fn simulate_payment_intent_dev(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(payment_intent_id): Path<Uuid>,
    Json(payload): Json<SimulatePaymentRequest>,
) -> Result<Json<PaymentWebhookResponse>, AppError> {
    if state.config.is_production() {
        return Err(AppError::Forbidden(
            "dev payment simulator is disabled in production".to_string(),
        ));
    }
    let event_type = match payload.outcome.trim().to_lowercase().as_str() {
        "succeeded" | "success" | "paid" => "payment_intent.succeeded",
        "failed" | "fail" => "payment_intent.failed",
        _ => {
            return Err(AppError::BadRequest(
                "outcome must be 'succeeded' or 'failed'".to_string(),
            ));
        }
    };

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT buyer_id FROM payment_intents WHERE id = $1")
            .bind(payment_intent_id)
            .fetch_optional(pool)
            .await?;
    let buyer_id =
        owner.ok_or_else(|| AppError::NotFound("payment intent not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "cannot simulate payment for another user".to_string(),
        ));
    }

    let raw_body = serde_json::json!({
        "event_type": event_type,
        "payment_intent_id": payment_intent_id,
        "external_ref": format!("dev_sim_{}", Uuid::now_v7().simple())
    })
    .to_string();
    let sig = compute_hmac_sha256_hex(
        state.config.payment_webhook_secret.as_bytes(),
        raw_body.as_bytes(),
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-payment-signature",
        HeaderValue::from_str(&format!("sha256={sig}"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
    );

    handle_payment_webhook(State(state), headers, Bytes::from(raw_body)).await
}

pub async fn expire_stale_intents_once(
    pool: &sqlx::PgPool,
    kafka_topic: &str,
) -> Result<usize, AppError> {
    let mut tx = pool.begin().await?;
    let stale: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        r#"
        SELECT id, checkout_id, buyer_id
        FROM payment_intents
        WHERE status = 'pending_payment' AND expires_at < NOW()
        FOR UPDATE SKIP LOCKED
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    let expired_count = stale.len();
    for (pi_id, checkout_id, buyer_id) in stale {
        sqlx::query(
            "UPDATE payment_intents SET status = 'expired', updated_at = NOW() WHERE id = $1",
        )
        .bind(pi_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE checkouts SET payment_status = 'failed' WHERE id = $1")
            .bind(checkout_id)
            .execute(&mut *tx)
            .await?;

        let order_ids: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE orders SET status = 'cancelled', updated_at = NOW() WHERE checkout_id = $1 AND status = 'pending_payment' RETURNING id",
        )
        .bind(checkout_id)
        .fetch_all(&mut *tx)
        .await?;

        for oid in order_ids {
            let items: Vec<(Uuid, Option<Uuid>, i32)> = sqlx::query_as(
                "SELECT product_id, variant_id, quantity FROM order_items WHERE order_id = $1",
            )
            .bind(oid)
            .fetch_all(&mut *tx)
            .await?;

            for (pid, vid, qty) in items {
                sqlx::query(
                    "UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2",
                )
                .bind(qty)
                .bind(pid)
                .execute(&mut *tx)
                .await?;
                if let Some(variant_id) = vid {
                    sqlx::query("UPDATE product_variants SET stock = stock + $1 WHERE id = $2")
                        .bind(qty)
                        .bind(variant_id)
                        .execute(&mut *tx)
                        .await?;
                }
                sqlx::query(
                    "INSERT INTO stock_movements (id, product_id, variant_id, delta, reason, reference_id) VALUES ($1, $2, $3, $4, 'payment_expired_release', $5)",
                )
                .bind(Uuid::now_v7())
                .bind(pid)
                .bind(vid)
                .bind(qty)
                .bind(oid)
                .execute(&mut *tx)
                .await?;
            }
        }

        let event_payload = serde_json::json!({
            "payment_intent_id": pi_id,
            "checkout_id": checkout_id,
            "buyer_id": buyer_id,
            "notification_title": "Payment Intent Expired",
            "notification_body": "Your unpaid checkout expired and reserved stock was released."
        });
        enqueue_event(
            &mut tx,
            "payment_intent",
            pi_id,
            kafka_topic,
            "PaymentIntentExpired",
            &event_payload,
        )
        .await?;
    }

    tx.commit().await?;
    Ok(expired_count)
}

pub fn spawn_payment_reaper(
    state: AppState,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("payment reaper stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {}
            }
            let Some(pool) = &state.db else {
                continue;
            };
            match expire_stale_intents_once(pool, &state.config.kafka_topic_orders).await {
                Ok(n) if n > 0 => {
                    tracing::info!(expired = n, "payment reaper expired stale payment intents");
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(error = ?err, "payment reaper tick failed");
                }
            }
        }
    })
}

/// Finds cart items idle for at least `idle_minutes` that haven't been reminded yet,
/// emits an `AbandonedCartReminder` notification + outbox event per user, and stamps `reminded_at`.
pub async fn remind_abandoned_carts_once(
    pool: &sqlx::PgPool,
    kafka_topic: &str,
    idle_minutes: i64,
) -> Result<usize, AppError> {
    let mut tx = pool.begin().await?;
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        r#"
        SELECT user_id, COUNT(*)::bigint AS item_count
        FROM cart_items
        WHERE reminded_at IS NULL
          AND updated_at <= NOW() - ($1 || ' minutes')::interval
        GROUP BY user_id
        LIMIT 50
        "#,
    )
    .bind(idle_minutes.max(0))
    .fetch_all(&mut *tx)
    .await?;

    let count = rows.len();
    for (user_id, item_count) in rows {
        let title = "You left items in your cart!";
        let body = format!(
            "You still have {item_count} item(s) waiting in your cart. Complete checkout before stock runs out!"
        );
        sqlx::query(
            "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'abandoned_cart')",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(title)
        .bind(&body)
        .execute(&mut *tx)
        .await?;

        let ev = serde_json::json!({
            "buyer_id": user_id,
            "item_count": item_count,
            "notification_title": title,
            "notification_body": body
        });
        let _ = enqueue_event(
            &mut tx,
            "cart",
            user_id,
            kafka_topic,
            "AbandonedCartReminder",
            &ev,
        )
        .await;

        sqlx::query(
            "UPDATE cart_items SET reminded_at = NOW() WHERE user_id = $1 AND reminded_at IS NULL",
        )
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(count)
}

pub fn spawn_abandoned_cart_worker(
    state: AppState,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(300));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        tracing::info!("abandoned cart worker stopping cleanly");
                        break;
                    }
                }
                _ = interval.tick() => {}
            }
            let Some(pool) = &state.db else {
                continue;
            };
            match remind_abandoned_carts_once(pool, &state.config.kafka_topic_orders, 60).await {
                Ok(n) if n > 0 => {
                    tracing::info!(reminded_users = n, "sent abandoned cart reminders");
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(error = ?err, "abandoned cart worker tick failed");
                }
            }
        }
    })
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/payments/expire-stale",
    tag = "Orders",
    responses((status = 200, description = "Expired stale pending payment intents and restored reserved stock", body = ExpireIntentsResponse))
)]
pub async fn expire_stale_payment_intents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ExpireIntentsResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let expired_count = expire_stale_intents_once(pool, &state.config.kafka_topic_orders).await?;
    Ok(Json(ExpireIntentsResponse { expired_count }))
}

#[utoipa::path(
    get,
    path = "/api/v1/orders",
    tag = "Orders",
    params(OrderListQuery),
    responses((status = 200, description = "Cursor-paginated buyer split per-shop orders", body = [OrderDto]))
)]
pub async fn list_my_orders(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<OrderListQuery>,
) -> Result<(HeaderMap, Json<Vec<OrderDto>>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let mut rows = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.buyer_id = $1
          AND ($2::uuid IS NULL OR o.id < $2)
        ORDER BY o.id DESC
        LIMIT $3
        "#,
    )
    .bind(auth.user_id)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(pool)
    .await?;

    let mut headers = HeaderMap::new();
    if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        if let Some(last) = rows.last()
            && let Ok(val) = HeaderValue::from_str(&last.id.to_string())
        {
            headers.insert("x-next-cursor", val);
        }
    }

    Ok((headers, Json(hydrate_orders(pool, rows).await?)))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/orders",
    tag = "Orders",
    params(OrderListQuery),
    responses((status = 200, description = "Cursor-paginated incoming orders for seller's shops", body = [OrderDto]))
)]
pub async fn list_seller_orders(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<OrderListQuery>,
) -> Result<(HeaderMap, Json<Vec<OrderDto>>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = query.limit.unwrap_or(100).clamp(1, 100);
    let mut rows = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
          AND ($3::uuid IS NULL OR o.id < $3)
        ORDER BY o.id DESC
        LIMIT $4
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .bind(query.cursor)
    .bind(limit + 1)
    .fetch_all(pool)
    .await?;

    let mut headers = HeaderMap::new();
    if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        if let Some(last) = rows.last()
            && let Ok(val) = HeaderValue::from_str(&last.id.to_string())
        {
            headers.insert("x-next-cursor", val);
        }
    }

    Ok((headers, Json(hydrate_orders(pool, rows).await?)))
}

pub fn is_valid_transition(current: &str, next: &str) -> bool {
    matches!(
        (current, next),
        ("pending_payment", "paid")
            | ("pending_payment", "cancelled")
            | ("paid", "processing")
            | ("paid", "cancelled")
            | ("processing", "shipped")
            | ("processing", "cancelled")
            | ("shipped", "delivered")
    )
}

#[utoipa::path(
    patch,
    path = "/api/v1/seller/orders/{id}/status",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = UpdateOrderStatusRequest,
    responses((status = 200, description = "Order status updated", body = OrderDto))
)]
pub async fn update_seller_order_status(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateOrderStatusRequest>,
) -> Result<Json<OrderDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let next_status = payload.status.trim().to_lowercase();
    let mut tx = pool.begin().await?;

    let row = sqlx::query_as::<_, (Uuid, Uuid, String)>(
        r#"
        SELECT s.owner_id, o.buyer_id, o.status
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        FOR UPDATE OF o
        "#,
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("order {order_id} not found")))?;

    if row.0 != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    if !is_valid_transition(&row.2, &next_status) {
        return Err(AppError::BadRequest(format!(
            "cannot transition order from '{}' to '{}'",
            row.2, next_status
        )));
    }

    if next_status == "cancelled" {
        let items = sqlx::query_as::<_, (Uuid, i32)>(
            "SELECT product_id, quantity FROM order_items WHERE order_id = $1",
        )
        .bind(order_id)
        .fetch_all(&mut *tx)
        .await?;

        for (product_id, qty) in items {
            sqlx::query("UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2")
                .bind(qty)
                .bind(product_id)
                .execute(&mut *tx)
                .await?;

            sqlx::query(
                "INSERT INTO stock_movements (id, product_id, delta, reason, reference_id) VALUES ($1, $2, $3, 'order_cancelled', $4)",
            )
            .bind(Uuid::now_v7())
            .bind(product_id)
            .bind(qty)
            .bind(order_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    sqlx::query("UPDATE orders SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(&next_status)
        .bind(order_id)
        .execute(&mut *tx)
        .await?;

    if next_status == "shipped" {
        let tracking = format!("AP-{}", order_id.simple().to_string()[..10].to_uppercase());
        sqlx::query(
            "INSERT INTO shipments (id, order_id, carrier, tracking_number, stage) VALUES ($1, $2, 'Apirat Express', $3, 'packed') ON CONFLICT (order_id) DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(order_id)
        .bind(&tracking)
        .execute(&mut *tx)
        .await?;
    }

    let event_payload = serde_json::json!({
        "order_id": order_id,
        "buyer_id": row.1,
        "previous_status": row.2,
        "new_status": next_status,
        "notification_title": format!("Order {}", next_status.to_uppercase()),
        "notification_body": format!("Your order {} is now '{}'.", &order_id.to_string()[..8], next_status)
    });
    enqueue_event(
        &mut tx,
        "order",
        order_id,
        &state.config.kafka_topic_orders,
        "OrderStatusChanged",
        &event_payload,
    )
    .await?;

    tx.commit().await?;

    let updated = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_one(pool)
    .await?;

    let mut hydrated = hydrate_orders(pool, vec![updated]).await?;
    Ok(Json(hydrated.remove(0)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/seller/orders/{id}/ship",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = ShipOrderRequest,
    responses((status = 200, description = "Order marked shipped with carrier and tracking number", body = OrderDto))
)]
pub async fn ship_seller_order(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<ShipOrderRequest>,
) -> Result<Json<OrderDto>, AppError> {
    auth.require_seller_or_admin()?;
    let carrier = payload.carrier.trim().to_string();
    let tracking_number = payload.tracking_number.trim().to_string();
    if carrier.len() < 2 || tracking_number.len() < 4 {
        return Err(AppError::BadRequest(
            "carrier (min 2 chars) and tracking_number (min 4 chars) are required".to_string(),
        ));
    }

    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row = sqlx::query_as::<_, (Uuid, Uuid, String)>(
        r#"
        SELECT s.owner_id, o.buyer_id, o.status
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        FOR UPDATE OF o
        "#,
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("order {order_id} not found")))?;

    if row.0 != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }
    if row.2 != "paid" && row.2 != "processing" && row.2 != "shipped" {
        return Err(AppError::BadRequest(format!(
            "cannot ship order in status '{}'",
            row.2
        )));
    }

    sqlx::query("UPDATE orders SET status = 'shipped', updated_at = NOW() WHERE id = $1")
        .bind(order_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO shipments (id, order_id, carrier, tracking_number, stage)
        VALUES ($1, $2, $3, $4, 'in_transit')
        ON CONFLICT (order_id)
        DO UPDATE SET carrier = EXCLUDED.carrier, tracking_number = EXCLUDED.tracking_number, stage = 'in_transit', updated_at = NOW()
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(&carrier)
    .bind(&tracking_number)
    .execute(&mut *tx)
    .await?;

    let notif_title = format!("Order Shipped via {carrier}");
    let notif_body = format!(
        "Tracking number: {tracking_number} for order {}.",
        &order_id.to_string()[..8]
    );
    sqlx::query(
        "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'order_shipped')",
    )
    .bind(Uuid::now_v7())
    .bind(row.1)
    .bind(&notif_title)
    .bind(&notif_body)
    .execute(&mut *tx)
    .await?;

    let event_payload = serde_json::json!({
        "order_id": order_id,
        "buyer_id": row.1,
        "carrier": carrier,
        "tracking_number": tracking_number,
        "notification_title": notif_title,
        "notification_body": notif_body
    });
    enqueue_event(
        &mut tx,
        "order",
        order_id,
        &state.config.kafka_topic_orders,
        "OrderShipped",
        &event_payload,
    )
    .await?;

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "order.shipped",
        "order",
        Some(order_id),
        serde_json::json!({ "carrier": carrier, "tracking_number": tracking_number }),
        None,
    )
    .await;

    let updated = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_one(pool)
    .await?;

    let mut hydrated = hydrate_orders(pool, vec![updated]).await?;
    let shipped_ord = hydrated.remove(0);
    crate::modules::commerce::dispatch_shop_webhooks(
        pool.clone(),
        shipped_ord.shop_id,
        "order.shipped",
        serde_json::json!({
            "order_id": shipped_ord.id,
            "carrier": shipped_ord.carrier,
            "tracking_number": shipped_ord.tracking_number
        }),
    );
    Ok(Json(shipped_ord))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSellerNoteRequest {
    pub seller_internal_note: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerOrderNoteResponse {
    pub order_id: Uuid,
    pub seller_internal_note: String,
}

pub async fn update_seller_order_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateSellerNoteRequest>,
) -> Result<Json<SellerOrderNoteResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let note: String = payload.seller_internal_note.trim().chars().take(1000).collect();
    sqlx::query("UPDATE orders SET seller_internal_note = $1, updated_at = NOW() WHERE id = $2")
        .bind(&note)
        .bind(order_id)
        .execute(pool)
        .await?;

    Ok(Json(SellerOrderNoteResponse {
        order_id,
        seller_internal_note: note,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CancelOrderRequest {
    pub reason_code: Option<String>,
}

#[utoipa::path(
    post,
    path = "/api/v1/orders/{id}/cancel",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Order ID")),
    responses((status = 200, description = "Order cancelled by buyer and stock restored", body = OrderDto))
)]
pub async fn cancel_my_order(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    payload: Option<Json<CancelOrderRequest>>,
) -> Result<Json<OrderDto>, AppError> {
    let cancel_reason_code = payload
        .and_then(|Json(p)| p.reason_code)
        .map(|s| s.trim().to_lowercase())
        .filter(|code| {
            matches!(
                code.as_str(),
                "changed_mind" | "wrong_address" | "out_of_stock" | "delivery_delay" | "other"
            )
        })
        .unwrap_or_default();
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Uuid, String, i64)> =
        sqlx::query_as("SELECT buyer_id, shop_id, status, subtotal_cents FROM orders WHERE id = $1 FOR UPDATE")
            .bind(order_id)
            .fetch_optional(&mut *tx)
            .await?;

    let (buyer_id, shop_id, current_status, subtotal_cents) =
        row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only cancel your own orders".to_string(),
        ));
    }
    if current_status != "pending_payment" && current_status != "paid" {
        return Err(AppError::BadRequest(format!(
            "cannot self-cancel order in status '{current_status}'"
        )));
    }

    let items: Vec<(Uuid, Option<Uuid>, i32)> = sqlx::query_as(
        "SELECT product_id, variant_id, quantity FROM order_items WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_all(&mut *tx)
    .await?;

    for (pid, vid, qty) in items {
        sqlx::query("UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2")
            .bind(qty)
            .bind(pid)
            .execute(&mut *tx)
            .await?;
        if let Some(variant_id) = vid {
            sqlx::query("UPDATE product_variants SET stock = stock + $1 WHERE id = $2")
                .bind(qty)
                .bind(variant_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "INSERT INTO stock_movements (id, product_id, variant_id, delta, reason, reference_id) VALUES ($1, $2, $3, $4, 'buyer_cancelled', $5)",
        )
        .bind(Uuid::now_v7())
        .bind(pid)
        .bind(vid)
        .bind(qty)
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE orders SET status = 'cancelled', cancel_reason_code = $2, updated_at = NOW() WHERE id = $1")
        .bind(order_id)
        .bind(&cancel_reason_code)
        .execute(&mut *tx)
        .await?;

    // Batch 16: Automatic idempotent wallet refund when cancelling a paid order
    if current_status == "paid" && subtotal_cents > 0 {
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
            r#"
            INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason)
            VALUES ($1, $2, $3, 0, 'order_cancelled_refund')
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(buyer_id)
        .bind(subtotal_cents)
        .execute(&mut *tx)
        .await?;
    }

    let ev = serde_json::json!({
        "order_id": order_id,
        "buyer_id": buyer_id,
        "notification_title": "Order Cancelled",
        "notification_body": if current_status == "paid" {
            format!("Order {} was cancelled, stock restored, and {} THB refunded to wallet.", &order_id.to_string()[..8], subtotal_cents / 100)
        } else {
            format!("Order {} was cancelled and stock restored.", &order_id.to_string()[..8])
        }
    });
    enqueue_event(
        &mut tx,
        "order",
        order_id,
        &state.config.kafka_topic_orders,
        "OrderCancelled",
        &ev,
    )
    .await?;

    tx.commit().await?;

    // Batch 16: Live outbound webhook dispatch (`order.cancelled`)
    crate::modules::commerce::dispatch_shop_webhooks(
        pool.clone(),
        shop_id,
        "order.cancelled",
        serde_json::json!({
            "order_id": order_id,
            "previous_status": current_status,
            "refunded_cents": if current_status == "paid" { subtotal_cents } else { 0 }
        }),
    );

    if let Some(redis) = &state.redis {
        redis.invalidate_prefix("catalog:products:default").await;
    }

    let updated = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_one(pool)
    .await?;

    let mut hydrated = hydrate_orders(pool, vec![updated]).await?;
    Ok(Json(hydrated.remove(0)))
}

#[utoipa::path(
    post,
    path = "/api/v1/orders/{id}/return",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Order ID")),
    request_body = CreateReturnRequest,
    responses((status = 201, description = "Return request submitted", body = ReturnRequestDto))
)]
pub async fn request_return(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<CreateReturnRequest>,
) -> Result<(StatusCode, Json<ReturnRequestDto>), AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let reason = payload.reason.trim().to_string();
    if reason.len() < 4 {
        return Err(AppError::BadRequest(
            "return reason must be at least 4 characters".to_string(),
        ));
    }

    let order_info: Option<(Uuid, String, String)> = sqlx::query_as(
        r#"
        SELECT o.buyer_id, o.status, s.name
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;

    let (buyer_id, status, shop_name) =
        order_info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id {
        return Err(AppError::Forbidden(
            "you can only request returns on your own orders".to_string(),
        ));
    }
    if status != "delivered" && status != "shipped" && status != "paid" {
        return Err(AppError::BadRequest(format!(
            "cannot request return for order in status '{status}'"
        )));
    }

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        r#"
        INSERT INTO return_requests (id, order_id, buyer_id, reason)
        VALUES ($1, $2, $3, $4)
        RETURNING created_at
        "#,
    )
    .bind(id)
    .bind(order_id)
    .bind(auth.user_id)
    .bind(&reason)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ReturnRequestDto {
            id,
            order_id,
            buyer_id: auth.user_id,
            shop_name,
            reason,
            status: "requested".to_string(),
            resolution_note: String::new(),
            created_at,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/returns",
    tag = "Orders",
    responses((status = 200, description = "Return requests visible to current user", body = [ReturnRequestDto]))
)]
pub async fn list_returns(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ReturnRequestDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let items = sqlx::query_as::<_, ReturnRequestDto>(
        r#"
        SELECT r.id, r.order_id, r.buyer_id, s.name AS shop_name, r.reason, r.status, r.resolution_note, r.created_at
        FROM return_requests r
        JOIN orders o ON o.id = r.order_id
        JOIN shops s ON s.id = o.shop_id
        WHERE r.buyer_id = $1 OR s.owner_id = $1 OR $2 = 'admin'
        ORDER BY r.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(items))
}

#[utoipa::path(
    patch,
    path = "/api/v1/seller/returns/{id}",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Return request ID")),
    request_body = ResolveReturnRequest,
    responses((status = 200, description = "Return request resolved", body = ReturnRequestDto))
)]
pub async fn resolve_return_request(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(return_id): Path<Uuid>,
    Json(payload): Json<ResolveReturnRequest>,
) -> Result<Json<ReturnRequestDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let decision = payload.decision.trim().to_lowercase();
    if decision != "approved" && decision != "rejected" {
        return Err(AppError::BadRequest(
            "decision must be 'approved' or 'rejected'".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let info: Option<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
        r#"
        SELECT r.order_id, r.buyer_id, s.owner_id, r.status, s.name
        FROM return_requests r
        JOIN orders o ON o.id = r.order_id
        JOIN shops s ON s.id = o.shop_id
        WHERE r.id = $1
        FOR UPDATE OF r
        "#,
    )
    .bind(return_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (order_id, buyer_id, owner_id, current_status, shop_name) =
        info.ok_or_else(|| AppError::NotFound("return request not found".to_string()))?;

    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this return".to_string(),
        ));
    }
    if current_status != "requested" {
        return Err(AppError::BadRequest(
            "return request has already been resolved".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE return_requests SET status = $1, resolution_note = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(&decision)
    .bind(payload.resolution_note.trim())
    .bind(return_id)
    .execute(&mut *tx)
    .await?;

    if decision == "approved" {
        let refund_cents: i64 = sqlx::query_scalar(
            "UPDATE orders SET status = 'refunded', updated_at = NOW() WHERE id = $1 RETURNING subtotal_cents",
        )
        .bind(order_id)
        .fetch_one(&mut *tx)
        .await?;

        // Batch 8: Credit refunded amount to buyer's wallet account + ledger
        sqlx::query(
            r#"
            INSERT INTO wallet_accounts (user_id, balance_cents, points)
            VALUES ($1, $2, 0)
            ON CONFLICT (user_id)
            DO UPDATE SET balance_cents = wallet_accounts.balance_cents + EXCLUDED.balance_cents, updated_at = NOW()
            "#,
        )
        .bind(buyer_id)
        .bind(refund_cents)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason, reference_id) VALUES ($1, $2, $3, 0, 'return_refund', $4)",
        )
        .bind(Uuid::now_v7())
        .bind(buyer_id)
        .bind(refund_cents)
        .bind(order_id)
        .execute(&mut *tx)
        .await?;

        let items = sqlx::query_as::<_, (Uuid, i32)>(
            "SELECT product_id, quantity FROM order_items WHERE order_id = $1",
        )
        .bind(order_id)
        .fetch_all(&mut *tx)
        .await?;
        for (pid, qty) in items {
            sqlx::query("UPDATE products SET stock = stock + $1, updated_at = NOW() WHERE id = $2")
                .bind(qty)
                .bind(pid)
                .execute(&mut *tx)
                .await?;

            sqlx::query(
                "INSERT INTO stock_movements (id, product_id, delta, reason, reference_id) VALUES ($1, $2, $3, 'return_approved', $4)",
            )
            .bind(Uuid::now_v7())
            .bind(pid)
            .bind(qty)
            .bind(order_id)
            .execute(&mut *tx)
            .await?;
        }

        // Reconcile seller ledger: if an order_payout settlement already exists, record a negative refund_clawback entry
        if let Some((shop_id, gross_cents, fee_cents, net_cents)) = sqlx::query_as::<_, (Uuid, i64, i64, i64)>(
            "SELECT shop_id, gross_cents, platform_fee_cents, net_payout_cents FROM settlements WHERE order_id = $1 AND kind = 'order_payout'",
        )
        .bind(order_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            sqlx::query(
                r#"
                INSERT INTO settlements (id, shop_id, order_id, kind, gross_cents, platform_fee_cents, net_payout_cents, status)
                VALUES ($1, $2, $3, 'refund_clawback', $4, $5, $6, 'pending')
                ON CONFLICT (order_id, kind) DO NOTHING
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(shop_id)
            .bind(order_id)
            .bind(-gross_cents)
            .bind(-fee_cents)
            .bind(-net_cents)
            .execute(&mut *tx)
            .await?;
        }
    }

    let event_payload = serde_json::json!({
        "return_id": return_id,
        "order_id": order_id,
        "buyer_id": buyer_id,
        "decision": decision,
        "notification_title": format!("Return {}", decision.to_uppercase()),
        "notification_body": format!("Return request for {} order {} was {}.", shop_name, &order_id.to_string()[..8], decision)
    });
    enqueue_event(
        &mut tx,
        "return",
        return_id,
        &state.config.kafka_topic_orders,
        "ReturnResolved",
        &event_payload,
    )
    .await?;

    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "return.resolved",
        "return_request",
        Some(return_id),
        serde_json::json!({ "order_id": order_id, "decision": decision }),
        None,
    )
    .await;

    let dto = sqlx::query_as::<_, ReturnRequestDto>(
        r#"
        SELECT r.id, r.order_id, r.buyer_id, s.name AS shop_name, r.reason, r.status, r.resolution_note, r.created_at
        FROM return_requests r
        JOIN orders o ON o.id = r.order_id
        JOIN shops s ON s.id = o.shop_id
        WHERE r.id = $1
        "#,
    )
    .bind(return_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[utoipa::path(
    get,
    path = "/api/v1/cart",
    tag = "Orders",
    responses((status = 200, description = "Persistent server-side shopping cart for cross-device sync", body = [ServerCartItemDto]))
)]
pub async fn get_cart(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ServerCartItemDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ServerCartItemDto>(
        r#"
        SELECT c.id, c.product_id, c.variant_id, p.title,
               pv.label AS variant_label,
               COALESCE(pv.price_cents, p.price_cents) AS unit_price_cents,
               TRIM(p.currency) AS currency,
               COALESCE(pv.stock, p.stock) AS stock,
               p.shop_id,
               c.quantity
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        LEFT JOIN product_variants pv ON pv.id = c.variant_id
        WHERE c.user_id = $1 AND p.is_active = TRUE
        ORDER BY c.updated_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(rows))
}

#[utoipa::path(
    put,
    path = "/api/v1/cart/items",
    tag = "Orders",
    request_body = UpsertCartItemsRequest,
    responses((status = 200, description = "Cart items synced or merged", body = [ServerCartItemDto]))
)]
pub async fn upsert_cart_items(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpsertCartItemsRequest>,
) -> Result<Json<Vec<ServerCartItemDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    if !payload.merge {
        sqlx::query("DELETE FROM cart_items WHERE user_id = $1")
            .bind(auth.user_id)
            .execute(&mut *tx)
            .await?;
    }

    for item in &payload.items {
        if item.quantity <= 0 {
            continue;
        }
        sqlx::query(
            r#"
            INSERT INTO cart_items (id, user_id, product_id, variant_id, quantity, updated_at)
            VALUES ($1, $2, $3, $4, $5, NOW())
            ON CONFLICT (user_id, product_id, COALESCE(variant_id, '00000000-0000-0000-0000-000000000000'::uuid))
            DO UPDATE SET quantity = CASE WHEN $6 THEN cart_items.quantity + EXCLUDED.quantity ELSE EXCLUDED.quantity END,
                          updated_at = NOW()
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(auth.user_id)
        .bind(item.product_id)
        .bind(item.variant_id)
        .bind(item.quantity)
        .bind(payload.merge)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    get_cart(State(state), auth).await
}

#[utoipa::path(
    delete,
    path = "/api/v1/cart/items/{product_id}",
    tag = "Orders",
    params(("product_id" = Uuid, Path, description = "Product ID")),
    responses((status = 204, description = "Cart item removed"))
)]
pub async fn remove_cart_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM cart_items WHERE user_id = $1 AND product_id = $2")
        .bind(auth.user_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/api/v1/cart",
    tag = "Orders",
    responses((status = 204, description = "Server cart cleared"))
)]
pub async fn clear_cart(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM cart_items WHERE user_id = $1")
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/api/v1/orders/{id}/invoice",
    tag = "Orders",
    params(
        ("id" = Uuid, Path, description = "Order ID"),
        InvoiceQuery
    ),
    responses((status = 200, description = "Order tax invoice (JSON or printable HTML with ?format=html)", body = OrderInvoiceDto))
)]
pub async fn get_order_invoice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Query(query): Query<InvoiceQuery>,
) -> Result<Response, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct InvoiceOrderRow {
        buyer_id: Uuid,
        owner_id: Uuid,
        shop_name: String,
        buyer_email: String,
        status: String,
        subtotal_cents: i64,
        currency: String,
        created_at: DateTime<Utc>,
    }

    let row = sqlx::query_as::<_, InvoiceOrderRow>(
        r#"
        SELECT o.buyer_id, s.owner_id, s.name AS shop_name, u.email AS buyer_email,
               o.status, o.subtotal_cents, TRIM(o.currency) AS currency, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        JOIN users u ON u.id = o.buyer_id
        WHERE o.id = $1
        "#,
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("order not found".to_string()))?;

    let InvoiceOrderRow {
        buyer_id,
        owner_id,
        shop_name,
        buyer_email,
        status,
        subtotal_cents,
        currency,
        created_at,
    } = row;
    if buyer_id != auth.user_id && owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "not authorized to view this invoice".to_string(),
        ));
    }

    let items = sqlx::query_as::<_, OrderItemDto>(
        "SELECT id, order_id, product_id, product_title_snapshot, unit_price_cents, quantity FROM order_items WHERE order_id = $1 ORDER BY id ASC",
    )
    .bind(order_id)
    .fetch_all(pool)
    .await?;

    let vat_cents = (subtotal_cents * 7) / 107;
    let invoice_number = format!("INV-{}", order_id.simple().to_string()[..10].to_uppercase());
    let dto = OrderInvoiceDto {
        invoice_number: invoice_number.clone(),
        order_id,
        shop_name: shop_name.clone(),
        buyer_email: buyer_email.clone(),
        status: status.clone(),
        currency: currency.clone(),
        subtotal_cents,
        vat_cents,
        total_cents: subtotal_cents,
        issued_at: created_at,
        items,
    };

    if query
        .format
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case("html"))
    {
        let rows_html: String = dto
            .items
            .iter()
            .map(|i| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{:.2} {}</td></tr>",
                    i.product_title_snapshot,
                    i.quantity,
                    (i.unit_price_cents * i64::from(i.quantity)) as f64 / 100.0,
                    currency
                )
            })
            .collect();
        let html = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{invoice_number}</title><style>body{{font-family:system-ui;max-width:720px;margin:24px auto;padding:16px}}table{{width:100%;border-collapse:collapse;margin-top:16px}}td,th{{border-bottom:1px solid #ddd;padding:8px;text-align:left}}</style></head><body><h1>Tax Invoice {invoice_number}</h1><p><strong>Shop:</strong> {shop_name}<br><strong>Buyer:</strong> {buyer_email}<br><strong>Status:</strong> {status}</p><table><thead><tr><th>Item</th><th>Qty</th><th>Amount</th></tr></thead><tbody>{rows_html}</tbody></table><p><strong>Included VAT (7%):</strong> {:.2} {currency}<br><strong>Total:</strong> {:.2} {currency}</p></body></html>",
            vat_cents as f64 / 100.0,
            subtotal_cents as f64 / 100.0,
        );
        return Ok(([(CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response());
    }

    Ok(Json(dto).into_response())
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/orders/{id}/packing-slip",
    tag = "Orders",
    params(("id" = Uuid, Path, description = "Order ID")),
    responses((status = 200, description = "Printable HTML packing slip and carrier label"))
)]
pub async fn get_seller_packing_slip(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT s.owner_id, s.name, u.display_name FROM orders o JOIN shops s ON s.id = o.shop_id JOIN users u ON u.id = o.buyer_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;

    let (owner_id, shop_name, buyer_name) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let shipment: Option<(String, String, String)> =
        sqlx::query_as("SELECT carrier, tracking_number, stage FROM shipments WHERE order_id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;

    let (carrier, tracking, stage) = shipment.unwrap_or_else(|| {
        (
            "Apirat Express".to_string(),
            format!(
                "PENDING-{}",
                order_id.simple().to_string()[..8].to_uppercase()
            ),
            "unshipped".to_string(),
        )
    });

    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Packing Slip {order_id}</title></head><body style=\"font-family:monospace;max-width:480px;margin:24px auto;border:2px solid #000;padding:16px\"><h2>PACKING SLIP</h2><p>FROM: {shop_name}<br>TO: {buyer_name}<br>ORDER: {order_id}<br>CARRIER: {carrier}<br>TRACKING: <strong>{tracking}</strong> ({stage})</p></body></html>"
    );

    Ok(([(CONTENT_TYPE, "text/html; charset=utf-8")], html))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ShareCartItemInput {
    pub product_id: Uuid,
    pub variant_id: Option<Uuid>,
    pub quantity: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSharedCartRequest {
    pub items: Vec<ShareCartItemInput>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharedCartResponse {
    pub code: String,
    pub expires_at: DateTime<Utc>,
    pub items: Vec<ShareCartItemInput>,
}

pub async fn create_shared_cart(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSharedCartRequest>,
) -> Result<(StatusCode, Json<SharedCartResponse>), AppError> {
    if payload.items.is_empty() || payload.items.len() > 50 {
        return Err(AppError::BadRequest(
            "items must contain between 1 and 50 entries".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let code = Uuid::now_v7().simple().to_string()[..10].to_uppercase();
    let expires_at = Utc::now() + chrono::Duration::days(7);
    let items_json = serde_json::to_value(&payload.items)
        .map_err(|e| AppError::Internal(e.to_string()))?;

    sqlx::query(
        "INSERT INTO shared_carts (code, creator_id, items, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(&code)
    .bind(auth.user_id)
    .bind(&items_json)
    .bind(expires_at)
    .execute(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(SharedCartResponse {
            code,
            expires_at,
            items: payload.items,
        }),
    ))
}

pub async fn get_shared_cart(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<SharedCartResponse>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(serde_json::Value, DateTime<Utc>)> = sqlx::query_as(
        "SELECT items, expires_at FROM shared_carts WHERE UPPER(code) = UPPER($1) AND expires_at > NOW()",
    )
    .bind(code.trim())
    .fetch_optional(&pool)
    .await?;

    let (items_val, expires_at) =
        row.ok_or_else(|| AppError::NotFound("shared cart not found or expired".to_string()))?;
    let items: Vec<ShareCartItemInput> =
        serde_json::from_value(items_val).map_err(|e| AppError::Internal(e.to_string()))?;

    Ok(Json(SharedCartResponse {
        code: code.trim().to_uppercase(),
        expires_at,
        items,
    }))
}

/// Returns up to 12 distinct active products previously purchased by the buyer for 1-click reorder.
pub async fn list_buy_again_products(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<crate::modules::catalog::ProductSummaryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, crate::modules::catalog::ProductSummaryDto>(
        r#"
        SELECT p.id, p.shop_id, p.category_id, p.title, p.slug, p.description, p.image_url,
               p.price_cents, TRIM(p.currency) AS currency, p.stock, p.is_active, p.created_at
        FROM products p
        JOIN (
            SELECT oi.product_id, MAX(o.created_at) AS last_bought
            FROM order_items oi
            JOIN orders o ON o.id = oi.order_id
            WHERE o.buyer_id = $1 AND o.status NOT IN ('cancelled', 'refunded')
            GROUP BY oi.product_id
        ) recent ON recent.product_id = p.id
        WHERE p.is_active = TRUE
        ORDER BY recent.last_bought DESC
        LIMIT 12
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OrderTimelineEventDto {
    pub event: String,
    pub detail: String,
    pub occurred_at: DateTime<Utc>,
}

/// Chronological order lifecycle timeline aggregating order, shipment, return, and dispute events.
pub async fn get_order_timeline(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<Vec<OrderTimelineEventDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct OrderTimelineMeta {
        buyer_id: Uuid,
        owner_id: Uuid,
        status: String,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    }

    let order_row = sqlx::query_as::<_, OrderTimelineMeta>(
        "SELECT o.buyer_id, s.owner_id, o.status, o.created_at, o.updated_at FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;

    let meta = order_row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    let (buyer_id, owner_id, status, created_at, updated_at) = (
        meta.buyer_id,
        meta.owner_id,
        meta.status,
        meta.created_at,
        meta.updated_at,
    );
    if buyer_id != auth.user_id && owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "cannot view timeline for this order".to_string(),
        ));
    }

    let mut events = vec![OrderTimelineEventDto {
        event: "order_created".to_string(),
        detail: "Order placed".to_string(),
        occurred_at: created_at,
    }];
    if status != "pending_payment" {
        events.push(OrderTimelineEventDto {
            event: format!("status_{status}"),
            detail: format!("Order status updated to {status}"),
            occurred_at: updated_at,
        });
    }

    if let Some((reason, r_status, r_at)) = sqlx::query_as::<_, (String, String, DateTime<Utc>)>(
        "SELECT reason, status, created_at FROM return_requests WHERE order_id = $1 LIMIT 1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?
    {
        events.push(OrderTimelineEventDto {
            event: format!("return_{r_status}"),
            detail: reason,
            occurred_at: r_at,
        });
    }

    if let Some((reason, d_status, d_at)) = sqlx::query_as::<_, (String, String, DateTime<Utc>)>(
        "SELECT reason, status, created_at FROM order_disputes WHERE order_id = $1 LIMIT 1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?
    {
        events.push(OrderTimelineEventDto {
            event: format!("dispute_{d_status}"),
            detail: reason,
            occurred_at: d_at,
        });
    }

    events.sort_by_key(|e| e.occurred_at);
    Ok(Json(events))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeliverOrderRequest {
    pub delivery_photo_url: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeliverOrderResponse {
    pub order_id: Uuid,
    pub status: String,
    pub delivery_photo_url: Option<String>,
    pub delivered_at: DateTime<Utc>,
}

/// Proof-of-Delivery endpoint marking an order delivered with optional photo proof and firing `order.delivered` webhook.
pub async fn deliver_seller_order(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<DeliverOrderRequest>,
) -> Result<Json<DeliverOrderResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT s.owner_id, o.shop_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let (owner_id, shop_id) =
        row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let photo = payload
        .delivery_photo_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let delivered_at: DateTime<Utc> = sqlx::query_scalar(
        "UPDATE orders SET status = 'delivered', delivery_photo_url = $1, delivered_at = NOW(), updated_at = NOW() WHERE id = $2 RETURNING delivered_at",
    )
    .bind(&photo)
    .bind(order_id)
    .fetch_one(pool)
    .await?;

    crate::modules::commerce::dispatch_shop_webhooks(
        pool.clone(),
        shop_id,
        "order.delivered",
        serde_json::json!({
            "order_id": order_id,
            "delivery_photo_url": photo,
            "delivered_at": delivered_at
        }),
    );

    Ok(Json(DeliverOrderResponse {
        order_id,
        status: "delivered".to_string(),
        delivery_photo_url: photo,
        delivered_at,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShipmentCheckpointDto {
    pub id: Uuid,
    pub order_id: Uuid,
    pub location: String,
    pub status_note: String,
    pub occurred_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddCheckpointRequest {
    pub location: String,
    pub status_note: String,
}

pub async fn list_tracking_checkpoints(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<Vec<ShipmentCheckpointDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1 AND (o.buyer_id = $2 OR s.owner_id = $2 OR $3 = 'admin'))",
    )
    .bind(order_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;
    if !allowed {
        return Err(AppError::Forbidden(
            "cannot view tracking for this order".to_string(),
        ));
    }

    let rows = sqlx::query_as::<_, ShipmentCheckpointDto>(
        "SELECT id, order_id, location, status_note, occurred_at FROM shipment_checkpoints WHERE order_id = $1 ORDER BY occurred_at ASC",
    )
    .bind(order_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_tracking_checkpoint(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<AddCheckpointRequest>,
) -> Result<(StatusCode, Json<ShipmentCheckpointDto>), AppError> {
    auth.require_seller_or_admin()?;
    let loc = payload.location.trim().to_string();
    let note = payload.status_note.trim().to_string();
    if loc.len() < 2 || note.len() < 2 {
        return Err(AppError::BadRequest(
            "location and status_note are required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ShipmentCheckpointDto>(
        "INSERT INTO shipment_checkpoints (id, order_id, location, status_note) VALUES ($1, $2, $3, $4) RETURNING id, order_id, location, status_note, occurred_at",
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(&loc)
    .bind(&note)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmReceiptResponse {
    pub order_id: Uuid,
    pub status: String,
    pub bonus_points_awarded: i32,
    pub buyer_confirmed_at: DateTime<Utc>,
}

/// Buyer confirms parcel receipt (idempotent): marks order delivered and awards +20 loyalty points once.
pub async fn confirm_order_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<ConfirmReceiptResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT buyer_id, status, buyer_confirmed_at FROM orders WHERE id = $1 FOR UPDATE",
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (buyer_id, status, confirmed_at) =
        row.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id {
        return Err(AppError::Forbidden(
            "you can only confirm your own orders".to_string(),
        ));
    }
    if !matches!(status.as_str(), "shipped" | "delivered" | "paid" | "processing") {
        return Err(AppError::BadRequest(format!(
            "cannot confirm receipt for order in status '{status}'"
        )));
    }
    if let Some(prev_at) = confirmed_at {
        tx.commit().await?;
        return Ok(Json(ConfirmReceiptResponse {
            order_id,
            status: "delivered".to_string(),
            bonus_points_awarded: 0,
            buyer_confirmed_at: prev_at,
        }));
    }

    let now_ts: DateTime<Utc> = sqlx::query_scalar(
        "UPDATE orders SET status = 'delivered', buyer_confirmed_at = NOW(), delivered_at = COALESCE(delivered_at, NOW()), updated_at = NOW() WHERE id = $1 RETURNING buyer_confirmed_at",
    )
    .bind(order_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, 0, 20)
        ON CONFLICT (user_id)
        DO UPDATE SET points = wallet_accounts.points + 20, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, 0, 20, 'order_receipt_confirmed')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(ConfirmReceiptResponse {
        order_id,
        status: "delivered".to_string(),
        bonus_points_awarded: 20,
        buyer_confirmed_at: now_ts,
    }))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct OrderPackingCheckDto {
    pub order_id: Uuid,
    pub items_verified: bool,
    pub bubble_wrapped: bool,
    pub label_attached: bool,
    pub checked_by: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPackingCheckRequest {
    pub items_verified: bool,
    pub bubble_wrapped: bool,
    pub label_attached: bool,
    #[serde(default)]
    pub checked_by: String,
}

pub async fn get_packing_check(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<OrderPackingCheckDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, OrderPackingCheckDto>(
        "SELECT order_id, items_verified, bubble_wrapped, label_attached, checked_by FROM order_packing_checks WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(OrderPackingCheckDto {
        order_id,
        items_verified: false,
        bubble_wrapped: false,
        label_attached: false,
        checked_by: String::new(),
    });

    Ok(Json(row))
}

pub async fn upsert_packing_check(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpsertPackingCheckRequest>,
) -> Result<Json<OrderPackingCheckDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, OrderPackingCheckDto>(
        r#"
        INSERT INTO order_packing_checks (order_id, items_verified, bubble_wrapped, label_attached, checked_by, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (order_id)
        DO UPDATE SET
            items_verified = EXCLUDED.items_verified,
            bubble_wrapped = EXCLUDED.bubble_wrapped,
            label_attached = EXCLUDED.label_attached,
            checked_by = EXCLUDED.checked_by,
            updated_at = NOW()
        RETURNING order_id, items_verified, bubble_wrapped, label_attached, checked_by
        "#,
    )
    .bind(order_id)
    .bind(payload.items_verified)
    .bind(payload.bubble_wrapped)
    .bind(payload.label_attached)
    .bind(payload.checked_by.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDeliverySlotRequest {
    pub delivery_slot: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeliverySlotResponse {
    pub order_id: Uuid,
    pub delivery_slot: String,
}

pub async fn update_order_delivery_slot(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateDeliverySlotRequest>,
) -> Result<Json<DeliverySlotResponse>, AppError> {
    let slot = payload.delivery_slot.trim().to_lowercase();
    if !matches!(slot.as_str(), "anytime" | "morning" | "afternoon" | "evening") {
        return Err(AppError::BadRequest(
            "delivery_slot must be anytime, morning, afternoon, or evening".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update your own order".to_string(),
        ));
    }
    if !matches!(status.as_str(), "pending_payment" | "paid" | "processing") {
        return Err(AppError::BadRequest(format!(
            "cannot change delivery slot once order is '{status}'"
        )));
    }

    sqlx::query("UPDATE orders SET delivery_slot = $1, updated_at = NOW() WHERE id = $2")
        .bind(&slot)
        .bind(order_id)
        .execute(pool)
        .await?;

    Ok(Json(DeliverySlotResponse {
        order_id,
        delivery_slot: slot,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateGiftMessageRequest {
    pub gift_message: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GiftMessageResponse {
    pub order_id: Uuid,
    pub gift_message: Option<String>,
}

pub async fn update_order_gift_message(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateGiftMessageRequest>,
) -> Result<Json<GiftMessageResponse>, AppError> {
    let msg = payload.gift_message.trim().to_string();
    if msg.len() > 300 {
        return Err(AppError::BadRequest(
            "gift_message must be at most 300 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update your own order".to_string(),
        ));
    }
    if !matches!(status.as_str(), "pending_payment" | "paid" | "processing") {
        return Err(AppError::BadRequest(format!(
            "cannot edit gift message once order is '{status}'"
        )));
    }

    let stored = if msg.is_empty() { None } else { Some(msg) };
    sqlx::query("UPDATE orders SET gift_message = $1, updated_at = NOW() WHERE id = $2")
        .bind(&stored)
        .bind(order_id)
        .execute(pool)
        .await?;

    Ok(Json(GiftMessageResponse {
        order_id,
        gift_message: stored,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitDeliveryFeedbackRequest {
    pub rating: i32,
    #[serde(default)]
    pub comment: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DeliveryFeedbackDto {
    pub order_id: Uuid,
    pub shop_id: Uuid,
    pub rating: i32,
    pub comment: String,
    pub created_at: DateTime<Utc>,
}

pub async fn submit_delivery_feedback(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<SubmitDeliveryFeedbackRequest>,
) -> Result<Json<DeliveryFeedbackDto>, AppError> {
    if !(1..=5).contains(&payload.rating) {
        return Err(AppError::BadRequest("rating must be 1..=5".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, shop_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, shop_id, status) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only rate delivery for your own order".to_string(),
        ));
    }
    if status != "delivered" {
        return Err(AppError::BadRequest(
            "delivery feedback is only allowed for delivered orders".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, DeliveryFeedbackDto>(
        r#"
        INSERT INTO delivery_feedback (order_id, buyer_id, shop_id, rating, comment)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (order_id)
        DO UPDATE SET rating = EXCLUDED.rating, comment = EXCLUDED.comment
        RETURNING order_id, shop_id, rating, comment, created_at
        "#,
    )
    .bind(order_id)
    .bind(auth.user_id)
    .bind(shop_id)
    .bind(payload.rating)
    .bind(payload.comment.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReorderResponse {
    pub order_id: Uuid,
    pub added_count: usize,
    pub skipped_count: usize,
}

pub async fn reorder_to_cart(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<ReorderResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let buyer_id: Option<Uuid> = sqlx::query_scalar("SELECT buyer_id FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_optional(pool)
        .await?;
    let owner = buyer_id.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only reorder your own order".to_string(),
        ));
    }

    let items: Vec<(Uuid, i32, bool, i32)> = sqlx::query_as(
        r#"
        SELECT oi.product_id, oi.quantity, p.is_active, p.stock
        FROM order_items oi
        JOIN products p ON p.id = oi.product_id
        WHERE oi.order_id = $1
        "#,
    )
    .bind(order_id)
    .fetch_all(pool)
    .await?;

    let mut added_count = 0usize;
    let mut skipped_count = 0usize;
    let mut tx = pool.begin().await?;
    for (product_id, qty, is_active, stock) in items {
        if !is_active || stock <= 0 {
            skipped_count += 1;
            continue;
        }
        let desired = qty.min(stock).max(1);
        let existing: Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, quantity FROM cart_items WHERE user_id = $1 AND product_id = $2 AND variant_id IS NULL",
        )
        .bind(auth.user_id)
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((cid, cur_qty)) = existing {
            sqlx::query("UPDATE cart_items SET quantity = $1, updated_at = NOW() WHERE id = $2")
                .bind((cur_qty + desired).min(stock))
                .bind(cid)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "INSERT INTO cart_items (id, user_id, product_id, variant_id, quantity) VALUES ($1, $2, $3, NULL, $4)",
            )
            .bind(Uuid::now_v7())
            .bind(auth.user_id)
            .bind(product_id)
            .bind(desired)
            .execute(&mut *tx)
            .await?;
        }
        added_count += 1;
    }
    tx.commit().await?;

    Ok(Json(ReorderResponse {
        order_id,
        added_count,
        skipped_count,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdatePoNumberRequest {
    pub po_number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PoNumberResponse {
    pub order_id: Uuid,
    pub po_number: String,
}

pub async fn update_order_po_number(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdatePoNumberRequest>,
) -> Result<Json<PoNumberResponse>, AppError> {
    let po = payload
        .po_number
        .trim()
        .chars()
        .take(64)
        .collect::<String>();
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT buyer_id FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_optional(pool)
        .await?;
    let buyer_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update PO number for your own order".to_string(),
        ));
    }

    sqlx::query("UPDATE orders SET buyer_po_number = $1, updated_at = NOW() WHERE id = $2")
        .bind(&po)
        .bind(order_id)
        .execute(pool)
        .await?;

    Ok(Json(PoNumberResponse {
        order_id,
        po_number: po,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCourierPrefRequest {
    pub preferred_courier: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CourierPrefResponse {
    pub order_id: Uuid,
    pub preferred_courier: String,
}

pub async fn update_order_courier_pref(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateCourierPrefRequest>,
) -> Result<Json<CourierPrefResponse>, AppError> {
    let courier = payload.preferred_courier.trim().to_lowercase();
    if !matches!(
        courier.as_str(),
        "standard" | "kerry" | "flash" | "thaipost" | "jt"
    ) {
        return Err(AppError::BadRequest(
            "preferred_courier must be standard, kerry, flash, thaipost, or jt".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update your own order".to_string(),
        ));
    }
    if !matches!(status.as_str(), "pending_payment" | "paid" | "processing") {
        return Err(AppError::BadRequest(format!(
            "cannot change courier preference once order is '{status}'"
        )));
    }

    sqlx::query("UPDATE orders SET preferred_courier = $1, updated_at = NOW() WHERE id = $2")
        .bind(&courier)
        .bind(order_id)
        .execute(pool)
        .await?;

    Ok(Json(CourierPrefResponse {
        order_id,
        preferred_courier: courier,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateHandlingFlagsRequest {
    pub leave_at_door: bool,
    pub call_before_delivery: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HandlingFlagsResponse {
    pub order_id: Uuid,
    pub leave_at_door: bool,
    pub call_before_delivery: bool,
}

pub async fn update_order_handling_flags(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateHandlingFlagsRequest>,
) -> Result<Json<HandlingFlagsResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let info: Option<(Uuid, String)> =
        sqlx::query_as("SELECT buyer_id, status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_optional(pool)
            .await?;
    let (buyer_id, status) =
        info.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update your own order".to_string(),
        ));
    }
    if !matches!(status.as_str(), "pending_payment" | "paid" | "processing") {
        return Err(AppError::BadRequest(format!(
            "cannot update handling flags once order is '{status}'"
        )));
    }

    sqlx::query(
        "UPDATE orders SET leave_at_door = $1, call_before_delivery = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(payload.leave_at_door)
    .bind(payload.call_before_delivery)
    .bind(order_id)
    .execute(pool)
    .await?;

    Ok(Json(HandlingFlagsResponse {
        order_id,
        leave_at_door: payload.leave_at_door,
        call_before_delivery: payload.call_before_delivery,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateInvoiceRecipientRequest {
    pub invoice_recipient_name: String,
    #[serde(default)]
    pub invoice_tax_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceRecipientResponse {
    pub order_id: Uuid,
    pub invoice_recipient_name: String,
    pub invoice_tax_id: String,
}

pub async fn update_order_invoice_recipient(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<UpdateInvoiceRecipientRequest>,
) -> Result<Json<InvoiceRecipientResponse>, AppError> {
    let name = payload
        .invoice_recipient_name
        .trim()
        .chars()
        .take(120)
        .collect::<String>();
    let tax_id = payload
        .invoice_tax_id
        .trim()
        .chars()
        .take(32)
        .collect::<String>();
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT buyer_id FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_optional(pool)
        .await?;
    let buyer_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only update your own order".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE orders SET invoice_recipient_name = $1, invoice_tax_id = $2, updated_at = NOW() WHERE id = $3",
    )
    .bind(&name)
    .bind(&tax_id)
    .bind(order_id)
    .execute(pool)
    .await?;

    Ok(Json(InvoiceRecipientResponse {
        order_id,
        invoice_recipient_name: name,
        invoice_tax_id: tax_id,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvoiceCopyRequestResponse {
    pub order_id: Uuid,
    pub requested: bool,
}

pub async fn request_invoice_copy(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<InvoiceCopyRequestResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT buyer_id FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_optional(pool)
        .await?;
    let buyer_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you can only request invoice copy for your own order".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO notifications (id, user_id, title, body, kind) VALUES ($1, $2, $3, $4, 'invoice_copy')",
    )
    .bind(Uuid::now_v7())
    .bind(buyer_id)
    .bind("Official Tax Invoice Copy Requested")
    .bind(format!("Your official invoice copy for order {order_id} is being prepared."))
    .execute(&mut *tx)
    .await?;

    let ev = serde_json::json!({
        "order_id": order_id,
        "buyer_id": buyer_id,
        "event": "invoice.copy_requested"
    });
    let _ = enqueue_event(
        &mut tx,
        "order",
        order_id,
        &state.config.kafka_topic_orders,
        "InvoiceCopyRequested",
        &ev,
    )
    .await;
    tx.commit().await?;

    Ok(Json(InvoiceCopyRequestResponse {
        order_id,
        requested: true,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BuyerSummaryStatsDto {
    pub total_orders: i64,
    pub delivered_orders: i64,
    pub total_spent_cents: i64,
    pub total_reviews: i64,
    pub wishlist_count: i64,
}

pub async fn get_buyer_summary_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<BuyerSummaryStatsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_orders, delivered_orders, total_spent_cents, total_reviews, wishlist_count): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        r#"
        SELECT
            (SELECT COUNT(*)::BIGINT FROM orders WHERE buyer_id = $1),
            (SELECT COUNT(*)::BIGINT FROM orders WHERE buyer_id = $1 AND status = 'delivered'),
            (SELECT COALESCE(SUM(subtotal_cents), 0)::BIGINT FROM orders WHERE buyer_id = $1 AND status IN ('paid', 'processing', 'shipped', 'delivered')),
            (SELECT COUNT(*)::BIGINT FROM reviews WHERE buyer_id = $1),
            (SELECT COUNT(*)::BIGINT FROM wishlists WHERE user_id = $1)
        "#,
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(BuyerSummaryStatsDto {
        total_orders,
        delivered_orders,
        total_spent_cents,
        total_reviews,
        wishlist_count,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordDeliveryProofRequest {
    pub photo_url: String,
    #[serde(default)]
    pub recipient_name: String,
    #[serde(default)]
    pub delivered_note: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DeliveryProofDto {
    pub order_id: Uuid,
    pub photo_url: String,
    pub recipient_name: String,
    pub delivered_note: String,
    pub recorded_at: DateTime<Utc>,
}

pub async fn record_delivery_proof(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<RecordDeliveryProofRequest>,
) -> Result<(StatusCode, Json<DeliveryProofDto>), AppError> {
    auth.require_seller_or_admin()?;
    let url = payload.photo_url.trim().to_string();
    if url.is_empty()
        || (!url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/'))
    {
        return Err(AppError::BadRequest(
            "photo_url must be a valid http(s) or relative URL".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, DeliveryProofDto>(
        r#"
        INSERT INTO order_delivery_proofs (order_id, photo_url, recipient_name, delivered_note, recorded_by, recorded_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (order_id)
        DO UPDATE SET photo_url = EXCLUDED.photo_url,
                      recipient_name = EXCLUDED.recipient_name,
                      delivered_note = EXCLUDED.delivered_note,
                      recorded_by = EXCLUDED.recorded_by,
                      recorded_at = NOW()
        RETURNING order_id, photo_url, recipient_name, delivered_note, recorded_at
        "#,
    )
    .bind(order_id)
    .bind(&url)
    .bind(payload.recipient_name.trim().chars().take(120).collect::<String>())
    .bind(payload.delivered_note.trim().chars().take(240).collect::<String>())
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn get_order_delivery_proof(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<Option<DeliveryProofDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let access: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT o.buyer_id, s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;
    let (buyer_id, shop_owner_id) =
        access.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && shop_owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "not authorized to view delivery proof for this order".to_string(),
        ));
    }

    let proof = sqlx::query_as::<_, DeliveryProofDto>(
        "SELECT order_id, photo_url, recipient_name, delivered_note, recorded_at FROM order_delivery_proofs WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(proof))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordOrderQcMediaRequest {
    pub media_url: String,
    #[serde(default = "default_qc_kind")]
    pub media_kind: String,
    #[serde(default)]
    pub inspector_note: String,
}

fn default_qc_kind() -> String {
    "photo".to_string()
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct OrderQcMediaDto {
    pub order_id: Uuid,
    pub media_url: String,
    pub media_kind: String,
    pub inspector_note: String,
    pub recorded_at: DateTime<Utc>,
}

pub async fn record_order_qc_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
    Json(payload): Json<RecordOrderQcMediaRequest>,
) -> Result<(StatusCode, Json<OrderQcMediaDto>), AppError> {
    auth.require_seller_or_admin()?;
    let url = payload.media_url.trim().to_string();
    let kind = payload.media_kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "photo" | "video_link") {
        return Err(AppError::BadRequest(
            "media_kind must be photo or video_link".to_string(),
        ));
    }
    if url.is_empty()
        || (!url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/'))
    {
        return Err(AppError::BadRequest(
            "media_url must be a valid http(s) or relative URL".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own the shop for this order".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, OrderQcMediaDto>(
        r#"
        INSERT INTO order_qc_media (order_id, media_url, media_kind, inspector_note, recorded_by, recorded_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (order_id)
        DO UPDATE SET media_url = EXCLUDED.media_url,
                      media_kind = EXCLUDED.media_kind,
                      inspector_note = EXCLUDED.inspector_note,
                      recorded_by = EXCLUDED.recorded_by,
                      recorded_at = NOW()
        RETURNING order_id, media_url, media_kind, inspector_note, recorded_at
        "#,
    )
    .bind(order_id)
    .bind(&url)
    .bind(&kind)
    .bind(payload.inspector_note.trim().chars().take(240).collect::<String>())
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn get_order_qc_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(order_id): Path<Uuid>,
) -> Result<Json<Option<OrderQcMediaDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let access: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT o.buyer_id, s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;
    let (buyer_id, shop_owner_id) =
        access.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && shop_owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "not authorized to view QC media for this order".to_string(),
        ));
    }

    let media = sqlx::query_as::<_, OrderQcMediaDto>(
        "SELECT order_id, media_url, media_kind, inspector_note, recorded_at FROM order_qc_media WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(media))
}
