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
async fn batch23_warranties_promos_hours_saved_searches_po_consents_roi_and_sizes() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b23-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B23 Seller",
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
            "email": format!("b23-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B23 Buyer",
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
            "name": format!("B23 Shop {suffix}"),
            "slug": format!("b23-shop-{suffix}"),
            "description": "Batch 23 shop"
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
            "title": format!("B23 Synth {suffix}"),
            "slug": format!("b23-synth-{suffix}"),
            "price_cents": 250000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Cart Promo Estimate
    let (st, est) = send_json(
        &app,
        Method::POST,
        "/api/v1/cart/estimate-promo",
        None,
        Some(json!({ "subtotal_cents": 250000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(est["discount_cents"].as_i64().unwrap_or(0) >= 15000);

    // 2. Shop Operating Hours
    let (st, hours) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/shops/{shop_id}/hours"),
        Some(&seller_tok),
        Some(json!({
            "hours": [
                { "day_of_week": 1, "open_time": "09:00", "close_time": "18:00", "is_closed": false },
                { "day_of_week": 0, "open_time": "00:00", "close_time": "00:00", "is_closed": true }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hours.as_array().unwrap().len(), 2);

    // 3. Saved Searches CRUD
    let (st, ss) = send_json(
        &app,
        Method::POST,
        "/api/v1/saved-searches",
        Some(&buyer_tok),
        Some(json!({ "label": "Budget Synths", "query_text": "synth", "max_price_cents": 300000 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ss_id = ss["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/saved-searches/{ss_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Supplier Purchase Order & Receive (atomic stock +25)
    let (st, po) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/purchase-orders",
        Some(&seller_tok),
        Some(json!({
            "product_id": prod_id,
            "supplier_name": "Tokyo Audio Supply",
            "quantity": 25,
            "unit_cost_cents": 120000
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let po_id = po["id"].as_str().unwrap().to_string();

    let (st, recv) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/purchase-orders/{po_id}/receive"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(recv["status"].as_str(), Some("received"));

    let new_stock: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(Uuid::parse_str(&prod_id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(new_stock, 35);

    // 5. Digital Product Warranty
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

    let (st, war) = send_json(
        &app,
        Method::POST,
        "/api/v1/warranties",
        Some(&buyer_tok),
        Some(json!({
            "order_id": order_id,
            "product_id": prod_id,
            "serial_number": format!("SN-B23-{suffix}")
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(
        war["serial_number"].as_str(),
        Some(format!("SN-B23-{suffix}").to_uppercase().as_str())
    );

    // 6. PDPA Consent Ledger, Coupon ROI & DB Table Sizes
    let (st, consent) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/me/consents",
        Some(&buyer_tok),
        Some(json!({ "consent_type": "privacy_policy", "policy_version": "v2.0", "granted": true })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(consent["granted"].as_bool(), Some(true));

    let (st, roi) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/coupon-roi",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(roi.is_array());

    let (st, sizes) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/table-sizes",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!sizes.as_array().unwrap().is_empty());
}
