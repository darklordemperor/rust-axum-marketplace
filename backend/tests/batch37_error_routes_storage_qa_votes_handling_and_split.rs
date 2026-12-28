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
async fn batch37_error_routes_storage_qa_votes_handling_care_webhooks_and_split() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b37@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // Trigger one 401 so error-routes has at least one entry
    let _ = send_json(&app, Method::GET, "/api/v1/notifications", None, None).await;

    let (st, err_routes) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/error-routes",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "error routes: {err_routes}");
    assert!(
        err_routes
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["route"] == "GET /api/v1/notifications" && r["errors_4xx"].as_u64().unwrap() >= 1)
    );

    let (st, storage) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/storage-summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "storage summary: {storage}");
    assert!(storage["total_db_mb"].as_f64().unwrap() > 0.0);

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b37-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B37 Seller",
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
            "email": format!("b37-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B37 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B37 Shop {suffix}"),
            "slug": format!("b37-shop-{suffix}"),
            "description": "Batch 37 shop"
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
            "title": format!("B37 Ceramic Mug {suffix}"),
            "slug": format!("b37-mug-{suffix}"),
            "description": "Handmade mug",
            "price_cents": 29000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // Care guide PUT -> GET
    let (st, care) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/care-guide"),
        Some(&seller_tok),
        Some(json!({ "care_instructions": "Hand wash only. Do not microwave." })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "care guide: {care}");
    assert_eq!(care["care_instructions"], "Hand wash only. Do not microwave.");

    let (st, care_get) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/care-guide"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(care_get["care_instructions"], "Hand wash only. Do not microwave.");

    // Q&A Upvote
    let (_, q) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/questions"),
        Some(&buyer_tok),
        Some(json!({ "question": "Is this dishwasher safe?" })),
    )
    .await;
    let qid = q["id"].as_str().unwrap().to_string();
    let (st, up) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/questions/{qid}/upvote"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "qa upvote: {up}");
    assert_eq!(up["upvotes"], 1);

    // Order handling flags
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 29000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b37-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 29000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, hf) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/handling-flags"),
        Some(&buyer_tok),
        Some(json!({ "leave_at_door": true, "call_before_delivery": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "handling flags: {hf}");
    assert_eq!(hf["leave_at_door"], true);

    // Webhooks TLS Audit & Revenue Split
    let (st, wh) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/webhooks-audit",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "webhooks audit: {wh}");
    assert!(wh["total_webhooks"].as_i64().is_some());

    let (st, split) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/revenue-split",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "revenue split: {split}");
    assert!(split["returning_revenue_pct"].as_f64().is_some());
}
