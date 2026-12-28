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
async fn batch32_outbox_health_wal_warranty_claims_gift_msg_archive_revoke_and_quality() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b32@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. Outbox Health & 2. PG WAL Stats
    let (st, outbox) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/outbox-health",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "outbox health: {outbox}");
    assert!(outbox["pending_count"].as_i64().is_some());
    assert!(outbox["oldest_pending_age_secs"].as_f64().is_some());

    let (st, wal) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/wal-stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "wal stats: {wal}");
    assert!(!wal["current_wal_lsn"].as_str().unwrap_or("").is_empty());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b32-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B32 Seller",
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
            "email": format!("b32-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B32 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id_str = buyer_auth["user"]["id"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(&buyer_id_str).unwrap();

    // Create shop & product
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B32 Shop {suffix}"),
            "slug": format!("b32-shop-{suffix}"),
            "description": "Batch 32 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();
    let shop_uuid = Uuid::parse_str(&shop_id).unwrap();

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
            "title": format!("B32 Archive Item {suffix}"),
            "slug": format!("b32-archive-{suffix}"),
            "description": "Archive test",
            "price_cents": 120000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();

    // 3. Product Archive -> List Archived -> Restore
    let (st, archived) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{prod_id}/archive"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "archive product: {archived}");

    let (st, archived_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/products/archived",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        archived_list
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == prod_id)
    );

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{prod_id}/restore"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Order Gift Message + 5. Warranty Claim Workflow
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 120000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b32-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 120000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, gift_res) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/gift-message"),
        Some(&buyer_tok),
        Some(json!({ "gift_message": "Happy Birthday! Enjoy your new gear." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "gift message: {gift_res}");
    assert_eq!(gift_res["gift_message"], "Happy Birthday! Enjoy your new gear.");

    let warranty_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO product_warranties (id, user_id, order_id, product_id, serial_number, expires_at) VALUES ($1, $2, $3, $4, $5, NOW() + INTERVAL '365 days')",
    )
    .bind(warranty_id)
    .bind(buyer_id)
    .bind(order_id)
    .bind(prod_uuid)
    .bind(format!("SN-B32-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();

    let (st, claim) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/claims"),
        Some(&buyer_tok),
        Some(json!({ "issue_description": "LED indicator flickers intermittently." })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create warranty claim: {claim}");
    let claim_id = claim["id"].as_str().unwrap().to_string();

    let (st, resolved) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/warranty-claims/{claim_id}"),
        Some(&seller_tok),
        Some(json!({ "status": "replaced", "resolution_note": "Dispatched replacement unit." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "resolve warranty claim: {resolved}");
    assert_eq!(resolved["status"], "replaced");

    // 6. Admin Force-Revoke User Sessions
    let (st, revoked) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/admin/users/{buyer_id_str}/revoke-sessions"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "revoke sessions: {revoked}");
    assert!(revoked["revoked_count"].as_u64().is_some());

    // 7. Shop Quality Scorecard
    let (st, quality) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/shop-quality",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "shop quality: {quality}");
    assert!(quality.is_array());
}
