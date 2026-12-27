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
    extra_header: Option<(&str, &str)>,
    body: Option<Value>,
) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    if let Some((k, v)) = extra_header {
        builder = builder.header(k, v);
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
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json_val, headers)
}

#[tokio::test]
async fn batch17_bundles_recent_views_loyalty_ip_rules_cohorts_and_maintenance() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    // Setup seller, buyer, admin
    let (_, seller_auth, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        None,
        Some(json!({
            "email": format!("b17-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B17 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, buyer_auth, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        None,
        Some(json!({
            "email": format!("b17-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B17 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    // Create shop & 2 products
    let (st, shop, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        None,
        Some(json!({
            "name": format!("B17 Shop {suffix}"),
            "slug": format!("b17-shop-{suffix}"),
            "description": "Batch 17 shop"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, p1, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        None,
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B17 Keyboard {suffix}"),
            "slug": format!("b17-kb-{suffix}"),
            "price_cents": 200000,
            "currency": "THB",
            "stock": 15
        })),
    )
    .await;
    let p1_id = p1["id"].as_str().unwrap().to_string();

    let (_, p2, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        None,
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B17 Desk Mat {suffix}"),
            "slug": format!("b17-mat-{suffix}"),
            "price_cents": 50000,
            "currency": "THB",
            "stock": 15
        })),
    )
    .await;
    let p2_id = p2["id"].as_str().unwrap().to_string();

    // 1. Product Bundles CRUD & Add-to-Cart
    let (st, bundle, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/bundles",
        Some(&seller_tok),
        None,
        Some(json!({
            "shop_id": shop_id,
            "title": format!("Desk Combo {suffix}"),
            "description": "Keyboard + Desk Mat",
            "discount_percent": 20,
            "items": [
                { "product_id": p1_id, "quantity": 1 },
                { "product_id": p2_id, "quantity": 1 }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(bundle["original_total_cents"].as_i64(), Some(250000));
    assert_eq!(bundle["bundle_price_cents"].as_i64(), Some(200000));
    let bundle_id = bundle["id"].as_str().unwrap().to_string();

    let (st, added, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/bundles/{bundle_id}/add-to-cart"),
        Some(&buyer_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(added["added_items"].as_u64(), Some(2));

    // 2. Recently Viewed Products
    let (st, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{p1_id}/view"),
        Some(&buyer_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, recent, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/products/recently-viewed",
        Some(&buyer_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(recent.as_array().unwrap()[0]["id"].as_str(), Some(p1_id.as_str()));

    // 3. Buyer Loyalty Tier
    let (st, tier, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/wallet/tier",
        Some(&buyer_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tier["tier"].as_str(), Some("Bronze"));
    assert_eq!(tier["cashback_pct"].as_i64(), Some(1));

    // 4. Admin IP Blocklist Guard
    let (st, rule, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/security/ip-rules",
        Some(&admin_tok),
        None,
        Some(json!({
            "ip_address": "203.0.113.77",
            "action": "block",
            "reason": "test scraper"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rule_id = rule["id"].as_str().unwrap().to_string();

    let (st, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/products",
        None,
        Some(("x-forwarded-for", "203.0.113.77")),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (st, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/admin/security/ip-rules/{rule_id}"),
        Some(&admin_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 5. Monthly Cohort Analytics & PG Index Health
    let (st, cohorts, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/cohorts",
        Some(&admin_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cohorts.is_array());

    let (st, idx_health, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/indexes-health",
        Some(&admin_tok),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(idx_health["cache_hit_ratio_pct"].as_f64().is_some());

    // 6. Graceful Maintenance Mode Toggle
    let (st, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/system/maintenance",
        Some(&admin_tok),
        None,
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, _, hdrs) = send_json(&app, Method::GET, "/api/v1/products", None, None, None).await;
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        hdrs.get("retry-after").and_then(|v| v.to_str().ok()),
        Some("60")
    );

    // Health probe stays 200 OK during maintenance
    let (st, _, _) = send_json(&app, Method::GET, "/health/live", None, None, None).await;
    assert_eq!(st, StatusCode::OK);

    // Disable maintenance mode
    let (st, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/system/maintenance",
        Some(&admin_tok),
        None,
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
}
