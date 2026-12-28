use std::sync::Arc;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use marketplace_api::{
    auth::create_access_token,
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

async fn test_app_with_db() -> (axum::Router, sqlx::PgPool, AppConfig) {
    let _ = dotenvy::from_filename(".env");
    let config = AppConfig::from_env();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
        .expect("connect test postgres");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");

    let state = AppState {
        db: Some(pool.clone()),
        redis: None,
        kafka: None,
        storage: ObjectStorage::new(config.s3_endpoint.clone(), config.s3_bucket.clone()),
        mailer: Mailer::new(
            config.smtp_host.clone(),
            config.smtp_port,
            config.smtp_from.clone(),
        ),
        chat_hub: ChatHub::default(),
        notification_hub: NotificationHub::default(),
        config: config.clone(),
        metrics: Arc::new(RuntimeMetrics::new()),
    };
    (build_router(state), pool, config)
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json_val)
}

#[tokio::test]
async fn batch36_pool_index_availability_courier_brand_incidents_and_stockout() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b36@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. Pool Health & 2. PG Index Coverage
    let (st, pool_h) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/pool-health",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "pool health: {pool_h}");
    assert_eq!(pool_h["db_connected"], true);

    let (st, idx_cov) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/index-coverage",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "index coverage: {idx_cov}");
    assert!(idx_cov.is_array());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b36-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B36 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, buyer_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b36-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B36 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    // Create shop & product
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B36 Shop {suffix}"),
            "slug": format!("b36-shop-{suffix}"),
            "description": "Batch 36 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();
    let shop_uuid = Uuid::parse_str(&shop_id).unwrap();

    // 3. Shop Brand Profile (PATCH -> GET)
    let (st, bp_set) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/seller/shop/brand-profile",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "tagline": "Crafted in Bangkok since 2022",
            "line_oa_handle": "@b36official",
            "instagram_handle": "b36.craft"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "brand profile set: {bp_set}");
    assert_eq!(bp_set["line_oa_handle"], "@b36official");

    let (st, bp_get) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/brand-profile"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bp_get["tagline"], "Crafted in Bangkok since 2022");

    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (_, prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B36 Ready Gear {suffix}"),
            "slug": format!("b36-gear-{suffix}"),
            "description": "Ready to ship",
            "price_cents": 39000,
            "currency": "THB",
            "stock": 14
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 4. Product Availability & Dispatch ETA
    let (st, avail) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/availability"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "availability: {avail}");
    assert_eq!(avail["in_stock"], true);
    assert_eq!(avail["estimated_dispatch_days"], 1);

    // 5. Order Preferred Courier
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 39000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b36-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 39000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, courier_res) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/courier-pref"),
        Some(&buyer_tok),
        Some(json!({ "preferred_courier": "kerry" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "courier pref: {courier_res}");
    assert_eq!(courier_res["preferred_courier"], "kerry");

    // 6. SecOps Incidents Digest & 7. Category Stock-Out Risk
    let (st, inc) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/incidents",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "security incidents: {inc}");
    assert!(inc["suspended_users_count"].as_i64().is_some());

    let (st, risk) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/stockout-risk",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "stockout risk: {risk}");
    assert!(risk.is_array());
}
