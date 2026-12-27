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
async fn batch24_polls_also_viewed_staff_transfer_pickup_heatmap_and_traffic() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let seller_email = format!("b24-seller-{suffix}@example.com");
    let buyer1_email = format!("b24-b1-{suffix}@example.com");
    let buyer2_email = format!("b24-b2-{suffix}@example.com");

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": seller_email,
            "password": "Password123!",
            "display_name": "B24 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, b1_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": buyer1_email,
            "password": "Password123!",
            "display_name": "B24 Buyer 1",
            "role": "buyer"
        })),
    )
    .await;
    let b1_tok = b1_auth["access_token"].as_str().unwrap().to_string();
    let b1_id = Uuid::parse_str(b1_auth["user"]["id"].as_str().unwrap()).unwrap();

    let (_, b2_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": buyer2_email,
            "password": "Password123!",
            "display_name": "B24 Buyer 2",
            "role": "buyer"
        })),
    )
    .await;
    let b2_tok = b2_auth["access_token"].as_str().unwrap().to_string();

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
            "name": format!("B24 Shop {suffix}"),
            "slug": format!("b24-shop-{suffix}"),
            "description": "Batch 24 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, p1) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B24 Headphones {suffix}"),
            "slug": format!("b24-hp-{suffix}"),
            "price_cents": 290000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let p1_id = p1["id"].as_str().unwrap().to_string();

    let (_, p2) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B24 DAC Amp {suffix}"),
            "slug": format!("b24-dac-{suffix}"),
            "price_cents": 190000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let p2_id = p2["id"].as_str().unwrap().to_string();

    // 1. Flash Poll Create & Idempotent Vote
    let (st, poll) = send_json(
        &app,
        Method::POST,
        "/api/v1/polls",
        Some(&seller_tok),
        Some(json!({ "question": "Next 30% off Flash Sale?", "product_id": p1_id })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let poll_id = poll["id"].as_str().unwrap().to_string();

    let (st, voted1) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/polls/{poll_id}/vote"),
        Some(&b1_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(voted1["votes_count"].as_i64(), Some(1));

    // Duplicate vote stays 1
    let (st, voted_dup) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/polls/{poll_id}/vote"),
        Some(&b1_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(voted_dup["votes_count"].as_i64(), Some(1));

    // 2. Customers Also Viewed Co-Occurrence
    let _ = send_json(&app, Method::POST, &format!("/api/v1/products/{p1_id}/view"), Some(&b1_tok), None).await;
    let _ = send_json(&app, Method::POST, &format!("/api/v1/products/{p2_id}/view"), Some(&b1_tok), None).await;

    let (st, also) = send_json(&app, Method::GET, &format!("/api/v1/products/{p1_id}/also-viewed"), None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(also.as_array().unwrap().iter().any(|i| i["id"].as_str() == Some(p2_id.as_str())));

    // 3. Shop Staff Management
    let (st, staff) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/staff",
        Some(&seller_tok),
        Some(json!({ "shop_id": shop_id, "email": buyer2_email, "staff_role": "fulfillment" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let staff_id = staff["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/staff/{staff_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Deadlock-Free P2P Wallet Transfer
    sqlx::query(
        "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 50000, 0) ON CONFLICT (user_id) DO UPDATE SET balance_cents = 50000",
    )
    .bind(b1_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, xfer) = send_json(
        &app,
        Method::POST,
        "/api/v1/wallet/transfer",
        Some(&b1_tok),
        Some(json!({ "recipient_email": buyer2_email, "amount_cents": 15000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(xfer["sender_new_balance_cents"].as_i64(), Some(35000));

    let (st, b2_wallet) = send_json(&app, Method::GET, "/api/v1/wallet", Some(&b2_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(b2_wallet["balance_cents"].as_i64(), Some(15000));

    // 5. Click & Collect Pickup Points
    let (st, pp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shops/{shop_id}/pickup-points"),
        Some(&seller_tok),
        Some(json!({ "branch_name": "Siam Flagship", "address": "Rama 1 Rd, Bangkok" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(pp["branch_name"].as_str(), Some("Siam Flagship"));

    // 6. Hourly Heatmap & Traffic Summary
    let (st, hm) = send_json(&app, Method::GET, "/api/v1/seller/analytics/hourly-heatmap", Some(&seller_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(hm.is_array());

    let (st, traffic) = send_json(&app, Method::GET, "/api/v1/admin/system/traffic-summary", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(traffic["avg_latency_ms"].as_f64().is_some());
}
