//! `catalog::inventory_and_trust` — modular handlers and DTOs.

use super::*;

pub async fn get_product_availability(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductAvailabilityDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row: Option<(Uuid, bool, i32, bool, bool)> = sqlx::query_as(
        r#"
        SELECT p.shop_id, p.is_active, p.stock, COALESCE(p.is_preorder, FALSE), COALESCE(s.is_vacation_mode, FALSE)
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.id = $1
        "#,
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;
    let (shop_id, is_active, stock, is_preorder, shop_vacation_mode) =
        row.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let upcoming_holidays_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM shop_holidays WHERE shop_id = $1 AND holiday_date >= CURRENT_DATE AND holiday_date <= CURRENT_DATE + INTERVAL '14 days'",
    )
    .bind(shop_id)
    .fetch_one(&pool)
    .await?;

    let estimated_dispatch_days = if shop_vacation_mode {
        5
    } else if is_preorder {
        7
    } else if upcoming_holidays_count > 0 {
        3
    } else {
        1
    };

    Ok(Json(ProductAvailabilityDto {
        product_id,
        in_stock: is_active && stock > 0,
        stock,
        is_preorder,
        estimated_dispatch_days,
        shop_vacation_mode,
        upcoming_holidays_count,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuestionUpvoteResponse {
    pub question_id: Uuid,
    pub upvotes: i32,
}

pub async fn upvote_product_question(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, question_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<QuestionUpvoteResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM product_questions WHERE id = $1 AND product_id = $2)",
    )
    .bind(question_id)
    .bind(product_id)
    .fetch_one(&mut *tx)
    .await?;
    if !exists {
        return Err(AppError::NotFound("question not found".to_string()));
    }

    let inserted = sqlx::query(
        "INSERT INTO product_question_votes (question_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(question_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    let upvotes: i32 = if inserted.rows_affected() > 0 {
        sqlx::query_scalar(
            "UPDATE product_questions SET upvotes = upvotes + 1 WHERE id = $1 RETURNING upvotes",
        )
        .bind(question_id)
        .fetch_one(&mut *tx)
        .await?
    } else {
        sqlx::query_scalar("SELECT upvotes FROM product_questions WHERE id = $1")
            .bind(question_id)
            .fetch_one(&mut *tx)
            .await?
    };
    tx.commit().await?;

    Ok(Json(QuestionUpvoteResponse {
        question_id,
        upvotes,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductCareGuideDto {
    pub product_id: Uuid,
    pub care_instructions: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertCareGuideRequest {
    pub care_instructions: String,
}

pub async fn get_product_care_guide(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductCareGuideDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ProductCareGuideDto>(
        "SELECT id AS product_id, care_instructions FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(dto))
}

pub async fn upsert_product_care_guide(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertCareGuideRequest>,
) -> Result<Json<ProductCareGuideDto>, AppError> {
    auth.require_seller_or_admin()?;
    let care = payload
        .care_instructions
        .trim()
        .chars()
        .take(2000)
        .collect::<String>();
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductCareGuideDto>(
        "UPDATE products SET care_instructions = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, care_instructions",
    )
    .bind(&care)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BuyerProductNoteDto {
    pub product_id: Uuid,
    pub note: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertProductNoteRequest {
    pub note: String,
}

pub async fn get_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Option<BuyerProductNoteDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, BuyerProductNoteDto>(
        "SELECT product_id, note, updated_at FROM user_product_notes WHERE user_id = $1 AND product_id = $2",
    )
    .bind(auth.user_id)
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertProductNoteRequest>,
) -> Result<Json<BuyerProductNoteDto>, AppError> {
    let note = payload.note.trim().chars().take(500).collect::<String>();
    if note.is_empty() {
        return Err(AppError::BadRequest("note cannot be empty".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, BuyerProductNoteDto>(
        r#"
        INSERT INTO user_product_notes (user_id, product_id, note, updated_at)
        VALUES ($1, $2, $3, NOW())
        ON CONFLICT (user_id, product_id)
        DO UPDATE SET note = EXCLUDED.note, updated_at = NOW()
        RETURNING product_id, note, updated_at
        "#,
    )
    .bind(auth.user_id)
    .bind(product_id)
    .bind(&note)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn delete_product_note(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_product_notes WHERE user_id = $1 AND product_id = $2")
        .bind(auth.user_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RestockEtaDto {
    pub product_id: Uuid,
    pub restock_eta_date: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRestockEtaRequest {
    pub restock_eta_date: Option<String>,
}

pub async fn get_product_restock_eta(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<RestockEtaDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, RestockEtaDto>(
        "SELECT id AS product_id, TO_CHAR(restock_eta_date, 'YYYY-MM-DD') AS restock_eta_date FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(dto))
}

pub async fn upsert_product_restock_eta(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertRestockEtaRequest>,
) -> Result<Json<RestockEtaDto>, AppError> {
    auth.require_seller_or_admin()?;
    let parsed_date = match payload.restock_eta_date.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => Some(
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| AppError::BadRequest("restock_eta_date must be YYYY-MM-DD".to_string()))?,
        ),
        _ => None,
    };
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, RestockEtaDto>(
        "UPDATE products SET restock_eta_date = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, TO_CHAR(restock_eta_date, 'YYYY-MM-DD') AS restock_eta_date",
    )
    .bind(parsed_date)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BrandSummaryDto {
    pub brand_name: String,
    pub product_count: i64,
}

pub async fn list_brands(
    State(state): State<AppState>,
) -> Result<Json<Vec<BrandSummaryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BrandSummaryDto>(
        r#"
        SELECT brand_name, COUNT(*)::BIGINT AS product_count
        FROM products
        WHERE is_active = TRUE AND brand_name <> ''
        GROUP BY brand_name
        ORDER BY product_count DESC, brand_name ASC
        LIMIT 50
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductHighlightDto {
    pub id: Uuid,
    pub bullet_text: String,
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertHighlightsRequest {
    pub highlights: Vec<String>,
}

pub async fn list_product_highlights(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductHighlightDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductHighlightDto>(
        "SELECT id, bullet_text, position FROM product_highlights WHERE product_id = $1 ORDER BY position ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_highlights(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertHighlightsRequest>,
) -> Result<Json<Vec<ProductHighlightDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_highlights WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for (idx, raw) in payload.highlights.iter().take(8).enumerate() {
        let text = raw.trim().chars().take(200).collect::<String>();
        if text.len() < 2 {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_highlights (id, product_id, bullet_text, position) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(&text)
        .bind(idx as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_highlights(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductBoxItemDto {
    pub item_name: String,
    pub quantity: i32,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertBoxContentsRequest {
    pub items: Vec<ProductBoxItemDto>,
}

pub async fn list_product_box_contents(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductBoxItemDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductBoxItemDto>(
        "SELECT item_name, quantity, position FROM product_box_contents WHERE product_id = $1 ORDER BY position ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_box_contents(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertBoxContentsRequest>,
) -> Result<Json<Vec<ProductBoxItemDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_box_contents WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for (idx, it) in payload.items.iter().take(15).enumerate() {
        let name = it.item_name.trim().chars().take(120).collect::<String>();
        if name.is_empty() {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_box_contents (id, product_id, item_name, quantity, position) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(&name)
        .bind(it.quantity.max(1))
        .bind(idx as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_box_contents(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductComplianceDto {
    pub product_id: Uuid,
    pub brand_name: String,
    pub country_of_origin: String,
    pub warranty_months: i32,
    pub max_qty_per_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProductComplianceRequest {
    #[serde(default)]
    pub brand_name: String,
    #[serde(default)]
    pub country_of_origin: String,
    #[serde(default)]
    pub warranty_months: i32,
}

pub async fn get_product_compliance(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductComplianceDto>(
        "SELECT id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_compliance(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateProductComplianceRequest>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    auth.require_seller_or_admin()?;
    if !(0..=120).contains(&payload.warranty_months) {
        return Err(AppError::BadRequest(
            "warranty_months must be 0..=120".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductComplianceDto>(
        r#"
        UPDATE products
        SET brand_name = $1, country_of_origin = $2, warranty_months = $3, updated_at = NOW()
        WHERE id = $4
        RETURNING id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order
        "#,
    )
    .bind(payload.brand_name.trim().chars().take(80).collect::<String>())
    .bind(payload.country_of_origin.trim().chars().take(60).collect::<String>())
    .bind(payload.warranty_months)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateOrderLimitsRequest {
    pub max_qty_per_order: Option<i32>,
}

pub async fn update_product_order_limits(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateOrderLimitsRequest>,
) -> Result<Json<ProductComplianceDto>, AppError> {
    auth.require_seller_or_admin()?;
    if let Some(m) = payload.max_qty_per_order
        && !(1..=1000).contains(&m)
    {
        return Err(AppError::BadRequest(
            "max_qty_per_order must be 1..=1000".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductComplianceDto>(
        "UPDATE products SET max_qty_per_order = $1, updated_at = NOW() WHERE id = $2 RETURNING id AS product_id, brand_name, country_of_origin, warranty_months, max_qty_per_order",
    )
    .bind(payload.max_qty_per_order)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReportListingIssueRequest {
    pub issue_kind: String,
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductListingIssueDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_title: String,
    pub issue_kind: String,
    pub details: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

pub async fn report_product_listing_issue(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<ReportListingIssueRequest>,
) -> Result<(StatusCode, Json<ProductListingIssueDto>), AppError> {
    let kind = payload.issue_kind.trim().to_lowercase();
    if !matches!(
        kind.as_str(),
        "wrong_image" | "wrong_category" | "missing_specs" | "inaccurate_description" | "other"
    ) {
        return Err(AppError::BadRequest(
            "issue_kind must be wrong_image, wrong_category, missing_specs, inaccurate_description, or other"
                .to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let title: Option<String> = sqlx::query_scalar("SELECT title FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_optional(pool)
        .await?;
    let product_title =
        title.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let id = Uuid::now_v7();
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO product_listing_issues (id, product_id, reporter_id, issue_kind, details) VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
    )
    .bind(id)
    .bind(product_id)
    .bind(auth.user_id)
    .bind(&kind)
    .bind(payload.details.trim().chars().take(500).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProductListingIssueDto {
            id,
            product_id,
            product_title,
            issue_kind: kind,
            details: payload.details.trim().to_string(),
            status: "open".to_string(),
            created_at,
        }),
    ))
}

pub async fn list_seller_listing_issues(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductListingIssueDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductListingIssueDto>(
        r#"
        SELECT i.id, i.product_id, p.title AS product_title, i.issue_kind, i.details, i.status, i.created_at
        FROM product_listing_issues i
        JOIN products p ON p.id = i.product_id
        JOIN shops s ON s.id = p.shop_id
        WHERE s.owner_id = $1 OR $2 = 'admin'
        ORDER BY i.created_at DESC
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
pub struct ProductHealthScoreDto {
    pub product_id: Uuid,
    pub title: String,
    pub quality_score: i32,
    pub has_image: bool,
    pub has_highlights: bool,
    pub has_specs: bool,
    pub has_care_guide: bool,
    pub has_seo: bool,
}

pub async fn get_seller_product_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ProductHealthScoreDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductHealthScoreDto>(
        r#"
        SELECT
            p.id AS product_id,
            p.title,
            (
                (CASE WHEN COALESCE(p.image_url, '') <> '' THEN 20 ELSE 0 END)
                + (CASE WHEN LENGTH(COALESCE(p.description, '')) >= 20 THEN 15 ELSE 0 END)
                + (CASE WHEN p.stock > 0 THEN 15 ELSE 0 END)
                + (CASE WHEN EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id) THEN 15 ELSE 0 END)
                + (CASE WHEN EXISTS (SELECT 1 FROM product_specs sp WHERE sp.product_id = p.id) THEN 15 ELSE 0 END)
                + (CASE WHEN COALESCE(p.care_instructions, '') <> '' THEN 10 ELSE 0 END)
                + (CASE WHEN COALESCE(p.seo_title, '') <> '' THEN 10 ELSE 0 END)
            )::INT AS quality_score,
            (COALESCE(p.image_url, '') <> '') AS has_image,
            EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id) AS has_highlights,
            EXISTS (SELECT 1 FROM product_specs sp WHERE sp.product_id = p.id) AS has_specs,
            (COALESCE(p.care_instructions, '') <> '') AS has_care_guide,
            (COALESCE(p.seo_title, '') <> '') AS has_seo
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE
          AND (s.owner_id = $1 OR $2 = 'admin')
        ORDER BY quality_score ASC, p.created_at DESC
        LIMIT 20
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductAccessoryDto {
    pub accessory_product_id: Uuid,
    pub title: String,
    pub slug: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i32,
    pub note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AccessoryInput {
    pub accessory_product_id: Uuid,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertAccessoriesRequest {
    pub accessories: Vec<AccessoryInput>,
}

pub async fn list_product_accessories(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductAccessoryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductAccessoryDto>(
        r#"
        SELECT pa.accessory_product_id, p.title, p.slug, p.price_cents, TRIM(p.currency) AS currency, p.stock, pa.note
        FROM product_accessories pa
        JOIN products p ON p.id = pa.accessory_product_id
        WHERE pa.product_id = $1 AND p.is_active = TRUE
        ORDER BY pa.created_at ASC
        "#,
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_accessories(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertAccessoriesRequest>,
) -> Result<Json<Vec<ProductAccessoryDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_accessories WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for item in payload.accessories.iter().take(10) {
        if item.accessory_product_id == product_id {
            continue;
        }
        sqlx::query(
            "INSERT INTO product_accessories (product_id, accessory_product_id, note) VALUES ($1, $2, $3) ON CONFLICT (product_id, accessory_product_id) DO UPDATE SET note = EXCLUDED.note",
        )
        .bind(product_id)
        .bind(item.accessory_product_id)
        .bind(item.note.trim().chars().take(120).collect::<String>())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_accessories(State(state), Path(product_id)).await
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductDimensionsDto {
    pub product_id: Uuid,
    pub weight_grams: i32,
    pub length_cm: f64,
    pub width_cm: f64,
    pub height_cm: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDimensionsRequest {
    pub weight_grams: i32,
    pub length_cm: f64,
    pub width_cm: f64,
    pub height_cm: f64,
}

pub async fn get_product_dimensions(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductDimensionsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductDimensionsDto>(
        "SELECT id AS product_id, weight_grams, length_cm, width_cm, height_cm FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_dimensions(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateDimensionsRequest>,
) -> Result<Json<ProductDimensionsDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.weight_grams < 0 || payload.length_cm < 0.0 || payload.width_cm < 0.0 || payload.height_cm < 0.0 {
        return Err(AppError::BadRequest(
            "weight and dimensions must be non-negative".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductDimensionsDto>(
        "UPDATE products SET weight_grams = $1, length_cm = $2, width_cm = $3, height_cm = $4, updated_at = NOW() WHERE id = $5 RETURNING id AS product_id, weight_grams, length_cm, width_cm, height_cm",
    )
    .bind(payload.weight_grams)
    .bind(payload.length_cm)
    .bind(payload.width_cm)
    .bind(payload.height_cm)
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn duplicate_product_sku(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
) -> Result<(StatusCode, Json<ProductSummaryDto>), AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let new_id = Uuid::now_v7();
    let suffix = &new_id.simple().to_string()[24..];
    let mut tx = pool.begin().await?;

    let cloned = sqlx::query_as::<_, ProductSummaryDto>(
        r#"
        INSERT INTO products (
            id, shop_id, category_id, title, slug, description, image_url, price_cents, currency,
            stock, is_active, brand_name, country_of_origin, warranty_months, care_instructions,
            weight_grams, length_cm, width_cm, height_cm
        )
        SELECT
            $1, shop_id, category_id, title || ' (Copy)', slug || '-copy-' || $2, description,
            image_url, price_cents, currency, 0, TRUE, brand_name, country_of_origin,
            warranty_months, care_instructions, weight_grams, length_cm, width_cm, height_cm
        FROM products
        WHERE id = $3
        RETURNING id, shop_id, category_id, title, slug, description, image_url, price_cents,
                  TRIM(currency) AS currency, stock, is_active, created_at
        "#,
    )
    .bind(new_id)
    .bind(suffix)
    .bind(product_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO product_highlights (id, product_id, bullet_text, position) SELECT gen_random_uuid(), $1, bullet_text, position FROM product_highlights WHERE product_id = $2",
    )
    .bind(new_id)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO product_box_contents (id, product_id, item_name, quantity, position) SELECT gen_random_uuid(), $1, item_name, quantity, position FROM product_box_contents WHERE product_id = $2",
    )
    .bind(new_id)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(cloned)))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRestockItem {
    pub product_id: Uuid,
    pub add_stock: i32,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRestockRequest {
    pub items: Vec<BatchRestockItem>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchRestockResponse {
    pub updated_count: usize,
    pub total_units_added: i64,
}

pub async fn batch_restock_inventory(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<BatchRestockRequest>,
) -> Result<Json<BatchRestockResponse>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.items.is_empty() || payload.items.len() > 50 {
        return Err(AppError::BadRequest(
            "items must contain 1..=50 SKUs".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let mut updated_count = 0usize;
    let mut total_units_added = 0i64;

    for item in &payload.items {
        if item.add_stock <= 0 || item.add_stock > 100_000 {
            return Err(AppError::BadRequest(
                "add_stock must be 1..=100000".to_string(),
            ));
        }
        let info: Option<(Uuid, i32, String)> = sqlx::query_as(
            "SELECT s.owner_id, p.stock, p.title FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1 FOR UPDATE OF p",
        )
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (owner_id, prev_stock, title) =
            info.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
        if owner_id != auth.user_id && auth.role != "admin" {
            return Err(AppError::Forbidden(
                "you do not own one or more products".to_string(),
            ));
        }

        let new_stock = prev_stock + item.add_stock;
        sqlx::query("UPDATE products SET stock = $1, updated_at = NOW() WHERE id = $2")
            .bind(new_stock)
            .bind(item.product_id)
            .execute(&mut *tx)
            .await?;

        let reason = if item.reason.trim().is_empty() {
            "batch_restock"
        } else {
            item.reason.trim()
        };
        sqlx::query(
            "INSERT INTO stock_movements (id, product_id, delta, reason) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(item.product_id)
        .bind(item.add_stock)
        .bind(reason)
        .execute(&mut *tx)
        .await?;

        if prev_stock <= 0 && new_stock > 0 {
            let subs: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM stock_subscriptions WHERE product_id = $1 AND notified_at IS NULL",
            )
            .bind(item.product_id)
            .fetch_all(&mut *tx)
            .await?;
            for uid in subs {
                let ev = serde_json::json!({
                    "product_id": item.product_id,
                    "buyer_id": uid,
                    "notification_title": format!("Back in Stock: {title}"),
                    "notification_body": format!("{title} has been restocked ({new_stock} units).")
                });
                let _ = enqueue_event(
                    &mut tx,
                    "product",
                    item.product_id,
                    &state.config.kafka_topic_orders,
                    "BackInStockAlert",
                    &ev,
                )
                .await;
            }
            sqlx::query(
                "UPDATE stock_subscriptions SET notified_at = NOW() WHERE product_id = $1 AND notified_at IS NULL",
            )
            .bind(item.product_id)
            .execute(&mut *tx)
            .await?;
        }

        updated_count += 1;
        total_units_added += i64::from(item.add_stock);
    }

    tx.commit().await?;
    Ok(Json(BatchRestockResponse {
        updated_count,
        total_units_added,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CatalogCoverageDto {
    pub total_active_products: i64,
    pub brand_pct: f64,
    pub warranty_pct: f64,
    pub dimensions_pct: f64,
    pub highlights_pct: f64,
    pub accessories_pct: f64,
}

pub async fn get_seller_catalog_coverage(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CatalogCoverageDto>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total, brand_pct, warranty_pct, dimensions_pct, highlights_pct, accessories_pct): (
        i64,
        f64,
        f64,
        f64,
        f64,
        f64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*)::BIGINT,
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.brand_name <> '') / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.warranty_months > 0) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE p.weight_grams > 0) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM product_highlights h WHERE h.product_id = p.id)) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0),
            COALESCE(ROUND(100.0 * COUNT(*) FILTER (WHERE EXISTS (SELECT 1 FROM product_accessories a WHERE a.product_id = p.id)) / NULLIF(COUNT(*), 0), 2)::FLOAT8, 0.0)
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.is_active = TRUE AND (s.owner_id = $1 OR $2 = 'admin')
        "#,
    )
    .bind(auth.user_id)
    .bind(&auth.role)
    .fetch_one(&pool)
    .await?;

    Ok(Json(CatalogCoverageDto {
        total_active_products: total,
        brand_pct,
        warranty_pct,
        dimensions_pct,
        highlights_pct,
        accessories_pct,
    }))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductShippingAttributesDto {
    pub product_id: Uuid,
    pub is_fragile: bool,
    pub requires_cold_chain: bool,
    pub max_stack_units: i32,
    pub handling_notes: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateShippingAttributesRequest {
    pub is_fragile: bool,
    pub requires_cold_chain: bool,
    #[serde(default = "default_max_stack")]
    pub max_stack_units: i32,
    #[serde(default)]
    pub handling_notes: String,
}

pub(super) fn default_max_stack() -> i32 {
    10
}

pub async fn get_product_shipping_attributes(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<ProductShippingAttributesDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductShippingAttributesDto>(
        "SELECT id AS product_id, is_fragile, requires_cold_chain, max_stack_units, handling_notes FROM products WHERE id = $1",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    Ok(Json(row))
}

pub async fn update_product_shipping_attributes(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpdateShippingAttributesRequest>,
) -> Result<Json<ProductShippingAttributesDto>, AppError> {
    auth.require_seller_or_admin()?;
    if payload.max_stack_units < 1 || payload.max_stack_units > 500 {
        return Err(AppError::BadRequest(
            "max_stack_units must be between 1 and 500".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductShippingAttributesDto>(
        r#"
        UPDATE products
        SET is_fragile = $1,
            requires_cold_chain = $2,
            max_stack_units = $3,
            handling_notes = $4,
            updated_at = NOW()
        WHERE id = $5
        RETURNING id AS product_id, is_fragile, requires_cold_chain, max_stack_units, handling_notes
        "#,
    )
    .bind(payload.is_fragile)
    .bind(payload.requires_cold_chain)
    .bind(payload.max_stack_units)
    .bind(payload.handling_notes.trim().chars().take(240).collect::<String>())
    .bind(product_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductSafetyNoticeDto {
    pub product_id: Uuid,
    pub severity: String,
    pub headline: String,
    pub details: String,
    pub is_active: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSafetyNoticeRequest {
    pub severity: String,
    pub headline: String,
    #[serde(default)]
    pub details: String,
    #[serde(default = "default_active_true")]
    pub is_active: bool,
}

pub(super) fn default_active_true() -> bool {
    true
}

pub async fn get_product_safety_notice(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Option<ProductSafetyNoticeDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, ProductSafetyNoticeDto>(
        "SELECT product_id, severity, headline, details, is_active, updated_at FROM product_safety_notices WHERE product_id = $1 AND is_active = TRUE",
    )
    .bind(product_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_product_safety_notice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertSafetyNoticeRequest>,
) -> Result<Json<ProductSafetyNoticeDto>, AppError> {
    auth.require_seller_or_admin()?;
    let sev = payload.severity.trim().to_lowercase();
    if !matches!(sev.as_str(), "info" | "warning" | "recall") {
        return Err(AppError::BadRequest(
            "severity must be info, warning, or recall".to_string(),
        ));
    }
    let headline = payload.headline.trim();
    if headline.len() < 4 {
        return Err(AppError::BadRequest(
            "headline must be at least 4 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductSafetyNoticeDto>(
        r#"
        INSERT INTO product_safety_notices (product_id, severity, headline, details, is_active, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (product_id)
        DO UPDATE SET severity = EXCLUDED.severity,
                      headline = EXCLUDED.headline,
                      details = EXCLUDED.details,
                      is_active = EXCLUDED.is_active,
                      updated_at = NOW()
        RETURNING product_id, severity, headline, details, is_active, updated_at
        "#,
    )
    .bind(product_id)
    .bind(&sev)
    .bind(headline.chars().take(160).collect::<String>())
    .bind(payload.details.trim().chars().take(500).collect::<String>())
    .bind(payload.is_active)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductDocumentDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub doc_type: String,
    pub title: String,
    pub file_url: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddProductDocumentRequest {
    #[serde(default = "default_doc_type")]
    pub doc_type: String,
    pub title: String,
    pub file_url: String,
}

pub(super) fn default_doc_type() -> String {
    "manual".to_string()
}

pub async fn list_product_documents(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductDocumentDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ProductDocumentDto>(
        "SELECT id, product_id, doc_type, title, file_url, created_at FROM product_documents WHERE product_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_product_document(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<AddProductDocumentRequest>,
) -> Result<(StatusCode, Json<ProductDocumentDto>), AppError> {
    auth.require_seller_or_admin()?;
    let doc_type = payload.doc_type.trim().to_lowercase();
    if !matches!(
        doc_type.as_str(),
        "manual" | "spec_sheet" | "warranty_card" | "safety_sheet"
    ) {
        return Err(AppError::BadRequest(
            "doc_type must be manual, spec_sheet, warranty_card, or safety_sheet".to_string(),
        ));
    }
    let title = payload.title.trim();
    let url = payload.file_url.trim();
    if title.len() < 2
        || (!url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with('/'))
    {
        return Err(AppError::BadRequest(
            "valid title and http(s)/relative file_url required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ProductDocumentDto>(
        "INSERT INTO product_documents (id, product_id, doc_type, title, file_url) VALUES ($1, $2, $3, $4, $5) RETURNING id, product_id, doc_type, title, file_url, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(product_id)
    .bind(&doc_type)
    .bind(title.chars().take(120).collect::<String>())
    .bind(url)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_product_document(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((product_id, doc_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this product".to_string(),
        ));
    }

    sqlx::query("DELETE FROM product_documents WHERE id = $1 AND product_id = $2")
        .bind(doc_id)
        .bind(product_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ProductCertificationDto {
    pub id: Uuid,
    pub product_id: Uuid,
    pub cert_code: String,
    pub issuer: String,
    pub certificate_number: String,
    pub verified_until: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CertificationInput {
    pub cert_code: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub certificate_number: String,
    pub verified_until: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertCertificationsRequest {
    pub certifications: Vec<CertificationInput>,
}

pub async fn list_product_certifications(
    State(state): State<AppState>,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<ProductCertificationDto>>, AppError> {
    let pool = state.require_read_db()?;

    let rows = sqlx::query_as::<_, ProductCertificationDto>(
        "SELECT id, product_id, cert_code, issuer, certificate_number, TO_CHAR(verified_until, 'YYYY-MM-DD') AS verified_until FROM product_certifications WHERE product_id = $1 ORDER BY created_at ASC",
    )
    .bind(product_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn upsert_product_certifications(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(product_id): Path<Uuid>,
    Json(payload): Json<UpsertCertificationsRequest>,
) -> Result<Json<Vec<ProductCertificationDto>>, AppError> {
    let pool = state.require_db()?;
    crate::modules::guards::assert_product_owner(pool, product_id, &auth).await?;

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM product_certifications WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;

    for item in payload.certifications.iter().take(12) {
        let code = item.cert_code.trim();
        if code.is_empty() {
            continue;
        }
        let parsed_date = item
            .verified_until
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
        sqlx::query(
            "INSERT INTO product_certifications (id, product_id, cert_code, issuer, certificate_number, verified_until) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(product_id)
        .bind(code.chars().take(40).collect::<String>())
        .bind(item.issuer.trim().chars().take(80).collect::<String>())
        .bind(item.certificate_number.trim().chars().take(80).collect::<String>())
        .bind(parsed_date)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    list_product_certifications(State(state), Path(product_id)).await
}
