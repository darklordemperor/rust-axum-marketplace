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
async fn batch35_latency_tx_po_wishlist_announcements_hygiene_and_demand() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b35@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // Register seller & buyer (also populates latency histogram)
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b35-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B35 Seller",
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
            "email": format!("b35-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B35 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    // 1. Latency Percentiles
    let (st, lat) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/latency-percentiles",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "latency percentiles: {lat}");
    assert!(lat["sample_count"].as_u64().unwrap() >= 2);
    assert!(lat["p95_ms"].as_f64().is_some());

    // 2. PG Tx & Deadlock Stats
    let (st, tx_st) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/tx-stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "tx stats: {tx_st}");
    assert!(tx_st["xact_commit"].as_i64().is_some());
    assert!(tx_st["deadlocks"].as_i64().is_some());

    // 3. Account Hygiene Audit
    let (st, hygiene) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/account-hygiene",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "account hygiene: {hygiene}");
    assert!(hygiene["total_users"].as_i64().unwrap() >= 2);

    // Create shop & product
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B35 Shop {suffix}"),
            "slug": format!("b35-shop-{suffix}"),
            "description": "Batch 35 shop"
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
            "title": format!("B35 Wishlist Star {suffix}"),
            "slug": format!("b35-star-{suffix}"),
            "description": "Wishlist demand item",
            "price_cents": 55000,
            "currency": "THB",
            "stock": 8
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 4. Wishlist add -> Wishlist demand ranking -> Bulk Move-to-Cart
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/wishlist/{prod_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert!(st.is_success(), "add wishlist failed: {st}");

    let (st, demand) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/wishlist-demand",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "wishlist demand: {demand}");
    assert!(
        demand
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["product_id"] == prod_id && d["wishlist_count"] == 1)
    );

    let (st, moved) = send_json(
        &app,
        Method::POST,
        "/api/v1/wishlist/add-all-to-cart",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "move wishlist to cart: {moved}");
    assert_eq!(moved["added_count"], 1);

    // 5. Shop Announcements (create -> list -> delete)
    let (st, ann) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/announcements",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": "New Year Dispatch Schedule",
            "body": "Orders placed before 14:00 ship same day.",
            "is_pinned": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create announcement: {ann}");
    let ann_id = ann["id"].as_str().unwrap().to_string();

    let (st, ann_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/announcements"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(ann_list.as_array().unwrap().iter().any(|a| a["id"] == ann_id));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/announcements/{ann_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 6. Order PO Reference Number
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 55000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b35-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 55000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, po_res) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/po-number"),
        Some(&buyer_tok),
        Some(json!({ "po_number": "PO-2026-00981" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "update po: {po_res}");
    assert_eq!(po_res["po_number"], "PO-2026-00981");
}
