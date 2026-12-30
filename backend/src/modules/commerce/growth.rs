//! `commerce::growth` — modular handlers and DTOs.

use super::*;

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

pub(super) fn default_poll_hours() -> i64 {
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

