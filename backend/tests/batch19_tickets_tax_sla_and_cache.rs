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
async fn batch19_tickets_zones_tags_tax_login_history_sla_webhook_health_and_cache() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let seller_email = format!("b19-seller-{suffix}@example.com");
    let buyer_email = format!("b19-buyer-{suffix}@example.com");

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": seller_email,
            "password": "Password123!",
            "display_name": "B19 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": buyer_email,
            "password": "Password123!",
            "display_name": "B19 Buyer",
            "role": "buyer"
        })),
    )
    .await;

    // Login explicitly so login_history gets recorded
    let (st, buyer_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": buyer_email, "password": "Password123!" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let buyer_tok = buyer_login["access_token"].as_str().unwrap().to_string();

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    // 1. Login Audit History
    let (st, hist) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/login-history",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!hist.as_array().unwrap().is_empty());
    assert_eq!(hist.as_array().unwrap()[0]["outcome"].as_str(), Some("success"));

    // 2. Tax Invoice Profile
    let (st, tax) = send_json(
        &app,
        Method::PUT,
        "/api/v1/auth/me/tax-profile",
        Some(&buyer_tok),
        Some(json!({
            "entity_name": "Acme Bangkok Co., Ltd.",
            "tax_id": "0105561234567",
            "branch_code": "00000",
            "billing_address": "99 Sukhumvit Rd, Bangkok 10110"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tax["tax_id"].as_str(), Some("0105561234567"));

    // 3. Support Tickets & Messaging
    let (st, ticket) = send_json(
        &app,
        Method::POST,
        "/api/v1/tickets",
        Some(&buyer_tok),
        Some(json!({
            "subject": "Invoice question",
            "category": "billing",
            "message": "Need VAT invoice copy"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ticket_id = ticket["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tickets/{ticket_id}/messages"),
        Some(&admin_tok),
        Some(json!({ "body": "Sent to your registered email!" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, resolved_ticket) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/tickets/{ticket_id}/status"),
        Some(&admin_tok),
        Some(json!({ "status": "resolved" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(resolved_ticket["status"].as_str(), Some("resolved"));

    // 4. Shipping Zones & Postal Quote
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B19 Shop {suffix}"),
            "slug": format!("b19-shop-{suffix}"),
            "description": "Batch 19 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/shops/{shop_id}/shipping-zones"),
        Some(&seller_tok),
        Some(json!({
            "zone_name": "Bangkok Express",
            "postal_prefix": "10",
            "fee_cents": 3500,
            "eta_days": 1
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, quote) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shipping/quote?shop_id={shop_id}&postal_code=10110"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(quote["matched_zone"].as_str(), Some("Bangkok Express"));
    assert_eq!(quote["fee_cents"].as_i64(), Some(3500));

    // 5. Product Tags & Filter
    let (_, prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B19 Espresso Grinder {suffix}"),
            "slug": format!("b19-grinder-{suffix}"),
            "price_cents": 420000,
            "currency": "THB",
            "stock": 8
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();
    let unique_tag = format!("b19tag{suffix}");

    let (st, _) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/tags"),
        Some(&seller_tok),
        Some(json!({ "tags": [unique_tag, "coffee"] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, tagged_list) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?tag={unique_tag}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tagged_list["items"].as_array().unwrap().len(), 1);

    // 6. Seller Fulfillment SLA, Webhook Health & Admin Cache Ops
    let (st, sla) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/fulfillment-sla",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(sla["on_time_24h_pct"].as_f64().is_some());

    let (st, wh_health) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/webhooks/health",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(wh_health["supported_events"].as_array().unwrap().len() >= 3);

    let (st, cache_stats) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/cache/stats",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cache_stats["hit_ratio_pct"].as_f64().is_some());

    let (st, inv) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/cache/invalidate",
        Some(&admin_tok),
        Some(json!({ "prefix": "catalog:" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(inv["prefix"].as_str(), Some("catalog:"));
}
