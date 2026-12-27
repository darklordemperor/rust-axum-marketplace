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
async fn batch16_cursor_vacation_cancel_refund_sessions_velocity_and_dlq_ops() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    // 1. Register Seller & Buyer
    let (_, seller_auth, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b16-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B16 Seller",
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
        Some(json!({
            "email": format!("b16-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B16 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    // Create shop & product
    let (st, shop, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B16 Shop {suffix}"),
            "slug": format!("b16-shop-{suffix}"),
            "description": "Batch 16 shop"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (st, prod, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B16 Widget {suffix}"),
            "slug": format!("b16-widget-{suffix}"),
            "price_cents": 25000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 2. Cursor pagination returns X-Next-Cursor header and non-overlapping page 2
    let (st, page1, headers1) = send_json(
        &app,
        Method::GET,
        "/api/v1/products?page_size=2",
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let next_cur = headers1
        .get("x-next-cursor")
        .and_then(|v| v.to_str().ok())
        .expect("x-next-cursor header present")
        .to_string();
    assert_eq!(page1["next_cursor"].as_str(), Some(next_cur.as_str()));

    let (st, page2, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?page_size=2&cursor={next_cur}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let p1_ids: Vec<&str> = page1["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["id"].as_str())
        .collect();
    for item in page2["items"].as_array().unwrap() {
        assert!(!p1_ids.contains(&item["id"].as_str().unwrap()));
    }

    // 3. Shop Vacation Mode blocks checkout with 409 Conflict
    let (st, updated_shop, _) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/seller/shop/settings",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "is_vacation_mode": true,
            "announcement_text": "Back on Monday!"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated_shop["is_vacation_mode"].as_bool(), Some(true));
    assert_eq!(
        updated_shop["announcement_text"].as_str(),
        Some("Back on Monday!")
    );

    let (st, vac_err, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": prod_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "expected vacation mode conflict: {vac_err}");

    // Disable vacation mode so checkout succeeds
    let (st, _, _) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/seller/shop/settings",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "is_vacation_mode": false,
            "announcement_text": null
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 4. Checkout, simulate payment (paid), then cancel -> stock restored & wallet refunded
    let (st, co, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": prod_id, "quantity": 2 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();
    if let Some(intent_id) = co["payment_intent_id"].as_str() {
        let (st, _, _) = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/dev/payments/{intent_id}/simulate"),
            Some(&buyer_tok),
            Some(json!({ "outcome": "succeeded" })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    } else {
        // Ensure order is paid before testing paid-order cancel + wallet refund
        sqlx::query("UPDATE orders SET status = 'paid' WHERE id = $1")
            .bind(Uuid::parse_str(&order_id).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let (st, cancelled, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/cancel"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cancelled["status"].as_str(), Some("cancelled"));

    // Verify wallet refunded 50,000 cents (2 * 25,000)
    let (st, wallet, _) = send_json(&app, Method::GET, "/api/v1/wallet", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(wallet["balance_cents"].as_i64().unwrap_or(0) >= 50_000);

    // 5. Seller Product Velocity analytics
    let (st, vel, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/product-velocity",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!vel.as_array().unwrap().is_empty());

    // 6. Active Sessions & Logout All Devices
    let (st, sessions_before, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/sessions",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(!sessions_before.as_array().unwrap().is_empty());

    let (st, logout_all, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/logout-all",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(logout_all["revoked_count"].as_u64().unwrap_or(0) >= 1);

    let (st, sessions_after, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/sessions",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sessions_after.as_array().unwrap().len(), 0);

    // 7. Admin Outbox Dead-Letter Inspector & Bulk Replay
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
        .fetch_one(&pool)
        .await
        .expect("seeded admin user");
    let admin_tok =
        create_access_token(admin_id, "admin@demo.local", "admin", &config.jwt_secret, 600)
            .unwrap();

    let (st, dlq, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/outbox/dead-letter",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(dlq.is_array());

    let (st, replay, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/admin/outbox/replay",
        Some(&admin_tok),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(replay["replayed_count"].is_u64());
}
