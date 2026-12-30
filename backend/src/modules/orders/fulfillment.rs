//! `orders::fulfillment` — modular handlers and DTOs.

use super::*;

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

