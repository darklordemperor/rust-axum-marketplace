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
async fn batch25_vouchers_cat_subs_auto_reply_withdrawals_trust_growth_and_audit() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b25-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B25 Seller",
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
            "email": format!("b25-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B25 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    // 1. Free Shipping Vouchers & Atomic Claim (1 per user)
    let (st, vouchers) = send_json(&app, Method::GET, "/api/v1/shipping-vouchers", None, None).await;
    assert_eq!(st, StatusCode::OK);
    let v_id = vouchers.as_array().unwrap()[0]["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shipping-vouchers/{v_id}/claim"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Duplicate claim rejected with 409
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shipping-vouchers/{v_id}/claim"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // 2. Category Subscriptions
    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/categories/{cat_id}/subscribe"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, subs) = send_json(&app, Method::GET, "/api/v1/categories/subscribed", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(subs.as_array().unwrap().len(), 1);

    // 3. Shop Auto-Reply & Trust Score
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B25 Shop {suffix}"),
            "slug": format!("b25-shop-{suffix}"),
            "description": "Batch 25 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (st, ar) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/seller/shop/auto-reply",
        Some(&seller_tok),
        Some(json!({ "shop_id": shop_id, "auto_reply_message": "Thanks for messaging us! We reply within 1h." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(ar["auto_reply_message"].as_str().is_some());

    let (st, trust) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/trust-score"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(trust["trust_score"].as_i64().unwrap_or(0) >= 60);

    // 4. Wallet Withdrawal Request & Admin Reject (auto-refunds wallet)
    sqlx::query(
        "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 50000, 0) ON CONFLICT (user_id) DO UPDATE SET balance_cents = 50000",
    )
    .bind(buyer_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, wd) = send_json(
        &app,
        Method::POST,
        "/api/v1/wallet/withdrawals",
        Some(&buyer_tok),
        Some(json!({ "amount_cents": 20000, "bank_account": "KBank 012-3-45678-9" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let wd_id = wd["id"].as_str().unwrap().to_string();

    let (st, rej) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/withdrawals/{wd_id}"),
        Some(&admin_tok),
        Some(json!({ "status": "rejected", "admin_note": "Account mismatch" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rej["status"].as_str(), Some("rejected"));

    // Balance restored to 50,000
    let (st, wal) = send_json(&app, Method::GET, "/api/v1/wallet", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(wal["balance_cents"].as_i64(), Some(50000));

    // 5. User Growth Analytics & API Keys Audit
    let (st, growth) = send_json(&app, Method::GET, "/api/v1/admin/analytics/user-growth", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!growth.as_array().unwrap().is_empty());

    let (st, audit) = send_json(&app, Method::GET, "/api/v1/admin/security/api-keys-audit", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(audit["active_keys"].is_i64());
}
