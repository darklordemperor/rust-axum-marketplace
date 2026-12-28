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

async fn test_app_with_db() -> (axum::Router, sqlx::PgPool, AppConfig, Arc<RuntimeMetrics>) {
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

    let metrics = Arc::new(RuntimeMetrics::new());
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
        metrics: metrics.clone(),
    };
    (build_router(state), pool, config, metrics)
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
async fn batch30_slow_endpoints_cache_efficiency_qa_restock_low_stock_and_repeat_buyers() {
    let (app, pool, config, metrics) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b30@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. Slow-endpoint tracker report
    metrics.record_slow_endpoint("GET", "/api/v1/products", 200, 315);
    let (st, slow_rep) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/slow-endpoints",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "slow endpoints: {slow_rep}");
    assert_eq!(slow_rep["budget_ms"], 200);
    assert!(
        slow_rep["recent"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["path"] == "/api/v1/products" && s["elapsed_ms"] == 315)
    );

    // 2. PG Cache Efficiency & Seq-Scan Audit
    let (st, cache_eff) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/cache-efficiency",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "cache efficiency: {cache_eff}");
    assert!(cache_eff["table_cache_hit_pct"].as_f64().is_some());
    assert!(cache_eff["index_cache_hit_pct"].as_f64().is_some());
    assert!(cache_eff["top_seq_scan_tables"].is_array());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b30-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B30 Seller",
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
            "email": format!("b30-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B30 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B30 Shop {suffix}"),
            "slug": format!("b30-shop-{suffix}"),
            "description": "Batch 30 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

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
            "title": format!("B30 Low Stock Gadget {suffix}"),
            "slug": format!("b30-gadget-{suffix}"),
            "description": "Batch 30 test product",
            "price_cents": 89000,
            "currency": "THB",
            "stock": 4
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 3. Product Q&A ask -> answer -> list -> delete
    let (st, q_created) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/questions"),
        Some(&buyer_tok),
        Some(json!({ "question": "Does this include a USB-C cable?" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "ask question: {q_created}");
    let q_id = q_created["id"].as_str().unwrap().to_string();

    let (st, q_ans) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/questions/{q_id}/answer"),
        Some(&seller_tok),
        Some(json!({ "answer": "Yes, braided 1.5m USB-C cable included." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "answer question: {q_ans}");
    assert_eq!(q_ans["answer"], "Yes, braided 1.5m USB-C cable included.");

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/products/{prod_id}/questions/{q_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Back-in-Stock Restock Alert subscribe -> status -> unsubscribe -> status
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/notify-stock"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, rs_on) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/notify-stock"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "restock status on: {rs_on}");
    assert_eq!(rs_on["subscribed"], true);
    assert!(rs_on["subscriber_count"].as_i64().unwrap() >= 1);

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/products/{prod_id}/notify-stock"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, rs_off) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/notify-stock"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rs_off["subscribed"], false);

    // 5. Custom Low-Stock Threshold & Seller Low-Stock Alerts
    let (st, thresh) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{prod_id}/threshold"),
        Some(&seller_tok),
        Some(json!({ "min_stock_threshold": 15 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "update threshold: {thresh}");
    assert_eq!(thresh["min_stock_threshold"], 15);

    let (st, low_stock) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/inventory/low-stock",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "low stock: {low_stock}");
    assert!(
        low_stock
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["product_id"] == prod_id && p["min_stock_threshold"] == 15)
    );

    // 6. Repeat Purchase & Buyer Retention Analytics
    let (st, repeat) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/repeat-buyers",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "repeat buyers: {repeat}");
    assert!(repeat["total_buyers"].as_i64().is_some());
    assert!(repeat["repeat_buyer_rate_pct"].as_f64().is_some());
    assert!(repeat["repeat_revenue_share_pct"].as_f64().is_some());
    assert!(repeat["avg_days_between_orders"].as_f64().is_some());
}
