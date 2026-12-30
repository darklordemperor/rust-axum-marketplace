//! `orders::post_purchase` — modular handlers and DTOs.

use super::*;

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
    let pool = state.require_db()?;
    crate::modules::guards::assert_order_shop_owner(pool, order_id, &auth).await?;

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
    let pool = state.require_db()?;
    crate::modules::guards::assert_order_shop_owner(pool, order_id, &auth).await?;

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

pub(super) fn default_qc_kind() -> String {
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
    let pool = state.require_db()?;
    crate::modules::guards::assert_order_shop_owner(pool, order_id, &auth).await?;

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
    let pool = state.require_read_db()?;
    crate::modules::guards::assert_order_participant(&pool, order_id, &auth).await?;

    let media = sqlx::query_as::<_, OrderQcMediaDto>(
        "SELECT order_id, media_url, media_kind, inspector_note, recorded_at FROM order_qc_media WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(media))
}
