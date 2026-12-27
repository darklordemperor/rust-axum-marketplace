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
async fn batch27_size_guide_pod_feed_shop_reviews_todo_cat_perf_and_dlp() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b27-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B27 Seller",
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
            "email": format!("b27-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B27 Buyer",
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
            "name": format!("B27 Shop {suffix}"),
            "slug": format!("b27-shop-{suffix}"),
            "description": "Batch 27 shop"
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
            "title": format!("B27 Desk Mat {suffix}"),
            "slug": format!("b27-mat-{suffix}"),
            "price_cents": 89000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Product Size Guide
    let (st, sg) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/size-guide"),
        Some(&seller_tok),
        Some(json!({
            "unit": "cm",
            "rows_json": [{ "size": "XL", "width": "90", "depth": "40" }],
            "notes": "4mm thick stitched edge"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sg["unit"].as_str(), Some("cm"));

    // 2. Shop Review blocked before purchase
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shops/{shop_id}/reviews"),
        Some(&buyer_tok),
        Some(json!({ "shipping_rating": 5, "service_rating": 5, "accuracy_rating": 5, "comment": "Unverified" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // 3. Checkout -> Proof of Delivery -> Verified Shop Review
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

    let (st, deliv) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/orders/{order_id}/deliver"),
        Some(&seller_tok),
        Some(json!({ "delivery_photo_url": "https://cdn.example.com/pod.jpg" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(deliv["status"].as_str(), Some("delivered"));

    let (st, srev) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shops/{shop_id}/reviews"),
        Some(&buyer_tok),
        Some(json!({ "shipping_rating": 5, "service_rating": 5, "accuracy_rating": 4, "comment": "Fast delivery!" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(srev["shipping_rating"].as_i64(), Some(5));

    // 4. Shop Feed & Following Feed
    let _ = send_json(&app, Method::POST, &format!("/api/v1/shops/{shop_id}/follow"), Some(&buyer_tok), None).await;
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shops/{shop_id}/posts"),
        Some(&seller_tok),
        Some(json!({ "title": "New Batch Drop!", "body": "Fresh desk mats just landed." })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, feed) = send_json(&app, Method::GET, "/api/v1/feed", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!feed.as_array().unwrap().is_empty());

    // 5. Seller To-Do Summary, Category Performance & DLP Export Logs
    let (st, todo) = send_json(&app, Method::GET, "/api/v1/seller/todo-summary", Some(&seller_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(todo["to_ship_orders"].is_i64());

    let (st, cat_perf) = send_json(&app, Method::GET, "/api/v1/admin/analytics/category-performance", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!cat_perf.as_array().unwrap().is_empty());

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/security/export-logs",
        Some(&admin_tok),
        Some(json!({ "export_kind": "orders_csv", "row_count": 42 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, logs) = send_json(&app, Method::GET, "/api/v1/admin/security/export-logs", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!logs.as_array().unwrap().is_empty());
}
