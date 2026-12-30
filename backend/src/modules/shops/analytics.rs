//! `shops::analytics` — modular handlers and DTOs.

use super::*;

/// Seller Product Velocity & Days-Until-Stockout forecast (30-day rolling window).
pub async fn list_seller_product_velocity(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductVelocityStat>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    #[derive(FromRow)]
    struct RawVel {
        product_id: Uuid,
        title: String,
        stock: i32,
        units_sold_30d: i64,
        revenue_30d_cents: i64,
    }

    let raw_rows = sqlx::query_as::<_, RawVel>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            p.stock,
            COALESCE(SUM(CASE WHEN o.id IS NOT NULL THEN oi.quantity ELSE 0 END), 0)::BIGINT AS units_sold_30d,
            COALESCE(SUM(CASE WHEN o.id IS NOT NULL THEN oi.unit_price_cents * oi.quantity ELSE 0 END), 0)::BIGINT AS revenue_30d_cents
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN order_items oi ON oi.product_id = p.id
        LEFT JOIN orders o ON o.id = oi.order_id
            AND o.status NOT IN ('cancelled', 'refunded')
            AND o.created_at >= NOW() - INTERVAL '30 days'
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title, p.stock
        ORDER BY units_sold_30d DESC, p.stock ASC
        LIMIT 25
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    let stats = raw_rows
        .into_iter()
        .map(|r| {
            let burn = (r.units_sold_30d as f64) / 30.0;
            let daily_burn_rate = (burn * 100.0).round() / 100.0;
            let days_until_stockout = if burn > 0.0 {
                Some(((r.stock as f64 / burn) * 10.0).round() / 10.0)
            } else {
                None
            };
            ProductVelocityStat {
                product_id: r.product_id,
                title: r.title,
                stock: r.stock,
                units_sold_30d: r.units_sold_30d,
                revenue_30d_cents: r.revenue_30d_cents,
                daily_burn_rate,
                days_until_stockout,
            }
        })
        .collect();

    Ok(Json(stats))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShippingZoneDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub zone_name: String,
    pub postal_prefix: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShippingZoneRequest {
    pub zone_name: String,
    pub postal_prefix: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

pub async fn list_shipping_zones(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShippingZoneDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShippingZoneDto>(
        "SELECT id, shop_id, zone_name, postal_prefix, fee_cents, eta_days FROM shipping_zones WHERE shop_id = $1 ORDER BY LENGTH(postal_prefix) DESC, postal_prefix ASC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shipping_zone(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpsertShippingZoneRequest>,
) -> Result<(StatusCode, Json<ShippingZoneDto>), AppError> {
    auth.require_seller_or_admin()?;
    let prefix = payload.postal_prefix.trim().to_string();
    if prefix.is_empty() || prefix.len() > 10 || payload.fee_cents < 0 || !(1..=30).contains(&payload.eta_days) {
        return Err(AppError::BadRequest(
            "invalid shipping zone parameters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }

    let dto = sqlx::query_as::<_, ShippingZoneDto>(
        r#"
        INSERT INTO shipping_zones (id, shop_id, zone_name, postal_prefix, fee_cents, eta_days)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (shop_id, postal_prefix)
        DO UPDATE SET zone_name = EXCLUDED.zone_name, fee_cents = EXCLUDED.fee_cents, eta_days = EXCLUDED.eta_days
        RETURNING id, shop_id, zone_name, postal_prefix, fee_cents, eta_days
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(payload.zone_name.trim())
    .bind(&prefix)
    .bind(payload.fee_cents)
    .bind(payload.eta_days)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Deserialize)]
pub struct ShippingQuoteQuery {
    pub shop_id: Uuid,
    pub postal_code: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShippingQuoteDto {
    pub shop_id: Uuid,
    pub postal_code: String,
    pub matched_zone: String,
    pub fee_cents: i64,
    pub eta_days: i32,
}

pub async fn quote_shipping_by_postal(
    State(state): State<AppState>,
    Query(query): Query<ShippingQuoteQuery>,
) -> Result<Json<ShippingQuoteDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;
    let postal = query.postal_code.trim().to_string();

    let matched = sqlx::query_as::<_, ShippingZoneDto>(
        r#"
        SELECT id, shop_id, zone_name, postal_prefix, fee_cents, eta_days
        FROM shipping_zones
        WHERE shop_id = $1 AND $2 LIKE (postal_prefix || '%')
        ORDER BY LENGTH(postal_prefix) DESC
        LIMIT 1
        "#,
    )
    .bind(query.shop_id)
    .bind(&postal)
    .fetch_optional(&pool)
    .await?;

    if let Some(z) = matched {
        return Ok(Json(ShippingQuoteDto {
            shop_id: query.shop_id,
            postal_code: postal,
            matched_zone: z.zone_name,
            fee_cents: z.fee_cents,
            eta_days: z.eta_days,
        }));
    }

    Ok(Json(ShippingQuoteDto {
        shop_id: query.shop_id,
        postal_code: postal,
        matched_zone: "Standard National".to_string(),
        fee_cents: 5000,
        eta_days: 3,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FulfillmentSlaDto {
    pub shipped_orders: i64,
    pub pending_shipment_orders: i64,
    pub avg_hours_to_ship: f64,
    pub on_time_24h_pct: f64,
}

pub async fn get_seller_fulfillment_sla(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<FulfillmentSlaDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (shipped_orders, on_time_orders, avg_hours): (i64, i64, f64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COUNT(*) FILTER (WHERE EXTRACT(EPOCH FROM (o.updated_at - o.created_at)) <= 86400)::BIGINT,
            COALESCE(AVG(EXTRACT(EPOCH FROM (o.updated_at - o.created_at)) / 3600.0)::FLOAT8, 0.0)
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('shipped', 'delivered')
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let pending_shipment_orders: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)::BIGINT
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing')
          AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let on_time_24h_pct = if shipped_orders > 0 {
        ((on_time_orders as f64 / shipped_orders as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(FulfillmentSlaDto {
        shipped_orders,
        pending_shipment_orders,
        avg_hours_to_ship: (avg_hours * 100.0).round() / 100.0,
        on_time_24h_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WarehouseDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub name: String,
    pub region: String,
    pub total_units: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWarehouseRequest {
    pub shop_id: Uuid,
    pub name: String,
    #[serde(default = "default_wh_region")]
    pub region: String,
}

pub(super) fn default_wh_region() -> String {
    "Bangkok".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertWarehouseStockRequest {
    pub product_id: Uuid,
    pub quantity: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WarehouseStockDto {
    pub warehouse_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i32,
}

pub async fn list_seller_warehouses(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WarehouseDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, WarehouseDto>(
        r#"
        SELECT
            w.id,
            w.shop_id,
            w.name,
            w.region,
            COALESCE(SUM(ws.quantity), 0)::BIGINT AS total_units
        FROM shop_warehouses w
        JOIN shops s ON s.id = w.shop_id
        LEFT JOIN warehouse_stock ws ON ws.warehouse_id = w.id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        GROUP BY w.id, w.shop_id, w.name, w.region
        ORDER BY w.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_seller_warehouse(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateWarehouseRequest>,
) -> Result<(StatusCode, Json<WarehouseDto>), AppError> {
    auth.require_seller_or_admin()?;
    let name = payload.name.trim().to_string();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "warehouse name must be at least 2 characters".to_string(),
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

    let id = Uuid::now_v7();
    let region = payload.region.trim().to_string();
    sqlx::query("INSERT INTO shop_warehouses (id, shop_id, name, region) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(payload.shop_id)
        .bind(&name)
        .bind(&region)
        .execute(pool)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(WarehouseDto {
            id,
            shop_id: payload.shop_id,
            name,
            region,
            total_units: 0,
        }),
    ))
}

pub async fn upsert_warehouse_stock(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(warehouse_id): Path<Uuid>,
    Json(payload): Json<UpsertWarehouseStockRequest>,
) -> Result<Json<WarehouseStockDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.quantity < 0 {
        return Err(AppError::BadRequest("quantity cannot be negative".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM shop_warehouses w JOIN shops s ON s.id = w.shop_id WHERE w.id = $1",
    )
    .bind(warehouse_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("warehouse not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this warehouse".to_string(),
        ));
    }

    sqlx::query(
        r#"
        INSERT INTO warehouse_stock (warehouse_id, product_id, quantity, updated_at)
        VALUES ($1, $2, $3, NOW())
        ON CONFLICT (warehouse_id, product_id)
        DO UPDATE SET quantity = EXCLUDED.quantity, updated_at = NOW()
        "#,
    )
    .bind(warehouse_id)
    .bind(payload.product_id)
    .bind(payload.quantity)
    .execute(pool)
    .await?;

    Ok(Json(WarehouseStockDto {
        warehouse_id,
        product_id: payload.product_id,
        quantity: payload.quantity,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AbandonedProductStat {
    pub product_id: Uuid,
    pub title: String,
    pub carts_count: i64,
    pub potential_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AbandonedCartAnalyticsDto {
    pub abandoned_carts_count: i64,
    pub potential_revenue_cents: i64,
    pub top_abandoned_products: Vec<AbandonedProductStat>,
}

pub async fn get_abandoned_cart_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AbandonedCartAnalyticsDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (abandoned_carts_count, potential_revenue_cents): (i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(DISTINCT c.user_id)::BIGINT,
            COALESCE(SUM(p.price_cents * c.quantity), 0)::BIGINT
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    let top_abandoned_products = sqlx::query_as::<_, AbandonedProductStat>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            COUNT(DISTINCT c.user_id)::BIGINT AS carts_count,
            COALESCE(SUM(p.price_cents * c.quantity), 0)::BIGINT AS potential_cents
        FROM cart_items c
        JOIN products p ON p.id = c.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY p.id, p.title
        ORDER BY potential_cents DESC
        LIMIT 8
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(AbandonedCartAnalyticsDto {
        abandoned_carts_count,
        potential_revenue_cents,
        top_abandoned_products,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MonthlyTaxSummaryDto {
    pub month: String,
    pub order_count: i64,
    pub gross_cents: i64,
    pub vat_7pct_cents: i64,
    pub platform_fee_5pct_cents: i64,
    pub net_payout_cents: i64,
}

/// Monthly Gross Sales, 7% VAT, 5% Platform Fee, and Net Payout summary (last 6 months).
pub async fn get_seller_tax_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MonthlyTaxSummaryDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MonthlyTaxSummaryDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', o.created_at), 'YYYY-MM') AS month,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gross_cents,
            COALESCE(SUM(o.subtotal_cents * 7 / 107), 0)::BIGINT AS vat_7pct_cents,
            COALESCE(SUM(o.subtotal_cents * 5 / 100), 0)::BIGINT AS platform_fee_5pct_cents,
            COALESCE(SUM(o.subtotal_cents - (o.subtotal_cents * 5 / 100)), 0)::BIGINT AS net_payout_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
          AND o.created_at >= NOW() - INTERVAL '6 months'
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY DATE_TRUNC('month', o.created_at)
        ORDER BY DATE_TRUNC('month', o.created_at) DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ShopOperatingHourDto {
    pub day_of_week: i16,
    pub open_time: String,
    pub close_time: String,
    pub is_closed: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertShopHoursRequest {
    pub hours: Vec<ShopOperatingHourDto>,
}

