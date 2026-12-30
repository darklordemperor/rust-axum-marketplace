//! Shared role & resource-ownership authorization guards.
//!
//! Centralizes repeated SQL ownership checks (`shops`, `products`, `orders`)
//! so handlers stay concise and authorization rules cannot drift across modules.

use sqlx::PgPool;
use uuid::Uuid;

use crate::{auth::AuthUser, error::AppError};

/// Ensures the authenticated user has the `admin` role.
pub fn require_admin(auth: &AuthUser) -> Result<(), AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(())
}

/// Ensures the authenticated seller owns `shop_id` (or is an `admin`).
pub async fn assert_shop_owner(
    pool: &PgPool,
    shop_id: Uuid,
    auth: &AuthUser,
) -> Result<(), AppError> {
    auth.require_seller_or_admin()?;
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT owner_id FROM shops WHERE id = $1")
        .bind(shop_id)
        .fetch_optional(pool)
        .await?;
    let owner_id = owner.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;
    if owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden("you do not own this shop".to_string()));
    }
    Ok(())
}

/// Ensures the authenticated seller owns the shop that owns `product_id` (or is an `admin`).
pub async fn assert_product_owner(
    pool: &PgPool,
    product_id: Uuid,
    auth: &AuthUser,
) -> Result<(), AppError> {
    auth.require_seller_or_admin()?;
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
    Ok(())
}

/// Ensures the authenticated seller owns the shop associated with `order_id` (or is an `admin`).
pub async fn assert_order_shop_owner(
    pool: &PgPool,
    order_id: Uuid,
    auth: &AuthUser,
) -> Result<(), AppError> {
    auth.require_seller_or_admin()?;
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
    Ok(())
}

/// Ensures the caller is the buyer, the shop owner, or an `admin` for `order_id`.
pub async fn assert_order_participant(
    pool: &PgPool,
    order_id: Uuid,
    auth: &AuthUser,
) -> Result<(Uuid, Uuid), AppError> {
    let access: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT o.buyer_id, s.owner_id FROM orders o JOIN shops s ON s.id = o.shop_id WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let (buyer_id, shop_owner_id) =
        access.ok_or_else(|| AppError::NotFound("order not found".to_string()))?;
    if buyer_id != auth.user_id && shop_owner_id != auth.user_id && auth.role != "admin" {
        return Err(AppError::Forbidden(
            "not authorized to access this order".to_string(),
        ));
    }
    Ok((buyer_id, shop_owner_id))
}
