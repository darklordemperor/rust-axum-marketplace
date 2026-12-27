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
async fn batch28_registries_checkpoints_policies_confirm_receipt_and_analytics() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b28-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B28 Seller",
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
            "email": format!("b28-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B28 Buyer",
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

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B28 Shop {suffix}"),
            "slug": format!("b28-shop-{suffix}"),
            "description": "Batch 28 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let (_, prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "title": format!("B28 Pour Over Kettle {suffix}"),
            "slug": format!("b28-kettle-{suffix}"),
            "price_cents": 165000,
            "currency": "THB",
            "stock": 10
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Gift Registry Create, Add Item & Share Lookup
    let (st, reg) = send_json(
        &app,
        Method::POST,
        "/api/v1/registries",
        Some(&buyer_tok),
        Some(json!({ "title": "Housewarming Wishlist", "occasion": "housewarming" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let reg_id = reg["id"].as_str().unwrap().to_string();
    let share_code = reg["share_code"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/registries/{reg_id}/items"),
        Some(&buyer_tok),
        Some(json!({ "product_id": prod_id, "desired_qty": 2 })),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, shared) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/registries/share/{share_code}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(shared["items"].as_array().unwrap().len(), 1);

    // 2. Shop Policies
    let (st, pol) = send_json(
        &app,
        Method::PATCH,
        "/api/v1/seller/shop/policies",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "return_policy_text": "14-day hassle-free returns",
            "warranty_policy_text": "1-year official warranty"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        pol["return_policy_text"].as_str(),
        Some("14-day hassle-free returns")
    );

    // 3. Checkout -> Shipment Checkpoints -> Buyer Confirm Receipt (+20 pts idempotent)
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({ "items": [{ "product_id": prod_id, "quantity": 1 }] })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/tracking-events"),
        Some(&seller_tok),
        Some(json!({ "location": "Bangkok Sorting Hub", "status_note": "Parcel departed hub" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, cps) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{order_id}/tracking-events"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cps.as_array().unwrap().len(), 1);

    let (st, conf1) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/confirm-receipt"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(conf1["bonus_points_awarded"].as_i64(), Some(20));

    // Second confirm is idempotent -> 0 extra points
    let (st, conf2) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/confirm-receipt"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(conf2["bonus_points_awarded"].as_i64(), Some(0));

    // 4. Security Checkup, Payment Mix & Conversion Opportunities
    let (st, checkup) = send_json(&app, Method::GET, "/api/v1/auth/security-checkup", Some(&buyer_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(checkup["score"].as_i64().unwrap_or(0) >= 40);

    let (st, pmix) = send_json(&app, Method::GET, "/api/v1/admin/analytics/payment-methods", Some(&admin_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(pmix["total_checkouts"].as_i64().unwrap_or(0) >= 1);

    let (st, conv) = send_json(&app, Method::GET, "/api/v1/seller/analytics/conversion-opportunities", Some(&seller_tok), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(conv.is_array());
}
