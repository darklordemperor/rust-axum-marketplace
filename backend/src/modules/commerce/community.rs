//! `commerce::community` — modular handlers and DTOs.

use super::*;

pub async fn vote_flash_poll(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(poll_id): Path<Uuid>,
) -> Result<Json<FlashPollDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO flash_poll_votes (poll_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(poll_id)
    .bind(auth.user_id)
    .execute(pool)
    .await?;

    let dto = sqlx::query_as::<_, FlashPollDto>(
        r#"
        SELECT p.id, p.question, p.product_id, COUNT(v.user_id)::BIGINT AS votes_count, p.ends_at
        FROM flash_polls p
        LEFT JOIN flash_poll_votes v ON v.poll_id = p.id
        WHERE p.id = $1
        GROUP BY p.id
        "#,
    )
    .bind(poll_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("poll not found".to_string()))?;

    Ok(Json(dto))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WalletTransferRequest {
    pub recipient_email: String,
    pub amount_cents: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WalletTransferResponse {
    pub recipient_email: String,
    pub transferred_cents: i64,
    pub sender_new_balance_cents: i64,
}

/// Deadlock-free atomic P2P wallet transfer locking accounts in deterministic UUID order.
pub async fn transfer_wallet_credit(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<WalletTransferRequest>,
) -> Result<Json<WalletTransferResponse>, AppError> {
    if payload.amount_cents < 100 || payload.amount_cents > 5_000_000 {
        return Err(AppError::BadRequest(
            "amount_cents must be between 100 (1 THB) and 5,000,000 (50,000 THB)".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let recipient_id: Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE LOWER(email) = LOWER($1)")
            .bind(payload.recipient_email.trim())
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("recipient email not found".to_string()))?;

    if recipient_id == auth.user_id {
        return Err(AppError::BadRequest(
            "cannot transfer wallet credit to yourself".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    // Ensure both wallet rows exist, then lock in deterministic UUID order to prevent deadlocks
    for uid in [auth.user_id, recipient_id] {
        sqlx::query(
            "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 0, 0) ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(uid)
        .execute(&mut *tx)
        .await?;
    }
    let (first_id, second_id) = if auth.user_id < recipient_id {
        (auth.user_id, recipient_id)
    } else {
        (recipient_id, auth.user_id)
    };
    let _ = sqlx::query("SELECT user_id FROM wallet_accounts WHERE user_id IN ($1, $2) ORDER BY user_id ASC FOR UPDATE")
        .bind(first_id)
        .bind(second_id)
        .fetch_all(&mut *tx)
        .await?;

    let sender_bal: i64 =
        sqlx::query_scalar("SELECT balance_cents FROM wallet_accounts WHERE user_id = $1")
            .bind(auth.user_id)
            .fetch_one(&mut *tx)
            .await?;
    if sender_bal < payload.amount_cents {
        return Err(AppError::Conflict("insufficient wallet balance".to_string()));
    }

    let sender_new_balance_cents: i64 = sqlx::query_scalar(
        "UPDATE wallet_accounts SET balance_cents = balance_cents - $1, updated_at = NOW() WHERE user_id = $2 RETURNING balance_cents",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE wallet_accounts SET balance_cents = balance_cents + $1, updated_at = NOW() WHERE user_id = $2",
    )
    .bind(payload.amount_cents)
    .bind(recipient_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'p2p_transfer_out')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(-payload.amount_cents)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'p2p_transfer_in')",
    )
    .bind(Uuid::now_v7())
    .bind(recipient_id)
    .bind(payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(WalletTransferResponse {
        recipient_email: payload.recipient_email.trim().to_lowercase(),
        transferred_cents: payload.amount_cents,
        sender_new_balance_cents,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShippingVoucherDto {
    pub id: Uuid,
    pub code: String,
    pub title: String,
    pub max_discount_cents: i64,
    pub min_order_cents: i64,
    pub max_claims: i32,
    pub claimed_count: i32,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateShippingVoucherRequest {
    pub code: String,
    pub title: String,
    pub max_discount_cents: i64,
    #[serde(default)]
    pub min_order_cents: i64,
    #[serde(default = "default_max_claims")]
    pub max_claims: i32,
}

pub(super) fn default_max_claims() -> i32 {
    500
}

pub async fn list_shipping_vouchers(
    State(state): State<AppState>,
) -> Result<Json<Vec<ShippingVoucherDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShippingVoucherDto>(
        "SELECT id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at FROM shipping_vouchers WHERE is_active = TRUE AND expires_at > NOW() ORDER BY created_at DESC LIMIT 20",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_shipping_voucher(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateShippingVoucherRequest>,
) -> Result<(StatusCode, Json<ShippingVoucherDto>), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let code = payload.code.trim().to_uppercase();
    if code.len() < 3 || payload.max_discount_cents <= 0 {
        return Err(AppError::BadRequest(
            "code (3+ chars) and positive max_discount_cents required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, ShippingVoucherDto>(
        r#"
        INSERT INTO shipping_vouchers (id, code, title, max_discount_cents, min_order_cents, max_claims, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6, NOW() + INTERVAL '60 days')
        RETURNING id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(&code)
    .bind(payload.title.trim())
    .bind(payload.max_discount_cents)
    .bind(payload.min_order_cents.max(0))
    .bind(payload.max_claims.max(1))
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn claim_shipping_voucher(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(voucher_id): Path<Uuid>,
) -> Result<Json<ShippingVoucherDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(i32, i32, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT claimed_count, max_claims, is_active, expires_at FROM shipping_vouchers WHERE id = $1 FOR UPDATE",
    )
    .bind(voucher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (claimed, max_claims, active, expires_at) =
        row.ok_or_else(|| AppError::NotFound("shipping voucher not found".to_string()))?;
    if !active || expires_at <= Utc::now() {
        return Err(AppError::Conflict("voucher has expired".to_string()));
    }
    if claimed >= max_claims {
        return Err(AppError::Conflict("voucher quota exhausted".to_string()));
    }

    let inserted = sqlx::query(
        "INSERT INTO user_shipping_vouchers (voucher_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(voucher_id)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(AppError::Conflict(
            "you have already claimed this shipping voucher".to_string(),
        ));
    }

    let dto = sqlx::query_as::<_, ShippingVoucherDto>(
        "UPDATE shipping_vouchers SET claimed_count = claimed_count + 1 WHERE id = $1 RETURNING id, code, title, max_discount_cents, min_order_cents, max_claims, claimed_count, expires_at",
    )
    .bind(voucher_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WalletWithdrawalDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub amount_cents: i64,
    pub bank_account: String,
    pub status: String,
    pub admin_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub processed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWithdrawalRequest {
    pub amount_cents: i64,
    pub bank_account: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ProcessWithdrawalRequest {
    pub status: String,
    #[serde(default)]
    pub admin_note: String,
}

pub async fn list_my_withdrawals(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<WalletWithdrawalDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = if auth.role == "admin" {
        sqlx::query_as::<_, WalletWithdrawalDto>(
            "SELECT id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at FROM wallet_withdrawals ORDER BY created_at DESC LIMIT 50",
        )
        .fetch_all(&pool)
        .await?
    } else {
        sqlx::query_as::<_, WalletWithdrawalDto>(
            "SELECT id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at FROM wallet_withdrawals WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
        )
        .bind(auth.user_id)
        .fetch_all(&pool)
        .await?
    };

    Ok(Json(rows))
}

pub async fn request_wallet_withdrawal(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateWithdrawalRequest>,
) -> Result<(StatusCode, Json<WalletWithdrawalDto>), AppError> {
    if payload.amount_cents < 10_000 {
        return Err(AppError::BadRequest(
            "minimum withdrawal is 10,000 cents (100 THB)".to_string(),
        ));
    }
    let bank = payload.bank_account.trim().to_string();
    if bank.len() < 6 {
        return Err(AppError::BadRequest(
            "valid bank_account is required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let bal: Option<i64> = sqlx::query_scalar(
        "SELECT balance_cents FROM wallet_accounts WHERE user_id = $1 FOR UPDATE",
    )
    .bind(auth.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    if bal.unwrap_or(0) < payload.amount_cents {
        return Err(AppError::Conflict("insufficient wallet balance".to_string()));
    }

    sqlx::query(
        "UPDATE wallet_accounts SET balance_cents = balance_cents - $1, updated_at = NOW() WHERE user_id = $2",
    )
    .bind(payload.amount_cents)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'withdrawal_hold')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(-payload.amount_cents)
    .execute(&mut *tx)
    .await?;

    let dto = sqlx::query_as::<_, WalletWithdrawalDto>(
        "INSERT INTO wallet_withdrawals (id, user_id, amount_cents, bank_account, status) VALUES ($1, $2, $3, $4, 'pending') RETURNING id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(payload.amount_cents)
    .bind(&bank)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_process_withdrawal(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(withdrawal_id): Path<Uuid>,
    Json(payload): Json<ProcessWithdrawalRequest>,
) -> Result<Json<WalletWithdrawalDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if st != "approved" && st != "rejected" {
        return Err(AppError::BadRequest(
            "status must be 'approved' or 'rejected'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT user_id, amount_cents, status FROM wallet_withdrawals WHERE id = $1 FOR UPDATE",
    )
    .bind(withdrawal_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (uid, amount_cents, cur_status) =
        row.ok_or_else(|| AppError::NotFound("withdrawal not found".to_string()))?;
    if cur_status != "pending" {
        return Err(AppError::Conflict("withdrawal already processed".to_string()));
    }

    if st == "rejected" {
        sqlx::query(
            "UPDATE wallet_accounts SET balance_cents = balance_cents + $1, updated_at = NOW() WHERE user_id = $2",
        )
        .bind(amount_cents)
        .bind(uid)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, $3, 0, 'withdrawal_rejected_refund')",
        )
        .bind(Uuid::now_v7())
        .bind(uid)
        .bind(amount_cents)
        .execute(&mut *tx)
        .await?;
    }

    let dto = sqlx::query_as::<_, WalletWithdrawalDto>(
        "UPDATE wallet_withdrawals SET status = $1, admin_note = $2, processed_at = NOW() WHERE id = $3 RETURNING id, user_id, amount_cents, bank_account, status, admin_note, created_at, processed_at",
    )
    .bind(&st)
    .bind(payload.admin_note.trim())
    .bind(withdrawal_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserGrowthPointDto {
    pub month: String,
    pub new_buyers: i64,
    pub new_sellers: i64,
    pub total_new: i64,
}

pub async fn get_user_growth_analytics(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<UserGrowthPointDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, UserGrowthPointDto>(
        r#"
        SELECT
            TO_CHAR(DATE_TRUNC('month', created_at), 'YYYY-MM') AS month,
            COUNT(*) FILTER (WHERE role = 'buyer')::BIGINT AS new_buyers,
            COUNT(*) FILTER (WHERE role = 'seller')::BIGINT AS new_sellers,
            COUNT(*)::BIGINT AS total_new
        FROM users
        WHERE created_at >= NOW() - INTERVAL '6 months'
        GROUP BY DATE_TRUNC('month', created_at)
        ORDER BY DATE_TRUNC('month', created_at) DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckinStatusDto {
    pub checked_in_today: bool,
    pub streak_days: i32,
    pub points_awarded_today: i32,
}

pub async fn get_checkin_status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CheckinStatusDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let today = Utc::now().date_naive();
    let row: Option<(i32, i32)> = sqlx::query_as(
        "SELECT streak_days, points_awarded FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(today)
    .fetch_optional(&pool)
    .await?;

    if let Some((streak_days, points_awarded_today)) = row {
        return Ok(Json(CheckinStatusDto {
            checked_in_today: true,
            streak_days,
            points_awarded_today,
        }));
    }

    let yesterday = today - chrono::Duration::days(1);
    let prev_streak: i32 = sqlx::query_scalar(
        "SELECT streak_days FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(yesterday)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(0);

    Ok(Json(CheckinStatusDto {
        checked_in_today: false,
        streak_days: prev_streak,
        points_awarded_today: 0,
    }))
}

pub async fn daily_wallet_checkin(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CheckinStatusDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let today = Utc::now().date_naive();
    let yesterday = today - chrono::Duration::days(1);

    let mut tx = pool.begin().await?;
    let prev_streak: i32 = sqlx::query_scalar(
        "SELECT streak_days FROM daily_checkins WHERE user_id = $1 AND checkin_date = $2",
    )
    .bind(auth.user_id)
    .bind(yesterday)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(0);

    let new_streak = prev_streak + 1;
    let pts = (10 * new_streak.min(5)).max(10); // 10..50 pts

    let inserted = sqlx::query(
        "INSERT INTO daily_checkins (user_id, checkin_date, streak_days, points_awarded) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(today)
    .bind(new_streak)
    .bind(pts)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    if inserted == 0 {
        tx.commit().await?;
        return get_checkin_status(State(state), auth).await;
    }

    sqlx::query(
        r#"
        INSERT INTO wallet_accounts (user_id, balance_cents, points)
        VALUES ($1, 0, $2)
        ON CONFLICT (user_id)
        DO UPDATE SET points = wallet_accounts.points + EXCLUDED.points, updated_at = NOW()
        "#,
    )
    .bind(auth.user_id)
    .bind(pts)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO wallet_ledger (id, user_id, delta_cents, delta_points, reason) VALUES ($1, $2, 0, $3, 'daily_checkin')",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(pts)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(CheckinStatusDto {
        checked_in_today: true,
        streak_days: new_streak,
        points_awarded_today: pts,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopKycDto {
    pub id: Uuid,
    pub shop_id: Uuid,
    pub registration_number: String,
    pub document_url: String,
    pub status: String,
    pub reviewer_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SubmitKycRequest {
    pub shop_id: Uuid,
    pub registration_number: String,
    pub document_url: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewKycRequest {
    pub status: String,
    #[serde(default)]
    pub reviewer_note: String,
}

pub async fn submit_shop_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<SubmitKycRequest>,
) -> Result<(StatusCode, Json<ShopKycDto>), AppError> {
    auth.require_seller_or_admin()?;
    let reg = payload.registration_number.trim().to_string();
    let doc = payload.document_url.trim().to_string();
    if reg.len() < 5 || !doc.starts_with("http") {
        return Err(AppError::BadRequest(
            "valid registration_number and http(s) document_url required".to_string(),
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

    let dto = sqlx::query_as::<_, ShopKycDto>(
        "INSERT INTO shop_kyc_submissions (id, shop_id, registration_number, document_url, status) VALUES ($1, $2, $3, $4, 'pending') RETURNING id, shop_id, registration_number, document_url, status, reviewer_note, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(payload.shop_id)
    .bind(&reg)
    .bind(&doc)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn admin_list_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopKycDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopKycDto>(
        "SELECT id, shop_id, registration_number, document_url, status, reviewer_note, created_at FROM shop_kyc_submissions ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn admin_review_kyc(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(kyc_id): Path<Uuid>,
    Json(payload): Json<ReviewKycRequest>,
) -> Result<Json<ShopKycDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let st = payload.status.trim().to_lowercase();
    if st != "approved" && st != "rejected" {
        return Err(AppError::BadRequest(
            "status must be 'approved' or 'rejected'".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let mut tx = pool.begin().await?;
    let dto = sqlx::query_as::<_, ShopKycDto>(
        "UPDATE shop_kyc_submissions SET status = $1, reviewer_note = $2, reviewed_by = $3, reviewed_at = NOW() WHERE id = $4 RETURNING id, shop_id, registration_number, document_url, status, reviewer_note, created_at",
    )
    .bind(&st)
    .bind(payload.reviewer_note.trim())
    .bind(auth.user_id)
    .bind(kyc_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("KYC submission not found".to_string()))?;

    if st == "approved" {
        sqlx::query("UPDATE shops SET is_verified = TRUE WHERE id = $1")
            .bind(dto.shop_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "shop.kyc_reviewed",
        "shop",
        Some(dto.shop_id),
        serde_json::json!({ "kyc_id": kyc_id, "status": st }),
        None,
    )
    .await;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RotateWebhookSecretResponse {
    pub webhook_id: Uuid,
    pub new_signing_secret: String,
}

pub async fn rotate_webhook_secret(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(webhook_id): Path<Uuid>,
) -> Result<Json<RotateWebhookSecretResponse>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.owner_id FROM shop_webhooks w JOIN shops s ON s.id = w.shop_id WHERE w.id = $1",
    )
    .bind(webhook_id)
    .fetch_optional(pool)
    .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("webhook not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "you do not own this webhook".to_string(),
        ));
    }

    let new_secret = format!("whsec_{}", Uuid::now_v7().simple());
    sqlx::query("UPDATE shop_webhooks SET signing_secret = $1 WHERE id = $2")
        .bind(&new_secret)
        .bind(webhook_id)
        .execute(pool)
        .await?;

    record_audit_log(
        pool,
        auth.user_id,
        &auth.role,
        "webhook.secret_rotated",
        "shop_webhook",
        Some(webhook_id),
        serde_json::json!({ "rotated": true }),
        None,
    )
    .await;

    Ok(Json(RotateWebhookSecretResponse {
        webhook_id,
        new_signing_secret: new_secret,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct CategoryPerformanceDto {
    pub category_name: String,
    pub active_products: i64,
    pub units_sold: i64,
    pub gmv_cents: i64,
    pub avg_rating: f64,
}

pub async fn get_category_performance(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CategoryPerformanceDto>>, AppError> {
    auth.require_seller_or_admin()?;
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, CategoryPerformanceDto>(
        r#"
        SELECT
            c.name AS category_name,
            COUNT(DISTINCT p.id) FILTER (WHERE p.is_active = TRUE)::BIGINT AS active_products,
            COALESCE(SUM(CASE WHEN o.status IN ('paid', 'processing', 'shipped', 'delivered') THEN oi.quantity ELSE 0 END), 0)::BIGINT AS units_sold,
            COALESCE(SUM(CASE WHEN o.status IN ('paid', 'processing', 'shipped', 'delivered') THEN oi.unit_price_cents * oi.quantity ELSE 0 END), 0)::BIGINT AS gmv_cents,
            COALESCE(ROUND(AVG(r.rating)::NUMERIC, 2)::FLOAT8, 0.0) AS avg_rating
        FROM categories c
        LEFT JOIN products p ON p.category_id = c.id
        LEFT JOIN order_items oi ON oi.product_id = p.id
        LEFT JOIN orders o ON o.id = oi.order_id
        LEFT JOIN reviews r ON r.product_id = p.id
        GROUP BY c.id, c.name
        ORDER BY gmv_cents DESC, active_products DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DataExportLogDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub export_kind: String,
    pub row_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordDataExportRequest {
    pub export_kind: String,
    #[serde(default)]
    pub row_count: i32,
}

pub async fn list_data_export_logs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DataExportLogDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DataExportLogDto>(
        "SELECT id, user_id, export_kind, row_count, created_at FROM data_export_logs ORDER BY created_at DESC LIMIT 50",
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn record_data_export_event(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RecordDataExportRequest>,
) -> Result<(StatusCode, Json<DataExportLogDto>), AppError> {
    let kind = payload.export_kind.trim().to_string();
    if kind.is_empty() || kind.len() > 64 {
        return Err(AppError::BadRequest("valid export_kind required".to_string()));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, DataExportLogDto>(
        "INSERT INTO data_export_logs (id, user_id, export_kind, row_count) VALUES ($1, $2, $3, $4) RETURNING id, user_id, export_kind, row_count, created_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&kind)
    .bind(payload.row_count.max(0))
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftRegistryDto {
    pub id: Uuid,
    pub title: String,
    pub occasion: String,
    pub share_code: String,
    pub item_count: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftRegistryRequest {
    pub title: String,
    #[serde(default = "default_occasion")]
    pub occasion: String,
}

pub(super) fn default_occasion() -> String {
    "birthday".to_string()
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddRegistryItemRequest {
    pub product_id: Uuid,
    #[serde(default = "default_reg_qty")]
    pub desired_qty: i32,
}

pub(super) fn default_reg_qty() -> i32 {
    1
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SharedRegistryItemDto {
    pub product_id: Uuid,
    pub title: String,
    pub price_cents: i64,
    pub desired_qty: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SharedGiftRegistryResponse {
    pub title: String,
    pub occasion: String,
    pub share_code: String,
    pub items: Vec<SharedRegistryItemDto>,
}

pub async fn list_my_registries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GiftRegistryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GiftRegistryDto>(
        r#"
        SELECT r.id, r.title, r.occasion, r.share_code, COUNT(i.product_id)::BIGINT AS item_count, r.created_at
        FROM gift_registries r
        LEFT JOIN gift_registry_items i ON i.registry_id = r.id
        WHERE r.user_id = $1
        GROUP BY r.id
        ORDER BY r.created_at DESC
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_gift_registry(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftRegistryRequest>,
) -> Result<(StatusCode, Json<GiftRegistryDto>), AppError> {
    let title = payload.title.trim().to_string();
    if title.len() < 2 {
        return Err(AppError::BadRequest(
            "registry title must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let id = Uuid::now_v7();
    let raw = id.simple().to_string().to_uppercase();
    let share_code = format!("REG-{}", &raw[raw.len() - 8..]);
    let created_at: DateTime<Utc> = sqlx::query_scalar(
        "INSERT INTO gift_registries (id, user_id, title, occasion, share_code) VALUES ($1, $2, $3, $4, $5) RETURNING created_at",
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(&title)
    .bind(payload.occasion.trim())
    .bind(&share_code)
    .fetch_one(pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(GiftRegistryDto {
            id,
            title,
            occasion: payload.occasion,
            share_code,
            item_count: 0,
            created_at,
        }),
    ))
}

pub async fn add_gift_registry_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(registry_id): Path<Uuid>,
    Json(payload): Json<AddRegistryItemRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let owns: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM gift_registries WHERE id = $1 AND user_id = $2)",
    )
    .bind(registry_id)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;
    if !owns {
        return Err(AppError::Forbidden("you do not own this registry".to_string()));
    }

    sqlx::query(
        "INSERT INTO gift_registry_items (registry_id, product_id, desired_qty) VALUES ($1, $2, $3) ON CONFLICT (registry_id, product_id) DO UPDATE SET desired_qty = EXCLUDED.desired_qty",
    )
    .bind(registry_id)
    .bind(payload.product_id)
    .bind(payload.desired_qty.max(1))
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_shared_gift_registry(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<SharedGiftRegistryResponse>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let reg: Option<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, title, occasion, share_code FROM gift_registries WHERE UPPER(share_code) = UPPER($1)",
    )
    .bind(code.trim())
    .fetch_optional(&pool)
    .await?;
    let (reg_id, title, occasion, share_code) =
        reg.ok_or_else(|| AppError::NotFound("gift registry not found".to_string()))?;

    let items = sqlx::query_as::<_, SharedRegistryItemDto>(
        "SELECT i.product_id, p.title, p.price_cents, i.desired_qty FROM gift_registry_items i JOIN products p ON p.id = i.product_id WHERE i.registry_id = $1",
    )
    .bind(reg_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(SharedGiftRegistryResponse {
        title,
        occasion,
        share_code,
        items,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentMethodsAnalyticsDto {
    pub total_checkouts: i64,
    pub paid_checkouts: i64,
    pub wallet_assisted_checkouts: i64,
    pub coupon_assisted_checkouts: i64,
    pub total_wallet_used_cents: i64,
    pub total_coupon_discount_cents: i64,
}

