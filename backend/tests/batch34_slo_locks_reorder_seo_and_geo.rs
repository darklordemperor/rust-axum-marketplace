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
async fn batch34_slo_locks_digest_reorder_seo_activity_and_geo() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b34@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. SLO Availability & Error Budget
    let (st, slo) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/slo-status",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "slo status: {slo}");
    assert_eq!(slo["target_availability_pct"], 99.9);
    assert!(slo["error_budget_remaining_pct"].as_f64().is_some());

    // 2. PG Lock Summary
    let (st, locks) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/lock-summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "lock summary: {locks}");
    assert!(locks.is_array());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b34-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B34 Seller",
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
            "email": format!("b34-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B34 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id_str = buyer_auth["user"]["id"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(&buyer_id_str).unwrap();

    // 3. Digest Preferences (PUT -> GET)
    let (st, dp) = send_json(
        &app,
        Method::PUT,
        "/api/v1/auth/me/digest-prefs",
        Some(&buyer_tok),
        Some(json!({
            "weekly_order_summary": true,
            "restock_digest": true,
            "shop_news_digest": true,
            "preferred_hour_utc": 9
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "put digest prefs: {dp}");
    assert_eq!(dp["preferred_hour_utc"], 9);

    let (st, dp_get) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/me/digest-prefs",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dp_get["shop_news_digest"], true);

    // Create shop & product
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B34 Shop {suffix}"),
            "slug": format!("b34-shop-{suffix}"),
            "description": "Batch 34 shop"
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
            "title": format!("B34 SEO Item {suffix}"),
            "slug": format!("b34-seo-{suffix}"),
            "description": "SEO test",
            "price_cents": 45000,
            "currency": "THB",
            "stock": 12
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();
    let prod_uuid = Uuid::parse_str(&prod_id).unwrap();

    // 4. Product SEO Metadata (PATCH -> GET)
    let (st, seo_set) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{prod_id}/seo"),
        Some(&seller_tok),
        Some(json!({
            "seo_title": "Best Desk Gear 2026 | Rust Marketplace",
            "seo_description": "Ergonomic aluminum desk accessories shipped nationwide."
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "update seo: {seo_set}");
    assert_eq!(seo_set["seo_title"], "Best Desk Gear 2026 | Rust Marketplace");

    let (st, seo_get) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/seo"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(seo_get["seo_title"], "Best Desk Gear 2026 | Rust Marketplace");

    // 5. 1-Click Reorder to Cart
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 45000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b34-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 45000, 'THB', 'delivered')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO order_items (id, order_id, product_id, product_title_snapshot, unit_price_cents, quantity) VALUES ($1, $2, $3, 'B34 SEO Item', 45000, 1)",
    )
    .bind(Uuid::now_v7())
    .bind(order_id)
    .bind(prod_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, reorder) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/reorder"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "reorder: {reorder}");
    assert_eq!(reorder["added_count"], 1);
    assert_eq!(reorder["skipped_count"], 0);

    // 6. Admin User Activity Snapshot
    let (st, activity) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/admin/users/{buyer_id_str}/activity"),
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "user activity: {activity}");
    assert_eq!(activity["total_orders"], 1);

    // 7. Geo Sales Analytics
    let (st, geo) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/geo-sales",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "geo sales: {geo}");
    assert!(geo.is_array());
}
