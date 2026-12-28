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
) -> (StatusCode, Value, axum::http::HeaderMap) {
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
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json_val, headers)
}

#[tokio::test]
async fn batch29_server_timing_cb_reset_profile_pin_packing_block_deadstock_and_conns() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b29-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B29 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, buyer_auth, hdrs) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b29-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B29 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    // 1. Server-Timing header emitted on responses
    let st_hdr = hdrs
        .get("server-timing")
        .and_then(|v| v.to_str().ok())
        .expect("server-timing header present");
    assert!(st_hdr.starts_with("app;dur="));

    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = buyer_auth["user"]["id"].as_str().unwrap().to_string();

    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    // 2. Circuit Breakers Inspection & Reset + DB Connections Summary
    let (st, cbs, _) = send_json(&app, Method::GET, "/api/v1/admin/infra/circuit-breakers", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cbs.as_array().unwrap().len(), 3);

    let (st, reset_cb, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/infra/circuit-breakers/kafka/reset",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(reset_cb["state"].as_str(), Some("closed"));

    let (st, conns, _) = send_json(&app, Method::GET, "/api/v1/admin/db/connections-summary", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(!conns.as_array().unwrap().is_empty());

    // 3. User Profile Update
    let (st, prof, _) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/auth/me/profile",
        Some(&buyer_tok),
        Some(json!({ "display_name": "B29 Updated", "bio": "Mechanical keyboard enthusiast" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(prof["display_name"].as_str(), Some("B29 Updated"));

    // Create shop & product
    let (_, shop, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B29 Shop {suffix}"),
            "slug": format!("b29-shop-{suffix}"),
            "description": "Batch 29 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, prod, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B29 Keycap Set {suffix}"),
            "slug": format!("b29-keycaps-{suffix}"),
            "price_cents": 149000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 4. Dead Stock Report (0 sales in 30d -> includes prod)
    let (st, dead, _) = send_json(&app, Method::GET, "/api/v1/seller/analytics/dead-stock", Some(&seller_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(dead.as_array().unwrap().iter().any(|d| d["product_id"].as_str() == Some(prod_id.as_str())));

    // 5. Checkout -> Packing Checklist -> Verified Review -> Pin Review
    let (st, co, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({ "items": [{ "product_id": prod_id, "quantity": 1 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();

    let (st, pack, _) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/orders/{order_id}/packing-check"),
        Some(&seller_tok),
        Some(json!({ "items_verified": true, "bubble_wrapped": true, "label_attached": true, "checked_by": "Somchai" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pack["bubble_wrapped"].as_bool(), Some(true));

    let (st, rev, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/reviews"),
        Some(&buyer_tok),
        Some(json!({ "rating": 5, "comment": "Crisp PBT legends!" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rev_id = rev["id"].as_str().unwrap().to_string();

    let (st, pinned, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/reviews/{rev_id}/pin"),
        Some(&seller_tok),
        Some(json!({ "is_pinned": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pinned["is_pinned"].as_bool(), Some(true));

    // 6. Shop Anti-Spam Blocklist
    let (st, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/blocked-users",
        Some(&seller_tok),
        Some(json!({ "shop_id": shop_id, "user_id": buyer_id, "reason": "Spam messages" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/blocked-users/{shop_id}/{buyer_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}
