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
async fn batch20_banners_vouchers_reports_stock_pdpa_exec_and_deps() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b20-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B20 Seller",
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
            "email": format!("b20-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B20 Buyer",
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

    // 1. Storefront Hero Banners
    let (st, banners) = send_json(&app, Method::GET, "/api/v1/banners", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!banners.as_array().unwrap().is_empty());

    let (st, new_banner) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/banners",
        Some(&admin_tok),
        Some(json!({ "title": format!("Flash Promo {suffix}"), "subtitle": "24h only", "position": 2 })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let banner_id = new_banner["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/admin/banners/{banner_id}"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 2. My Available Vouchers
    let (st, vouchers) = send_json(&app, Method::GET, "/api/v1/coupons/mine", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(vouchers.is_array());

    // 3. Atomic Stock Adjustment & Negative Guard
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B20 Shop {suffix}"),
            "slug": format!("b20-shop-{suffix}"),
            "description": "Batch 20 shop"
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
            "title": format!("B20 Camera {suffix}"),
            "slug": format!("b20-cam-{suffix}"),
            "price_cents": 199000,
            "currency": "THB",
            "stock": 5
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    let (st, adj) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{prod_id}/adjust-stock"),
        Some(&seller_tok),
        Some(json!({ "delta": 10, "reason": "restock" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(adj["new_stock"].as_i64(), Some(15));

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{prod_id}/adjust-stock"),
        Some(&seller_tok),
        Some(json!({ "delta": -999, "reason": "damaged" })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // 4. Content Moderation Report & Resolution
    let (st, report) = send_json(
        &app,
        Method::POST,
        "/api/v1/reports",
        Some(&buyer_tok),
        Some(json!({ "target_type": "product", "target_id": prod_id, "reason": "Misleading specs" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let report_id = report["id"].as_str().unwrap().to_string();

    let (st, resolved) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/reports/{report_id}"),
        Some(&admin_tok),
        Some(json!({ "status": "dismissed", "resolution_note": "Verified accurate" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(resolved["status"].as_str(), Some("dismissed"));

    // 5. Executive Summary & Dependencies Latency Health
    let (st, exec) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/executive-summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(exec["active_products"].as_i64().unwrap_or(0) >= 1);

    let (st, deps) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/system/dependencies",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(deps["postgres_up"].as_bool(), Some(true));

    // 6. PDPA Account Anonymization
    let (st, del) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/me/delete-account",
        Some(&buyer_tok),
        Some(json!({ "password": "Password123!" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(del["status"].as_str(), Some("anonymized_and_deactivated"));
}
