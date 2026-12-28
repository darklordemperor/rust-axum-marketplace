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
async fn batch39_reset_stats_long_queries_notes_invoice_copy_restock_eta_roles_and_dow() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b39@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b39-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B39 Seller",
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
            "email": format!("b39-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B39 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    // 1. Reset Route Stats & 2. Long Queries Monitor
    let (st, reset_res) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/infra/reset-route-stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "reset route stats: {reset_res}");
    assert!(reset_res["cleared_routes"].as_u64().unwrap() >= 1);

    let (st, long_q) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/long-queries",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "long queries: {long_q}");
    assert!(long_q.is_array());

    // Create shop & product
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B39 Shop {suffix}"),
            "slug": format!("b39-shop-{suffix}"),
            "description": "Batch 39 shop"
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
            "title": format!("B39 Desk Lamp {suffix}"),
            "slug": format!("b39-lamp-{suffix}"),
            "description": "LED desk lamp",
            "price_cents": 69000,
            "currency": "THB",
            "stock": 0
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 3. Private Buyer Product Notes (POST -> GET -> DELETE)
    let (st, note) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/notes"),
        Some(&buyer_tok),
        Some(json!({ "note": "Fits 120cm oak desk nicely." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "upsert note: {note}");
    assert_eq!(note["note"], "Fits 120cm oak desk nicely.");

    let (st, note_get) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/notes"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(note_get["note"], "Fits 120cm oak desk nicely.");

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/products/{prod_id}/notes"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Seller Restock ETA Date (PUT -> GET)
    let (st, eta) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/restock-eta"),
        Some(&seller_tok),
        Some(json!({ "restock_eta_date": "2027-02-15" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "restock eta: {eta}");
    assert_eq!(eta["restock_eta_date"], "2027-02-15");

    let (st, eta_get) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/restock-eta"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(eta_get["restock_eta_date"], "2027-02-15");

    // 5. Request Official Tax Invoice Copy
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 69000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b39-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 69000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, inv_req) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/request-invoice-copy"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "invoice copy: {inv_req}");
    assert_eq!(inv_req["requested"], true);

    // 6. Role Distribution & 7. Day-of-Week Sales Analytics
    let (st, roles) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/role-distribution",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "role dist: {roles}");
    assert!(roles["roles"].is_array());

    let (st, dow) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/day-of-week",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "day of week: {dow}");
    assert!(dow.is_array());
}
