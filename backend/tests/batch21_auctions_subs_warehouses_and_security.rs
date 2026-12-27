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
async fn batch21_auctions_subs_warehouses_affiliates_timeline_and_security() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b21-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B21 Seller",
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
            "email": format!("b21-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B21 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B21 Shop {suffix}"),
            "slug": format!("b21-shop-{suffix}"),
            "description": "Batch 21 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B21 Espresso Machine {suffix}"),
            "slug": format!("b21-espresso-{suffix}"),
            "price_cents": 500000,
            "currency": "THB",
            "stock": 12
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Product Auction & Atomic Bidding
    let (st, auction) = send_json(
        &app,
        Method::POST,
        "/api/v1/auctions",
        Some(&seller_tok),
        Some(json!({
            "product_id": prod_id,
            "start_price_cents": 100000,
            "min_increment_cents": 5000,
            "duration_hours": 12
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let auction_id = auction["id"].as_str().unwrap().to_string();

    // Too low bid rejected with 400
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/auctions/{auction_id}/bid"),
        Some(&buyer_tok),
        Some(json!({ "amount_cents": 101000 })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Valid bid accepted
    let (st, bidded) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/auctions/{auction_id}/bid"),
        Some(&buyer_tok),
        Some(json!({ "amount_cents": 110000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bidded["current_price_cents"].as_i64(), Some(110000));

    // 2. Recurring Subscription
    let (st, sub) = send_json(
        &app,
        Method::POST,
        "/api/v1/subscriptions",
        Some(&buyer_tok),
        Some(json!({ "product_id": prod_id, "quantity": 1, "interval_days": 14 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sub_id = sub["id"].as_str().unwrap().to_string();

    let (st, paused) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/subscriptions/{sub_id}"),
        Some(&buyer_tok),
        Some(json!({ "status": "paused" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(paused["status"].as_str(), Some("paused"));

    // 3. Multi-Warehouse Inventory
    let (st, wh) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/warehouses",
        Some(&seller_tok),
        Some(json!({ "shop_id": shop_id, "name": "Bangkok Hub", "region": "Bangkok" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let wh_id = wh["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/warehouses/{wh_id}/stock"),
        Some(&seller_tok),
        Some(json!({ "product_id": prod_id, "quantity": 45 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, wh_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/warehouses",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(wh_list.as_array().unwrap()[0]["total_units"].as_i64(), Some(45));

    // 4. Affiliate Link & Click Tracking
    let (st, aff) = send_json(
        &app,
        Method::POST,
        "/api/v1/affiliates/links",
        Some(&buyer_tok),
        Some(json!({ "product_id": prod_id })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let aff_code = aff["code"].as_str().unwrap().to_string();

    let (st, resolved_aff) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/affiliates/r/{aff_code}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(resolved_aff["clicks"].as_i64(), Some(1));

    // 5. Order Timeline
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({ "items": [{ "product_id": prod_id, "quantity": 1 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();

    let (st, timeline) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{order_id}/timeline"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!timeline.as_array().unwrap().is_empty());

    // 6. Abandoned Carts, Security Summary & PG Vacuum Stats
    let (st, ab) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/abandoned-carts",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(ab["abandoned_carts_count"].is_i64());

    let (st, sec) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(sec["blocked_ips_count"].is_i64());

    let (st, vac) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/vacuum-stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!vac.as_array().unwrap().is_empty());
}
