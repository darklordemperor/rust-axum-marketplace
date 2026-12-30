//! `orders::checkout` — modular handlers and DTOs.

use super::*;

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
pub(super) struct LockedProductRow {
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
pub(super) struct OrderRow {
    pub(super) id: Uuid,
    pub(super) checkout_id: Uuid,
    pub(super) buyer_id: Uuid,
    pub(super) shop_id: Uuid,
    pub(super) shop_name: String,
    pub(super) subtotal_cents: i64,
    pub(super) currency: String,
    pub(super) status: String,
    pub(super) created_at: DateTime<Utc>,
}

#[derive(FromRow)]
pub(super) struct ExistingCheckoutRow {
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
pub(super) struct LockedCouponRow {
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

pub(super) async fn hydrate_orders(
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

