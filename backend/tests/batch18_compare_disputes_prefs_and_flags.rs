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
async fn batch18_compare_featured_disputes_prefs_password_analytics_and_flags() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let seller_email = format!("b18-seller-{suffix}@example.com");
    let buyer_email = format!("b18-buyer-{suffix}@example.com");

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": seller_email,
            "password": "Password123!",
            "display_name": "B18 Seller",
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
            "email": buyer_email,
            "password": "Password123!",
            "display_name": "B18 Buyer",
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
    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B18 Shop {suffix}"),
            "slug": format!("b18-shop-{suffix}"),
            "description": "Batch 18 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, p1) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B18 Monitor {suffix}"),
            "slug": format!("b18-mon-{suffix}"),
            "price_cents": 350000,
            "currency": "THB",
            "stock": 10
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
            "title": format!("B18 Lamp {suffix}"),
            "slug": format!("b18-lamp-{suffix}"),
            "price_cents": 80000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let p2_id = p2["id"].as_str().unwrap().to_string();

    // 1. Featured product toggle & filter
    let (st, feat) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{p1_id}/feature"),
        Some(&seller_tok),
        Some(json!({ "is_featured": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(feat["is_featured"].as_bool(), Some(true));

    let (st, feat_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/products?featured=true",
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(feat_list["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"].as_str() == Some(p1_id.as_str())));

    // 2. Side-by-side product compare
    let (st, compared) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/compare?ids={p1_id},{p2_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(compared.as_array().unwrap().len(), 2);

    // 3. Order Dispute & Admin Resolution (refund_buyer credits wallet)
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({ "items": [{ "product_id": p2_id, "quantity": 1 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();
    sqlx::query("UPDATE orders SET status = 'delivered' WHERE id = $1")
        .bind(Uuid::parse_str(&order_id).unwrap())
        .execute(&pool)
        .await
        .unwrap();

    let (st, dispute) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/dispute"),
        Some(&buyer_tok),
        Some(json!({ "reason": "Item arrived damaged in transit" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let dispute_id = dispute["id"].as_str().unwrap().to_string();

    let (st, resolved) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/admin/disputes/{dispute_id}"),
        Some(&admin_tok),
        Some(json!({ "decision": "refund_buyer", "resolution_note": "Verified damage photo" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(resolved["status"].as_str(), Some("refund_buyer"));

    // 4. Notification Preferences
    let (st, prefs) = send_json(
        &app,
        Method::PUT,
        "/api/v1/notifications/preferences",
        Some(&buyer_tok),
        Some(json!({
            "order_updates": true,
            "price_drops": false,
            "back_in_stock": true,
            "promotions": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(prefs["promotions"].as_bool(), Some(false));

    // 5. Change Password + Session Revocation
    let (st, cp) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        Some(&buyer_tok),
        Some(json!({
            "current_password": "Password123!",
            "new_password": "NewPassword456!"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(cp["revoked_sessions"].as_u64().unwrap_or(0) >= 1);

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": buyer_email, "password": "NewPassword456!" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 6. Refund-Rate Analytics, Top Searches & Feature Flags
    let (st, refunds) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/refund-rates",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(refunds.is_array());

    let (st, searches) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/top-searches",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(searches["top_queries"].is_array());

    let (st, flag) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/feature-flags/bundles_enabled",
        Some(&admin_tok),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(flag["enabled"].as_bool(), Some(false));

    // Restore flag to enabled
    let (st, _) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/admin/feature-flags/bundles_enabled",
        Some(&admin_tok),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
}
