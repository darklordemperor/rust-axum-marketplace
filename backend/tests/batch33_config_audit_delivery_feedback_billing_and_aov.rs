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
async fn batch33_config_analyze_delivery_feedback_billing_faqs_audit_search_and_aov() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b33@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. Safe Config Summary
    let (st, cfg) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/config-summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "config summary: {cfg}");
    assert!(cfg["max_inflight_requests"].as_u64().unwrap() > 0);
    assert!(cfg["request_timeout_secs"].as_u64().unwrap() > 0);

    // 2. PG Analyze Freshness Audit
    let (st, freshness) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/analyze-freshness",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "analyze freshness: {freshness}");
    assert!(freshness.is_array());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b33-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B33 Seller",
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
            "email": format!("b33-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B33 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    // 3. Saved Billing Methods (create -> list -> delete)
    let (st, bm) = send_json(
        &app,
        Method::POST,
        "/api/v1/billing/methods",
        Some(&buyer_tok),
        Some(json!({
            "kind": "card",
            "label": "Personal Visa",
            "masked_last4": "4242",
            "is_default": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create billing: {bm}");
    let bm_id = bm["id"].as_str().unwrap().to_string();
    assert_eq!(bm["masked_last4"], "4242");

    let (st, bm_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/methods",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(bm_list.as_array().unwrap().iter().any(|m| m["id"] == bm_id));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/billing/methods/{bm_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Create shop & FAQ
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B33 Shop {suffix}"),
            "slug": format!("b33-shop-{suffix}"),
            "description": "Batch 33 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();
    let shop_uuid = Uuid::parse_str(&shop_id).unwrap();

    // 4. Shop FAQs (create -> list -> delete)
    let (st, faq) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/faqs",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "question": "Do you issue full tax invoices?",
            "answer": "Yes, please fill in your Tax Invoice Profile before checkout.",
            "position": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create faq: {faq}");
    let faq_id = faq["id"].as_str().unwrap().to_string();

    let (st, faq_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/faqs"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(faq_list.as_array().unwrap().iter().any(|f| f["id"] == faq_id));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/faqs/{faq_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 5. Delivery Feedback & Seller Delivery Rating Summary
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 75000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b33-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 75000, 'THB', 'delivered')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, df) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/delivery-feedback"),
        Some(&buyer_tok),
        Some(json!({ "rating": 5, "comment": "Super fast next-day courier!" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "delivery feedback: {df}");
    assert_eq!(df["rating"], 5);

    let (st, dr) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/delivery-rating",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "delivery rating: {dr}");
    assert_eq!(dr["total_feedback"], 1);
    assert_eq!(dr["average_rating"], 5.0);

    // 6. Audit Log Filtered Search
    let (st, audit_res) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/audit-logs/search?limit=10",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "audit search: {audit_res}");
    assert!(audit_res.is_array());

    // 7. Monthly AOV Trend
    let (st, aov) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/aov-trend",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "aov trend: {aov}");
    assert!(aov.is_array());
}
