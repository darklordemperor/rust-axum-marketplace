//! `shops::operations` — modular handlers and DTOs.

use super::*;

pub async fn list_shop_hours(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<ShopOperatingHourDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopOperatingHourDto>(
        "SELECT day_of_week, open_time, close_time, is_closed FROM shop_operating_hours WHERE shop_id = $1 ORDER BY day_of_week ASC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_shop_hours(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<UpsertShopHoursRequest>,
) -> Result<Json<Vec<ShopOperatingHourDto>>, AppError> {
    auth.require_seller_or_admin()?;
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

    let mut tx = pool.begin().await?;
    for h in &payload.hours {
        if !(0..=6).contains(&h.day_of_week) {
            return Err(AppError::BadRequest("day_of_week must be 0..=6".to_string()));
        }
        sqlx::query(
            r#"
            INSERT INTO shop_operating_hours (shop_id, day_of_week, open_time, close_time, is_closed)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (shop_id, day_of_week)
            DO UPDATE SET open_time = EXCLUDED.open_time, close_time = EXCLUDED.close_time, is_closed = EXCLUDED.is_closed
            "#,
        )
        .bind(shop_id)
        .bind(h.day_of_week)
        .bind(h.open_time.trim())
        .bind(h.close_time.trim())
        .bind(h.is_closed)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_shop_hours(State(state), Path(shop_id)).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopStaffDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub staff_role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddShopStaffRequest {
    pub shop_id: Uuid,
    pub email: String,
    #[serde(default = "default_staff_role")]
    pub staff_role: String,
}

pub(super) fn default_staff_role() -> String {
    "support".to_string()
}

pub async fn list_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopStaffDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopStaffDto>(
        r#"
        SELECT sm.id, sm.shop_id, sm.user_id, u.email, u.display_name, sm.staff_role, sm.created_at
        FROM shop_staff_members sm
        JOIN shops s ON s.id = sm.shop_id
        JOIN users u ON u.id = sm.user_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY sm.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<AddShopStaffRequest>,
) -> Result<(StatusCode, Json<ShopStaffDto>), AppError> {
    auth.require_seller_or_admin()?;
    let role = payload.staff_role.trim().to_lowercase();
    if !matches!(role.as_str(), "manager" | "fulfillment" | "support") {
        return Err(AppError::BadRequest(
            "staff_role must be manager, fulfillment, or support".to_string(),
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

    let target: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, email, display_name FROM users WHERE LOWER(email) = LOWER($1)",
    )
    .bind(payload.email.trim())
    .fetch_optional(pool)
    .await?;
    let (target_uid, email, display_name) =
        target.ok_or_else(|| AppError::NotFound("staff user email not found".to_string()))?;

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        r#"
        INSERT INTO shop_staff_members (id, shop_id, user_id, staff_role)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (shop_id, user_id)
        DO UPDATE SET staff_role = EXCLUDED.staff_role
        RETURNING created_at
        "#,
    )
    .bind(id)
    .bind(payload.shop_id)
    .bind(target_uid)
    .bind(&role)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ShopStaffDto {
            id,
            shop_id: payload.shop_id,
            user_id: target_uid,
            email,
            display_name,
            staff_role: role,
            created_at,
        }),
    ))
}

pub async fn remove_shop_staff(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(staff_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        r#"
        DELETE FROM shop_staff_members sm
        USING shops s
        WHERE sm.shop_id = s.id AND sm.id = $1 AND (s.owner_id = $2 OR $3 = 'admin')
        "#,
    )
    .bind(staff_id)
    .bind(auth.user_id)
    .bind(&auth.role)
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PickupPointDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub branch_name: String,
    pub address: String,
    pub opening_hours: String,
    pub contact_phone: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreatePickupPointRequest {
    pub branch_name: String,
    pub address: String,
    #[serde(default = "default_pickup_hours")]
    pub opening_hours: String,
    #[serde(default)]
    pub contact_phone: String,
}

pub(super) fn default_pickup_hours() -> String {
    "10:00 - 20:00".to_string()
}

pub async fn list_pickup_points(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<Vec<PickupPointDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, PickupPointDto>(
        "SELECT id, shop_id, branch_name, address, opening_hours, contact_phone FROM shop_pickup_points WHERE shop_id = $1 ORDER BY created_at DESC",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_pickup_point(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
    Json(payload): Json<CreatePickupPointRequest>,
) -> Result<(StatusCode, Json<PickupPointDto>), AppError> {
    auth.require_seller_or_admin()?;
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

    let dto = sqlx::query_as::<_, PickupPointDto>(
        "INSERT INTO shop_pickup_points (id, shop_id, branch_name, address, opening_hours, contact_phone) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, shop_id, branch_name, address, opening_hours, contact_phone",
    )
    .bind(Uuid::now_v7())
    .bind(shop_id)
    .bind(payload.branch_name.trim())
    .bind(payload.address.trim())
    .bind(payload.opening_hours.trim())
    .bind(payload.contact_phone.trim().chars().take(40).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_pickup_point(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((shop_id, point_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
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

    sqlx::query("DELETE FROM shop_pickup_points WHERE id = $1 AND shop_id = $2")
        .bind(point_id)
        .bind(shop_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CancellationReasonStatDto {
    pub reason_code: String,
    pub order_count: i64,
    pub cancelled_gmv_cents: i64,
}

pub async fn get_seller_cancellation_reasons(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CancellationReasonStatDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CancellationReasonStatDto>(
        r#"
        SELECT
            CASE WHEN COALESCE(TRIM(o.cancel_reason_code), '') = '' THEN 'unspecified' ELSE o.cancel_reason_code END AS reason_code,
            COUNT(*)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS cancelled_gmv_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status = 'cancelled'
          AND o.created_at >= NOW() - INTERVAL '30 days'
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY 1
        ORDER BY order_count DESC, cancelled_gmv_cents DESC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShopOpenStatusDto {
    pub shop_id: Uuid,
    pub is_open_now: bool,
    pub status_reason: String,
    pub today_holiday_label: Option<String>,
    pub is_vacation_mode: bool,
}

pub async fn get_shop_open_status(
    State(state): State<AppState>,
    Path(shop_id): Path<Uuid>,
) -> Result<Json<ShopOpenStatusDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop_row: Option<(bool, String)> =
        sqlx::query_as("SELECT is_vacation_mode, status FROM shops WHERE id = $1")
            .bind(shop_id)
            .fetch_optional(&pool)
            .await?;
    let (is_vacation_mode, shop_status) =
        shop_row.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    let holiday: Option<String> = sqlx::query_scalar(
        "SELECT label FROM shop_holidays WHERE shop_id = $1 AND holiday_date = CURRENT_DATE LIMIT 1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?;

    let today_closed: Option<bool> = sqlx::query_scalar(
        "SELECT is_closed FROM shop_operating_hours WHERE shop_id = $1 AND day_of_week = EXTRACT(DOW FROM NOW())::INT LIMIT 1",
    )
    .bind(shop_id)
    .fetch_optional(&pool)
    .await?;

    let (is_open_now, status_reason) = if shop_status != "active" {
        (false, format!("shop_status_{shop_status}"))
    } else if is_vacation_mode {
        (false, "vacation_mode".to_string())
    } else if holiday.is_some() {
        (false, "shop_holiday".to_string())
    } else if today_closed == Some(true) {
        (false, "closed_today".to_string())
    } else {
        (true, "open".to_string())
    };

    Ok(Json(ShopOpenStatusDto {
        shop_id,
        is_open_now,
        status_reason,
        today_holiday_label: holiday,
        is_vacation_mode,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ReorderPlanItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub current_stock: i32,
    pub low_stock_threshold: i32,
    pub units_sold_30d: i64,
    pub daily_velocity: f64,
    pub suggested_reorder_qty: i64,
    pub urgency: String,
}

pub async fn get_seller_reorder_plan(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ReorderPlanItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ReorderPlanItemDto>(
        r#"
        WITH sales AS (
            SELECT oi.product_id, COALESCE(SUM(oi.quantity), 0)::BIGINT AS units_30d
            FROM order_items oi
            JOIN orders o ON o.id = oi.order_id
            WHERE o.status IN ('paid', 'processing', 'shipped', 'delivered')
              AND o.created_at >= NOW() - INTERVAL '30 days'
            GROUP BY oi.product_id
        )
        SELECT
            p.id AS product_id,
            p.title,
            p.stock AS current_stock,
            p.low_stock_threshold,
            COALESCE(sa.units_30d, 0)::BIGINT AS units_sold_30d,
            ROUND((COALESCE(sa.units_30d, 0)::NUMERIC / 30.0), 2)::FLOAT8 AS daily_velocity,
            GREATEST(0, GREATEST(COALESCE(sa.units_30d, 0), p.low_stock_threshold * 2) - p.stock)::BIGINT AS suggested_reorder_qty,
            CASE
                WHEN p.stock <= 0 THEN 'critical'
                WHEN p.stock <= p.low_stock_threshold THEN 'soon'
                ELSE 'healthy'
            END AS urgency
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        LEFT JOIN sales sa ON sa.product_id = p.id
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY
            CASE WHEN p.stock <= 0 THEN 0 WHEN p.stock <= p.low_stock_threshold THEN 1 ELSE 2 END ASC,
            suggested_reorder_qty DESC
        LIMIT 30
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct HourlyHeatmapPointDto {
    pub hour_of_day: i32,
    pub order_count: i64,
    pub gmv_cents: i64,
}

pub async fn get_seller_hourly_heatmap(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<HourlyHeatmapPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, HourlyHeatmapPointDto>(
        r#"
        SELECT
            EXTRACT(HOUR FROM o.created_at)::INT AS hour_of_day,
            COUNT(o.id)::BIGINT AS order_count,
            COALESCE(SUM(o.subtotal_cents), 0)::BIGINT AS gmv_cents
        FROM orders o
        JOIN shops s ON s.id = o.shop_id
        WHERE o.status NOT IN ('cancelled', 'refunded')
          AND (s.owner_id = $1 OR $2 = 'admin')
        GROUP BY EXTRACT(HOUR FROM o.created_at)::INT
        ORDER BY hour_of_day ASC
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAutoReplyRequest {
    pub shop_id: Uuid,
    pub auto_reply_message: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AutoReplyResponse {
    pub shop_id: Uuid,
    pub auto_reply_message: Option<String>,
}

