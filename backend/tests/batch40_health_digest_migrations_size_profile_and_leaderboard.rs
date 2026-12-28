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
async fn batch40_health_digest_migrations_size_profile_summary_return_addr_policy_and_leaderboard() {
    let (app, _pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b40@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. Unified SRE Health Digest & 2. Migration History & 3. Rate-Limit Policy
    let (st, digest) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/health-digest",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "health digest: {digest}");
    assert_eq!(digest["status"], "healthy");

    let (st, migs) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/migration-history",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "migration history: {migs}");
    assert!(!migs.as_array().unwrap().is_empty());

    let (st, policy) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/rate-limit-policy",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "rate limit policy: {policy}");
    assert_eq!(policy["slow_budget_ms"], 200);

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b40-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B40 Seller",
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
            "email": format!("b40-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B40 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    // 4. Saved Buyer Size Profile (PUT -> GET -> DELETE)
    let (st, sp) = send_json(
        &app,
        Method::PUT,
        "/api/v1/auth/me/size-profile",
        Some(&buyer_tok),
        Some(json!({
            "height_cm": 175,
            "weight_kg": 68,
            "shirt_size": "M",
            "shoe_size_eu": "42"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "size profile put: {sp}");
    assert_eq!(sp["shirt_size"], "M");

    let (st, sp_get) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/me/size-profile",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sp_get["shoe_size_eu"], "42");

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        "/api/v1/auth/me/size-profile",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 5. Buyer Lifetime Summary Stats
    let (st, stats) = send_json(
        &app,
        Method::GET,
        "/api/v1/orders/summary-stats",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "buyer summary stats: {stats}");
    assert!(stats["total_orders"].as_i64().is_some());

    // 6. Seller Dedicated Return Warehouse Address
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B40 Shop {suffix}"),
            "slug": format!("b40-shop-{suffix}"),
            "description": "Batch 40 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (st, ret_addr) = send_json(
        &app,
        Method::PUT,
        "/api/v1/seller/shop/return-address",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "return_address_line": "88/9 Bangna Logistics Park, Bangkok 10260",
            "return_contact_phone": "02-555-0199"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "return address: {ret_addr}");
    assert_eq!(ret_addr["return_contact_phone"], "02-555-0199");

    // 7. Top 10 Shops 30d GMV Leaderboard
    let (st, lb) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/top-shops-gmv",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "top shops gmv: {lb}");
    assert!(lb.is_array());
}
