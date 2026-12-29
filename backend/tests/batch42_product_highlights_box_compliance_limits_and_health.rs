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
async fn batch42_highlights_box_compliance_brands_limits_issues_and_health() {
    let (app, pool) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b42-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B42 Seller",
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
            "email": format!("b42-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B42 Buyer",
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
            "name": format!("B42 Shop {suffix}"),
            "slug": format!("b42-shop-{suffix}"),
            "description": "Batch 42 shop"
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
            "title": format!("B42 Pro Mechanical Keyboard {suffix}"),
            "slug": format!("b42-kb-{suffix}"),
            "description": "Hot-swappable gasket mount mechanical keyboard with aluminum case.",
            "price_cents": 329000,
            "currency": "THB",
            "stock": 25
        })),
    )
    .await;
    let prod_id = prod["id"].as_str().unwrap().to_string();

    // 1. Highlights PUT -> GET
    let (st, hl) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/highlights"),
        Some(&seller_tok),
        Some(json!({
            "highlights": ["CNC Aluminum Case", "Hot-Swappable PCB", "Tri-Mode Wireless"]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "highlights: {hl}");
    assert_eq!(hl.as_array().unwrap().len(), 3);

    // 2. What's in the Box PUT -> GET
    let (st, bx) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/box-contents"),
        Some(&seller_tok),
        Some(json!({
            "items": [
                { "item_name": "Keyboard Unit", "quantity": 1 },
                { "item_name": "Braided USB-C Cable", "quantity": 1 },
                { "item_name": "Extra Switches", "quantity": 4 }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "box contents: {bx}");
    assert_eq!(bx.as_array().unwrap().len(), 3);

    // 3. Compliance (Brand, Origin, Warranty) + 4. Brand Directory & Catalog Brand Filter
    let brand_tag = format!("KeyCraft{suffix}");
    let (st, comp) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{prod_id}/compliance"),
        Some(&seller_tok),
        Some(json!({
            "brand_name": brand_tag,
            "country_of_origin": "Thailand",
            "warranty_months": 24
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "compliance: {comp}");
    assert_eq!(comp["warranty_months"], 24);

    let (st, brands) = send_json(&app, Method::GET, "/api/v1/brands", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(brands.as_array().unwrap().iter().any(|b| b["brand_name"] == brand_tag));

    let (st, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?brand={brand_tag}"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(filtered["items"].as_array().unwrap().len(), 1);

    // 5. Max Qty Per Order enforced at Checkout
    let (st, lim) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{prod_id}/order-limits"),
        Some(&seller_tok),
        Some(json!({ "max_qty_per_order": 2 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "order limits: {lim}");
    assert_eq!(lim["max_qty_per_order"], 2);

    let (st, over_res) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": prod_id, "quantity": 3 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "expected max_qty_per_order rejection: {over_res}");

    // 6. Report Inaccurate Listing + Seller List Issues
    let (st, issue) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/products/{prod_id}/report-listing"),
        Some(&buyer_tok),
        Some(json!({
            "issue_kind": "missing_specs",
            "details": "Please specify battery capacity in mAh"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "report listing: {issue}");

    let (st, issues) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/listing-issues",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(issues.as_array().unwrap().iter().any(|i| i["product_id"] == prod_id));

    // 7. Seller Listing Quality Health Score
    let (st, health) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/product-health",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "product health: {health}");
    assert!(
        health
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["product_id"] == prod_id && h["has_highlights"] == true && h["quality_score"].as_i64().unwrap() >= 45)
    );
}
