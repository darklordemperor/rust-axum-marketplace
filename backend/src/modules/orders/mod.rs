use std::collections::BTreeMap;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, patch, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    error::AppError,
    infra::outbox::enqueue_event,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/checkouts", post(create_checkout))
        .route("/api/v1/orders", get(list_my_orders))
        .route("/api/v1/orders/{id}/return", post(request_return))
        .route("/api/v1/returns", get(list_returns))
        .route("/api/v1/seller/orders", get(list_seller_orders))
        .route(
            "/api/v1/seller/orders/{id}/status",
            patch(update_seller_order_status),
        )
        .route(
            "/api/v1/seller/returns/{id}",
            patch(resolve_return_request),
        )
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
    pub orders: Vec<OrderDto>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateOrderStatusRequest {
    pub status: String,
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
    is_active: bool,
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
    discount_percent: i16,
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

    Ok(rows
        .into_iter()
        .map(|r| OrderDto {
            items: by_order.remove(&r.id).unwrap_or_default(),
            id: r.id,
            checkout_id: r.checkout_id,
            buyer_id: r.buyer_id,
            shop_id: r.shop_id,
            shop_name: r.shop_name,
            subtotal_cents: r.subtotal_cents,
            currency: r.currency,
            status: r.status,
            created_at: r.created_at,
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
        .or_else(|| payload.idempotency_key.clone().map(|s| s.trim().to_string()))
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
        SELECT id, shop_id, title, price_cents, TRIM(currency) AS currency, stock, is_active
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

    // Optional flash-sale price overrides & variant stock checks
    let mut unit_price_override: BTreeMap<Uuid, i64> = BTreeMap::new();
    let mut variant_labels: BTreeMap<Uuid, String> = BTreeMap::new();

    for prod in &locked_products {
        let qty = qty_by_product[&prod.id];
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
        } else if let Some((fs_id, fs_price, fs_max, fs_sold)) = sqlx::query_as::<_, (Uuid, i64, i32, i32)>(
            "SELECT id, sale_price_cents, max_qty, sold_qty FROM flash_sales WHERE product_id = $1 AND is_active = TRUE AND starts_at <= NOW() AND ends_at > NOW() AND sold_qty < max_qty FOR UPDATE LIMIT 1",
        )
        .bind(prod.id)
        .fetch_optional(&mut *tx)
        .await?
            && fs_sold + qty <= fs_max
        {
            sqlx::query("UPDATE flash_sales SET sold_qty = sold_qty + $1 WHERE id = $2")
                .bind(qty)
                .bind(fs_id)
                .execute(&mut *tx)
                .await?;
            unit_price_override.insert(prod.id, fs_price);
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
        let eff_price = unit_price_override.get(&prod.id).copied().unwrap_or(prod.price_cents);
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
            SELECT id, shop_id, code, discount_percent, min_subtotal_cents, max_uses, used_count, is_active, expires_at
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

        discount_cents = (eligible_subtotal * i64::from(coupon.discount_percent)) / 100;
        applied_coupon = Some(coupon.code.clone());

        sqlx::query("UPDATE coupons SET used_count = used_count + 1 WHERE id = $1")
            .bind(coupon.id)
            .execute(&mut *tx)
            .await?;
    }

    if payload.simulate_payment_failure {
        tx.rollback().await?;
        return Err(AppError::Conflict(
            "simulated payment failed; cart stock was not deducted".to_string(),
        ));
    }

    let mut final_total = (grand_subtotal - discount_cents).max(0);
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

    sqlx::query(
        r#"
        INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, discount_cents, wallet_used_cents, currency, coupon_code, payment_status)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'paid')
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
    .execute(&mut *tx)
    .await?;

    let mut created_order_ids = Vec::new();
    for (shop_id, shop_items) in &items_by_shop {
        let shop_subtotal: i64 = shop_items
            .iter()
            .map(|(_, q, ep)| ep * i64::from(*q))
            .sum();
        let order_id = Uuid::now_v7();
        created_order_ids.push(order_id);

        sqlx::query(
            r#"
            INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status)
            VALUES ($1, $2, $3, $4, $5, $6, 'paid')
            "#,
        )
        .bind(order_id)
        .bind(checkout_id)
        .bind(auth.user_id)
        .bind(shop_id)
        .bind(shop_subtotal)
        .bind(&currency)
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
            payment_status: "paid".to_string(),
            orders,
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/orders",
    tag = "Orders",
    responses((status = 200, description = "Buyer's split per-shop orders", body = [OrderDto]))
)]
pub async fn list_my_orders(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderDto>>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.buyer_id = $1
        ORDER BY o.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(pool)
    .await?;

    Ok(Json(hydrate_orders(pool, rows).await?))
}

#[utoipa::path(
    get,
    path = "/api/v1/seller/orders",
    tag = "Orders",
    responses((status = 200, description = "Incoming orders for seller's shops", body = [OrderDto]))
)]
pub async fn list_seller_orders(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<OrderDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, OrderRow>(
        r#"
        SELECT o.id, o.checkout_id, o.buyer_id, o.shop_id, s.name AS shop_name,
               o.subtotal_cents, TRIM(o.currency) AS currency, o.status, o.created_at
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY o.created_at DESC
        LIMIT 100
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(pool)
    .await?;

    Ok(Json(hydrate_orders(pool, rows).await?))
}

pub fn is_valid_transition(current: &str, next: &str) -> bool {
    matches!(
        (current, next),
        ("paid", "processing")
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
        sqlx::query("UPDATE orders SET status = 'refunded', updated_at = NOW() WHERE id = $1")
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
