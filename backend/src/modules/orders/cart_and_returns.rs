//! `orders::cart_and_returns` — modular handlers and DTOs.

use super::*;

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

