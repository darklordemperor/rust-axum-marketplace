//! `auth::account` — modular handlers and DTOs.

use super::*;

pub async fn get_tax_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Option<TaxProfileDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, TaxProfileDto>(
        "SELECT entity_name, tax_id, branch_code, billing_address FROM user_tax_profiles WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?;

    Ok(Json(row))
}

pub async fn upsert_tax_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<TaxProfileDto>,
) -> Result<Json<TaxProfileDto>, AppError> {
    let entity = payload.entity_name.trim().to_string();
    let tax_id = payload.tax_id.trim().to_string();
    if entity.len() < 2 || tax_id.len() < 10 || tax_id.len() > 20 {
        return Err(AppError::BadRequest(
            "entity_name and valid tax_id (10..20 chars) are required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, TaxProfileDto>(
        r#"
        INSERT INTO user_tax_profiles (user_id, entity_name, tax_id, branch_code, billing_address, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            entity_name = EXCLUDED.entity_name,
            tax_id = EXCLUDED.tax_id,
            branch_code = EXCLUDED.branch_code,
            billing_address = EXCLUDED.billing_address,
            updated_at = NOW()
        RETURNING entity_name, tax_id, branch_code, billing_address
        "#,
    )
    .bind(auth.user_id)
    .bind(&entity)
    .bind(&tax_id)
    .bind(payload.branch_code.trim())
    .bind(payload.billing_address.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(row))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct LoginHistoryDto {
    pub id: Uuid,
    pub ip_address: String,
    pub user_agent: String,
    pub outcome: String,
    pub created_at: DateTime<Utc>,
}

pub async fn list_login_history(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<LoginHistoryDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, LoginHistoryDto>(
        "SELECT id, ip_address, user_agent, outcome, created_at FROM login_history WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeleteAccountRequest {
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeleteAccountResponse {
    pub anonymized_email: String,
    pub status: &'static str,
}

/// PDPA Right-to-Erasure: verifies password, anonymizes PII, suspends account, and revokes all tokens & API keys.
pub async fn delete_my_account(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<DeleteAccountRequest>,
) -> Result<Json<DeleteAccountResponse>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let current_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(auth.user_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("user not found".to_string()))?;

    if !verify_password(&payload.password, &current_hash)? {
        return Err(AppError::Unauthorized(
            "password confirmation failed".to_string(),
        ));
    }

    let anon_email = format!("deleted-{}@anonymized.local", &auth.user_id.simple().to_string()[20..]);
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE users SET email = $1, display_name = 'Deleted User', is_suspended = TRUE, updated_at = NOW() WHERE id = $2",
    )
    .bind(&anon_email)
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE api_keys SET revoked_at = NOW() WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(auth.user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(Json(DeleteAccountResponse {
        anonymized_email: anon_email,
        status: "anonymized_and_deactivated",
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserConsentDto {
    pub id: Uuid,
    pub consent_type: String,
    pub policy_version: String,
    pub granted: bool,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecordConsentRequest {
    pub consent_type: String,
    #[serde(default = "default_policy_ver")]
    pub policy_version: String,
    pub granted: bool,
}

pub(super) fn default_policy_ver() -> String {
    "v1.0".to_string()
}

pub async fn list_my_consents(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<UserConsentDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, UserConsentDto>(
        "SELECT id, consent_type, policy_version, granted, recorded_at FROM user_consents WHERE user_id = $1 ORDER BY recorded_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn record_my_consent(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<RecordConsentRequest>,
) -> Result<(StatusCode, Json<UserConsentDto>), AppError> {
    let ct = payload.consent_type.trim().to_lowercase();
    if !matches!(ct.as_str(), "privacy_policy" | "marketing_email" | "analytics_cookies") {
        return Err(AppError::BadRequest(
            "consent_type must be privacy_policy, marketing_email, or analytics_cookies"
                .to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, UserConsentDto>(
        "INSERT INTO user_consents (id, user_id, consent_type, policy_version, granted) VALUES ($1, $2, $3, $4, $5) RETURNING id, consent_type, policy_version, granted, recorded_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(&ct)
    .bind(payload.policy_version.trim())
    .bind(payload.granted)
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecurityCheckupDto {
    pub score: i32,
    pub totp_enabled: bool,
    pub email_verified: bool,
    pub active_sessions: i64,
    pub recommendations: Vec<&'static str>,
}

pub async fn get_security_checkup(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecurityCheckupDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (totp_enabled, email_verified): (bool, bool) = sqlx::query_as(
        "SELECT COALESCE(totp_enabled, FALSE), COALESCE(email_verified, FALSE) FROM users WHERE id = $1",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let active_sessions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM refresh_tokens WHERE user_id = $1 AND revoked_at IS NULL AND expires_at > NOW()",
    )
    .bind(auth.user_id)
    .fetch_one(&pool)
    .await?;

    let mut score = 40;
    let mut recommendations = Vec::new();
    if totp_enabled {
        score += 35;
    } else {
        recommendations.push("Enable 2FA (TOTP) authenticator for stronger login protection");
    }
    if email_verified {
        score += 15;
    } else {
        recommendations.push("Verify your email address");
    }
    if active_sessions <= 3 {
        score += 10;
    } else {
        recommendations.push("Review and revoke unused active login sessions");
    }

    Ok(Json(SecurityCheckupDto {
        score,
        totp_enabled,
        email_verified,
        active_sessions,
        recommendations,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProfileRequest {
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub bio: Option<String>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct UserProfileDto {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub bio: Option<String>,
}

pub async fn update_my_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<UserProfileDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let clean_name = payload
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| s.len() >= 2)
        .map(|s| s.chars().take(80).collect::<String>());
    let clean_avatar = payload
        .avatar_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clean_bio = payload
        .bio
        .as_deref()
        .map(str::trim)
        .map(|s| s.chars().take(300).collect::<String>());

    let dto = sqlx::query_as::<_, UserProfileDto>(
        r#"
        UPDATE users
        SET display_name = COALESCE($1, display_name),
            avatar_url = COALESCE($2, avatar_url),
            bio = COALESCE($3, bio),
            updated_at = NOW()
        WHERE id = $4
        RETURNING id, email, display_name, avatar_url, bio
        "#,
    )
    .bind(&clean_name)
    .bind(&clean_avatar)
    .bind(&clean_bio)
    .bind(auth.user_id)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DigestPrefsDto {
    pub weekly_order_summary: bool,
    pub restock_digest: bool,
    pub shop_news_digest: bool,
    pub preferred_hour_utc: i16,
}

pub async fn get_digest_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DigestPrefsDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, DigestPrefsDto>(
        "SELECT weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc FROM user_digest_prefs WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(DigestPrefsDto {
        weekly_order_summary: true,
        restock_digest: true,
        shop_news_digest: false,
        preferred_hour_utc: 2,
    });

    Ok(Json(row))
}

pub async fn upsert_digest_prefs(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<DigestPrefsDto>,
) -> Result<Json<DigestPrefsDto>, AppError> {
    if !(0..=23).contains(&payload.preferred_hour_utc) {
        return Err(AppError::BadRequest(
            "preferred_hour_utc must be 0..=23".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, DigestPrefsDto>(
        r#"
        INSERT INTO user_digest_prefs (user_id, weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            weekly_order_summary = EXCLUDED.weekly_order_summary,
            restock_digest = EXCLUDED.restock_digest,
            shop_news_digest = EXCLUDED.shop_news_digest,
            preferred_hour_utc = EXCLUDED.preferred_hour_utc,
            updated_at = NOW()
        RETURNING weekly_order_summary, restock_digest, shop_news_digest, preferred_hour_utc
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.weekly_order_summary)
    .bind(payload.restock_digest)
    .bind(payload.shop_news_digest)
    .bind(payload.preferred_hour_utc)
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct ShopBookmarkDto {
    pub shop_id: Uuid,
    pub shop_name: String,
    pub shop_slug: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddShopBookmarkRequest {
    pub shop_id: Uuid,
}

pub async fn list_shop_bookmarks(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ShopBookmarkDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, ShopBookmarkDto>(
        r#"
        SELECT b.shop_id, s.name AS shop_name, s.slug AS shop_slug, b.created_at
        FROM user_shop_bookmarks b
        JOIN shops s ON s.id = b.shop_id
        WHERE b.user_id = $1
        ORDER BY b.created_at DESC
        LIMIT 50
        "#,
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn add_shop_bookmark(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<AddShopBookmarkRequest>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query(
        "INSERT INTO user_shop_bookmarks (user_id, shop_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.user_id)
    .bind(payload.shop_id)
    .execute(pool)
    .await?;

    Ok(StatusCode::CREATED)
}

pub async fn remove_shop_bookmark(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(shop_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_shop_bookmarks WHERE user_id = $1 AND shop_id = $2")
        .bind(auth.user_id)
        .bind(shop_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, Deserialize, FromRow, ToSchema)]
pub struct UserSizeProfileDto {
    pub height_cm: Option<i16>,
    pub weight_kg: Option<i16>,
    pub shirt_size: String,
    pub shoe_size_eu: String,
}

pub async fn get_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UserSizeProfileDto>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, UserSizeProfileDto>(
        "SELECT height_cm, weight_kg, shirt_size, shoe_size_eu FROM user_size_profiles WHERE user_id = $1",
    )
    .bind(auth.user_id)
    .fetch_optional(&pool)
    .await?
    .unwrap_or(UserSizeProfileDto {
        height_cm: None,
        weight_kg: None,
        shirt_size: String::new(),
        shoe_size_eu: String::new(),
    });

    Ok(Json(row))
}

pub async fn upsert_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<UserSizeProfileDto>,
) -> Result<Json<UserSizeProfileDto>, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, UserSizeProfileDto>(
        r#"
        INSERT INTO user_size_profiles (user_id, height_cm, weight_kg, shirt_size, shoe_size_eu, updated_at)
        VALUES ($1, $2, $3, $4, $5, NOW())
        ON CONFLICT (user_id)
        DO UPDATE SET
            height_cm = EXCLUDED.height_cm,
            weight_kg = EXCLUDED.weight_kg,
            shirt_size = EXCLUDED.shirt_size,
            shoe_size_eu = EXCLUDED.shoe_size_eu,
            updated_at = NOW()
        RETURNING height_cm, weight_kg, shirt_size, shoe_size_eu
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.height_cm)
    .bind(payload.weight_kg)
    .bind(payload.shirt_size.trim())
    .bind(payload.shoe_size_eu.trim())
    .fetch_one(pool)
    .await?;

    Ok(Json(dto))
}

pub async fn delete_size_profile(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM user_size_profiles WHERE user_id = $1")
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct GiftRecipientDto {
    pub id: Uuid,
    pub recipient_name: String,
    pub relationship: String,
    pub occasion_label: String,
    pub default_note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGiftRecipientRequest {
    pub recipient_name: String,
    #[serde(default)]
    pub relationship: String,
    #[serde(default)]
    pub occasion_label: String,
    #[serde(default)]
    pub default_note: String,
}

pub async fn list_gift_recipients(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<GiftRecipientDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, GiftRecipientDto>(
        "SELECT id, recipient_name, relationship, occasion_label, default_note, created_at FROM buyer_gift_recipients WHERE user_id = $1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_gift_recipient(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateGiftRecipientRequest>,
) -> Result<(StatusCode, Json<GiftRecipientDto>), AppError> {
    let name = payload.recipient_name.trim();
    if name.len() < 2 {
        return Err(AppError::BadRequest(
            "recipient_name must be at least 2 characters".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, GiftRecipientDto>(
        r#"
        INSERT INTO buyer_gift_recipients (id, user_id, recipient_name, relationship, occasion_label, default_note)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, recipient_name, relationship, occasion_label, default_note, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(name.chars().take(100).collect::<String>())
    .bind(payload.relationship.trim().chars().take(60).collect::<String>())
    .bind(payload.occasion_label.trim().chars().take(60).collect::<String>())
    .bind(payload.default_note.trim().chars().take(200).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_gift_recipient(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(recipient_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM buyer_gift_recipients WHERE id = $1 AND user_id = $2")
        .bind(recipient_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SpacePresetDto {
    pub id: Uuid,
    pub label: String,
    pub width_cm: f64,
    pub depth_cm: f64,
    pub height_cm: f64,
    pub notes: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSpacePresetRequest {
    pub label: String,
    pub width_cm: f64,
    pub depth_cm: f64,
    #[serde(default)]
    pub height_cm: f64,
    #[serde(default)]
    pub notes: String,
}

pub async fn list_space_presets(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<SpacePresetDto>>, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, SpacePresetDto>(
        "SELECT id, label, width_cm, depth_cm, height_cm, notes, created_at FROM buyer_space_presets WHERE user_id = $1 ORDER BY created_at DESC LIMIT 20",
    )
    .bind(auth.user_id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

pub async fn create_space_preset(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateSpacePresetRequest>,
) -> Result<(StatusCode, Json<SpacePresetDto>), AppError> {
    let label = payload.label.trim();
    if label.len() < 2 || payload.width_cm < 0.0 || payload.depth_cm < 0.0 || payload.height_cm < 0.0 {
        return Err(AppError::BadRequest(
            "label (>= 2 chars) and non-negative cm dimensions required".to_string(),
        ));
    }
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let dto = sqlx::query_as::<_, SpacePresetDto>(
        r#"
        INSERT INTO buyer_space_presets (id, user_id, label, width_cm, depth_cm, height_cm, notes)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, label, width_cm, depth_cm, height_cm, notes, created_at
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(auth.user_id)
    .bind(label.chars().take(80).collect::<String>())
    .bind(payload.width_cm)
    .bind(payload.depth_cm)
    .bind(payload.height_cm)
    .bind(payload.notes.trim().chars().take(200).collect::<String>())
    .fetch_one(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(dto)))
}

pub async fn delete_space_preset(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(preset_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let pool = state
        .db
        .as_ref()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    sqlx::query("DELETE FROM buyer_space_presets WHERE id = $1 AND user_id = $2")
        .bind(preset_id)
        .bind(auth.user_id)
        .execute(pool)
        .await?;

    Ok(StatusCode::NO_CONTENT)
}
