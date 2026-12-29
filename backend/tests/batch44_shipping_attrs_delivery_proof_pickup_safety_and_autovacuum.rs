use std::sync::Arc;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use marketplace_api::{
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

async fn test_app_with_db() -> (axum::Router, sqlx::PgPool) {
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
        config,
        metrics: Arc::new(RuntimeMetrics::new()),
    };
    (build_router(state), pool)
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
async fn batch44_shipping_attrs_delivery_proof_pickup_safety_gifts_and_autovacuum() {
    let (app, pool) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, admin_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b44-admin-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B44 Admin",
            "role": "buyer"
        })),
    )
    .await;
    let admin_id = Uuid::parse_str(admin_auth["user"]["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(admin_id)
        .execute(&pool)
        .await
        .unwrap();
    let (_, admin_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email": format!("b44-admin-{suffix}@example.com"),
            "password": "Password123!"
        })),
    )
    .await;
    let admin_tok = admin_login["access_token"].as_str().unwrap().to_string();

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b44-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B44 Seller",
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
            "email": format!("b44-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B44 Buyer",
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
            "name": format!("B44 Shop {suffix}"),
            "slug": format!("b44-shop-{suffix}"),
            "description": "Batch 44 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (_, fragile_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B44 Glass Carafe {suffix}"),
            "slug": format!("b44-glass-{suffix}"),
            "description": "Borosilicate pour-over carafe",
            "price_cents": 89000,
            "currency": "THB",
            "stock": 4
        })),
    )
    .await;
    let fragile_id = fragile_prod["id"].as_str().unwrap().to_string();

    let (_, sturdy_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B44 Steel Tumbler {suffix}"),
            "slug": format!("b44-steel-{suffix}"),
            "description": "Double-walled insulated stainless tumbler",
            "price_cents": 69000,
            "currency": "THB",
            "stock": 30
        })),
    )
    .await;
    let sturdy_id = sturdy_prod["id"].as_str().unwrap().to_string();

    // 1. Product Shipping & Handling Attributes PATCH -> GET
    let (st, attrs) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{fragile_id}/shipping-attributes"),
        Some(&seller_tok),
        Some(json!({
            "is_fragile": true,
            "requires_cold_chain": false,
            "max_stack_units": 2,
            "handling_notes": "Double bubble-wrap required"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "shipping attrs: {attrs}");
    assert_eq!(attrs["is_fragile"], true);
    assert_eq!(attrs["max_stack_units"], 2);

    let (st, get_attrs) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{fragile_id}/shipping-attributes"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(get_attrs["handling_notes"], "Double bubble-wrap required");

    // 2. Catalog Discovery Filter: ?min_stock=10 & ?exclude_fragile=true
    let (st, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?q={suffix}&min_stock=10&exclude_fragile=true"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "catalog filter: {filtered}");
    let items = filtered["items"].as_array().unwrap();
    assert!(items.iter().any(|p| p["id"] == sturdy_id));
    assert!(!items.iter().any(|p| p["id"] == fragile_id));

    // 3. Product Safety Notice PUT -> GET
    let (st, notice) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/admin/products/{fragile_id}/safety-notice"),
        Some(&seller_tok),
        Some(json!({
            "severity": "warning",
            "headline": "Thermal shock advisory",
            "details": "Do not place directly on induction stovetop.",
            "is_active": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "safety notice: {notice}");
    assert_eq!(notice["severity"], "warning");

    let (st, get_notice) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{fragile_id}/safety-notice"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(get_notice["headline"], "Thermal shock advisory");

    // 4. Shop Self-Pickup Points POST -> GET -> DELETE
    let (st, pt) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/shops/{shop_id}/pickup-points"),
        Some(&seller_tok),
        Some(json!({
            "branch_name": "Ari Flagship",
            "address": "Phahonyothin 7, Bangkok",
            "opening_hours": "09:00 - 19:00",
            "contact_phone": "02-555-0199"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create pickup point: {pt}");
    let point_id = pt["id"].as_str().unwrap().to_string();
    assert_eq!(pt["contact_phone"], "02-555-0199");

    let (st, pts) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/pickup-points"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pts.as_array().unwrap().len(), 1);

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/shops/{shop_id}/pickup-points/{point_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 5. Order Delivery Proof + 6. Order Cancellation Reason Analytics
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": sturdy_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "checkout: {co}");
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();

    let (st, proof) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/orders/{order_id}/delivery-proof"),
        Some(&seller_tok),
        Some(json!({
            "photo_url": "https://cdn.example.com/pod/b44-parcel.jpg",
            "recipient_name": "Somchai K.",
            "delivered_note": "Left at condo juristic desk"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "delivery proof: {proof}");
    assert_eq!(proof["recipient_name"], "Somchai K.");

    let (st, buyer_proof) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{order_id}/delivery-proof"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(buyer_proof["photo_url"], "https://cdn.example.com/pod/b44-parcel.jpg");

    // Cancel order with reason_code & verify Seller Cancellation Reasons Analytics
    let (st, cancelled) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/orders/{order_id}/cancel"),
        Some(&buyer_tok),
        Some(json!({ "reason_code": "wrong_address" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "cancel order: {cancelled}");

    let (st, reasons) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/cancellation-reasons",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "cancel reasons: {reasons}");
    assert!(
        reasons
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["reason_code"] == "wrong_address" && r["order_count"].as_i64().unwrap() >= 1)
    );

    // 7. Buyer Saved Gift Recipients Book POST -> GET -> DELETE
    let (st, gr) = send_json(
        &app,
        Method::POST,
        "/api/v1/account/gift-recipients",
        Some(&buyer_tok),
        Some(json!({
            "recipient_name": "Nong Mint",
            "relationship": "Sister",
            "occasion_label": "Birthday",
            "default_note": "Happy Birthday!"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "gift recipient: {gr}");
    let gr_id = gr["id"].as_str().unwrap().to_string();

    let (st, gr_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/account/gift-recipients",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(gr_list.as_array().unwrap().len(), 1);

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/account/gift-recipients/{gr_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 8. PostgreSQL 18 Autovacuum Pressure Audit (Admin)
    let (st, av) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/db-autovacuum-pressure",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "autovacuum pressure: {av}");
    assert!(!av.as_array().unwrap().is_empty());
}
