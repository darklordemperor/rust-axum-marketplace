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
async fn batch31_route_stats_idle_tx_comparisons_slots_holidays_reserved_and_funnel() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b31@example.com",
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
            "email": format!("b31-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B31 Seller",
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
            "email": format!("b31-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B31 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    // 1. Admin Route Stats (already recorded /api/v1/auth/register above)
    let (st, route_stats) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/route-stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "route stats: {route_stats}");
    assert!(
        route_stats
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["route"] == "POST /api/v1/auth/register" && r["requests"].as_u64().unwrap() >= 2)
    );

    // 2. Admin PG idle-in-transaction monitor
    let (st, idle_tx) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/idle-transactions",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "idle tx: {idle_tx}");
    assert!(idle_tx["idle_in_tx_count"].as_i64().is_some());
    assert!(idle_tx["max_idle_secs"].as_f64().is_some());

    // Create shop + 2 products
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B31 Shop {suffix}"),
            "slug": format!("b31-shop-{suffix}"),
            "description": "Batch 31 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (_, p1) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B31 Item A {suffix}"),
            "slug": format!("b31-item-a-{suffix}"),
            "description": "Item A",
            "price_cents": 50000,
            "currency": "THB",
            "stock": 20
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
            "category_id": cat_id,
            "title": format!("B31 Item B {suffix}"),
            "slug": format!("b31-item-b-{suffix}"),
            "description": "Item B",
            "price_cents": 65000,
            "currency": "THB",
            "stock": 15
        })),
    )
    .await;
    let p2_id = p2["id"].as_str().unwrap().to_string();

    // 3. Saved Product Comparisons (create -> list -> delete)
    let (st, cmp) = send_json(
        &app,
        Method::POST,
        "/api/v1/comparisons",
        Some(&buyer_tok),
        Some(json!({
            "name": "Desk Setup Compare",
            "product_ids": [p1_id, p2_id]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create comparison: {cmp}");
    let cmp_id = cmp["id"].as_str().unwrap().to_string();

    let (st, cmp_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/comparisons",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cmp_list.as_array().unwrap().iter().any(|c| c["id"] == cmp_id));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/comparisons/{cmp_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Shop Holidays (create -> list -> delete)
    let (st, hol) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/holidays",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "holiday_date": "2027-04-13",
            "label": "Songkran Festival"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create holiday: {hol}");
    let hol_id = hol["id"].as_str().unwrap().to_string();

    let (st, hol_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/holidays"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(hol_list.as_array().unwrap().iter().any(|h| h["label"] == "Songkran Festival"));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/holidays/{hol_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 5. Order Delivery Time-Slot + Reserved Stock Audit
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    let shop_uuid = Uuid::parse_str(&shop_id).unwrap();
    let p1_uuid = Uuid::parse_str(&p1_id).unwrap();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 100000, 'THB', 'pending')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b31-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 100000, 'THB', 'pending_payment')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO order_items (id, order_id, product_id, product_title_snapshot, unit_price_cents, quantity) VALUES ($1, $2, $3, 'Item A', 50000, 2)",
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(p1_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, slot_res) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/delivery-slot"),
        Some(&buyer_tok),
        Some(json!({ "delivery_slot": "evening" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "delivery slot: {slot_res}");
    assert_eq!(slot_res["delivery_slot"], "evening");

    let (st, reserved) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/inventory/reserved-stock",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "reserved stock: {reserved}");
    assert!(
        reserved
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["product_id"] == p1_id && r["reserved_stock"] == 2)
    );

    // 6. Seller Conversion Funnel (30d)
    let (st, funnel) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/conversion-funnel",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "conversion funnel: {funnel}");
    assert!(funnel["product_views_30d"].as_i64().is_some());
    assert!(funnel["view_to_order_pct"].as_f64().is_some());
}
