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
async fn batch22_rfq_preorder_price_history_points_canned_tax_broadcast_and_runtime() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b22-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B22 Seller",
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
            "email": format!("b22-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B22 Buyer",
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

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B22 Shop {suffix}"),
            "slug": format!("b22-shop-{suffix}"),
            "description": "Batch 22 shop"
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
            "title": format!("B22 Desk Chair {suffix}"),
            "slug": format!("b22-chair-{suffix}"),
            "price_cents": 890000,
            "currency": "THB",
            "stock": 20
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Pre-Order toggle & filter
    let (st, pre) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{prod_id}/preorder"),
        Some(&seller_tok),
        Some(json!({ "is_preorder": true, "preorder_release_at": "2027-01-15T00:00:00Z" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pre["is_preorder"].as_bool(), Some(true));

    let (st, pre_list) = send_json(&app, Method::GET, "/api/v1/products?preorder=true", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(pre_list["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"].as_str() == Some(prod_id.as_str())));

    // 2. Price History recorded on price change
    let (st, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/products/{prod_id}"),
        Some(&seller_tok),
        Some(json!({ "price_cents": 790000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, ph) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/price-history"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ph.as_array().unwrap()[0]["old_price_cents"].as_i64(), Some(890000));
    assert_eq!(ph.as_array().unwrap()[0]["new_price_cents"].as_i64(), Some(790000));

    // 3. B2B RFQ Quote
    let (st, rfq) = send_json(
        &app,
        Method::POST,
        "/api/v1/rfq",
        Some(&buyer_tok),
        Some(json!({
            "product_id": prod_id,
            "requested_qty": 25,
            "target_unit_price_cents": 650000,
            "note": "Office expansion order"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rfq_id = rfq["id"].as_str().unwrap().to_string();

    let (st, quoted) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/rfq/{rfq_id}"),
        Some(&seller_tok),
        Some(json!({ "status": "quoted", "quoted_unit_price_cents": 680000 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(quoted["status"].as_str(), Some("quoted"));

    // 4. Loyalty Points Redemption (200 pts -> +2,000 cents / 20 THB)
    sqlx::query(
        "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 0, 250) ON CONFLICT (user_id) DO UPDATE SET points = 250",
    )
    .bind(buyer_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, wallet) = send_json(
        &app,
        Method::POST,
        "/api/v1/wallet/redeem-points",
        Some(&buyer_tok),
        Some(json!({ "points": 200 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(wallet["points"].as_i64(), Some(50));
    assert_eq!(wallet["balance_cents"].as_i64(), Some(2000));

    // 5. Seller Canned Replies CRUD
    let (st, reply) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/canned-replies",
        Some(&seller_tok),
        Some(json!({ "title": "Shipping ETA", "body": "Orders ship within 24 hours!" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let reply_id = reply["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/canned-replies/{reply_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 6. Monthly Tax/VAT Summary, Admin Broadcast & Runtime Info
    let (st, tax) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/tax-summary",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(tax.is_array());

    let (st, bc) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/notifications/broadcast",
        Some(&admin_tok),
        Some(json!({ "target_role": "seller", "title": "System Notice", "body": "New Tax Summary live!" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(bc["recipients_count"].as_u64().unwrap_or(0) >= 1);

    let (st, rt) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/system/runtime",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(rt["crate_version"].as_str().is_some());
}
