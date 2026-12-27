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
async fn batch26_specs_checkin_giftwrap_kyc_webhook_rotate_ratings_and_locks() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b26-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B26 Seller",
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
            "email": format!("b26-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B26 Buyer",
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
            "name": format!("B26 Shop {suffix}"),
            "slug": format!("b26-shop-{suffix}"),
            "description": "Batch 26 shop"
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
            "title": format!("B26 Mechanical Keyboard {suffix}"),
            "slug": format!("b26-kb-{suffix}"),
            "price_cents": 320000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Structured Product Specifications (No price discount outside coupon/flash sale)
    let (st, specs) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/specs"),
        Some(&seller_tok),
        Some(json!({
            "specs": [
                { "spec_key": "Switch", "spec_value": "Gateron Brown" },
                { "spec_key": "Connectivity", "spec_value": "USB-C / Bluetooth 5.1" }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(specs.as_array().unwrap().len(), 2);

    // 2. Daily Check-In Streak (idempotent same day)
    let (st, ci1) = send_json(&app, Method::POST, "/api/v1/wallet/checkin", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ci1["checked_in_today"].as_bool(), Some(true));
    assert_eq!(ci1["points_awarded_today"].as_i64(), Some(10));

    let (st, ci2) = send_json(&app, Method::POST, "/api/v1/wallet/checkin", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ci2["streak_days"].as_i64(), Some(1));

    // 3. Checkout with Gift Wrap (+35 THB)
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": prod_id, "quantity": 1 }],
            "gift_wrap": true,
            "buyer_note": "Happy Birthday!"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = Uuid::parse_str(co["orders"][0]["id"].as_str().unwrap()).unwrap();
    let (gw, gw_fee): (bool, i64) =
        sqlx::query_as("SELECT gift_wrap, gift_wrap_fee_cents FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(gw);
    assert_eq!(gw_fee, 3500);

    // 4. Seller KYC Auto-Verify
    let (st, kyc) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/kyc",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "registration_number": "0105569876543",
            "document_url": "https://cdn.example.com/kyc.pdf"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let kyc_id = kyc["id"].as_str().unwrap().to_string();

    let (st, approved) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/kyc/{kyc_id}"),
        Some(&admin_tok),
        Some(json!({ "status": "approved", "reviewer_note": "Verified DBD cert" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(approved["status"].as_str(), Some("approved"));

    let verified: bool = sqlx::query_scalar("SELECT is_verified FROM shops WHERE id = $1")
        .bind(Uuid::parse_str(&shop_id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(verified);

    // 5. Webhook Secret Rotation
    let (st, wh) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/webhooks",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "target_url": "https://example.com/hook",
            "signing_secret": "initial_secret_1234"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let wh_id = wh["id"].as_str().unwrap().to_string();

    let (st, rot) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/webhooks/{wh_id}/rotate-secret"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(rot["new_signing_secret"].as_str().unwrap().starts_with("whsec_"));

    // 6. Rating Distribution & Active DB Queries/Locks
    let (st, rdist) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/rating-distribution",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(rdist["buckets"].is_array());

    let (st, locks) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/active-queries",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(locks["active_queries"].as_i64().unwrap_or(0) >= 1);
}
