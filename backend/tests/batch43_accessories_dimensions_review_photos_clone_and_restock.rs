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
async fn batch43_accessories_dimensions_review_photos_clone_restock_and_coverage() {
    let (app, pool) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b43-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B43 Seller",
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
            "email": format!("b43-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B43 Buyer",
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
            "name": format!("B43 Shop {suffix}"),
            "slug": format!("b43-shop-{suffix}"),
            "description": "Batch 43 test shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (_, main_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B43 Mirrorless Camera {suffix}"),
            "slug": format!("b43-cam-{suffix}"),
            "description": "Full-frame hybrid camera body",
            "price_cents": 4590000,
            "currency": "THB",
            "stock": 5
        })),
    )
    .await;
    let main_id = main_prod["id"].as_str().unwrap().to_string();

    let (_, acc_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B43 Camera Battery {suffix}"),
            "slug": format!("b43-bat-{suffix}"),
            "description": "OEM high-capacity spare battery",
            "price_cents": 189000,
            "currency": "THB",
            "stock": 0
        })),
    )
    .await;
    let acc_id = acc_prod["id"].as_str().unwrap().to_string();

    // 1. Compatible Accessories PUT -> GET
    let (st, accs) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{main_id}/accessories"),
        Some(&seller_tok),
        Some(json!({
            "accessories": [{ "accessory_product_id": acc_id, "note": "Recommended spare power" }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "upsert accessories: {accs}");
    assert_eq!(accs.as_array().unwrap().len(), 1);
    assert_eq!(accs[0]["accessory_product_id"], acc_id);

    let (st, get_accs) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{main_id}/accessories"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(get_accs.as_array().unwrap().len(), 1);

    // 2. Dimensions & Weight PATCH -> GET
    let (st, dims) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{main_id}/dimensions"),
        Some(&seller_tok),
        Some(json!({
            "weight_grams": 650,
            "length_cm": 13.5,
            "width_cm": 9.8,
            "height_cm": 8.2
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "update dimensions: {dims}");
    assert_eq!(dims["weight_grams"], 650);

    let (st, get_dims) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{main_id}/dimensions"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(get_dims["weight_grams"], 650);

    // 3. Catalog filters: ?min_warranty_months=24 & ?has_highlights=true
    let _ = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/seller/products/{main_id}/compliance"),
        Some(&seller_tok),
        Some(json!({
            "brand_name": format!("OptiLab{suffix}"),
            "country_of_origin": "Japan",
            "warranty_months": 36
        })),
    )
    .await;
    let _ = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{main_id}/highlights"),
        Some(&seller_tok),
        Some(json!({
            "highlights": ["33MP Full-Frame Sensor", "5-Axis IBIS"]
        })),
    )
    .await;

    let (st, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?q={suffix}&min_warranty_months=24&has_highlights=true"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "filtered catalog: {filtered}");
    let items = filtered["items"].as_array().unwrap();
    assert!(
        items.iter().any(|p| p["id"] == main_id),
        "expected main_id in filtered results: {filtered}"
    );
    assert!(
        !items.iter().any(|p| p["id"] == acc_id),
        "acc_id should be excluded by min_warranty_months & has_highlights"
    );

    // 4. Verified Review Photo Attachment -> Product Review Photo Gallery
    let review_id = Uuid::now_v7();
    let main_uuid = Uuid::parse_str(&main_id).unwrap();
    sqlx::query(
        "INSERT INTO reviews (id, product_id, buyer_id, rating, comment, verified_purchase) VALUES ($1, $2, $3, 5, 'Crisp autofocus!', TRUE)",
    )
    .bind(review_id)
    .bind(main_uuid)
    .bind(buyer_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, photo) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/reviews/{review_id}/photos"),
        Some(&buyer_tok),
        Some(json!({
            "image_url": "https://cdn.example.com/reviews/b43-sample.jpg",
            "caption": "Shot at ISO 3200"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "add review photo: {photo}");

    let (st, gallery) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{main_id}/reviews/photos"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(gallery.as_array().unwrap().len(), 1);

    // 5. 1-Click Duplicate SKU (stock = 0, cloned highlights)
    let (st, cloned) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{main_id}/duplicate"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "duplicate sku: {cloned}");
    assert_eq!(cloned["stock"], 0);
    assert!(cloned["title"].as_str().unwrap().ends_with("(Copy)"));
    let cloned_id = cloned["id"].as_str().unwrap().to_string();

    let (st, cloned_hl) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{cloned_id}/highlights"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cloned_hl.as_array().unwrap().len(), 2);

    // 6. Atomic Batch Restock (triggers back-in-stock outbox alert for stock 0 -> 12)
    let (st, restock) = send_json(
        &app,
        Method::POST,
        "/api/v1/seller/inventory/restock-batch",
        Some(&seller_tok),
        Some(json!({
            "items": [
                { "product_id": acc_id, "add_stock": 12, "reason": "supplier_delivery" },
                { "product_id": cloned_id, "add_stock": 8, "reason": "initial_copy_stock" }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "batch restock: {restock}");
    assert_eq!(restock["updated_count"], 2);
    assert_eq!(restock["total_units_added"], 20);

    // 7. Seller Catalog Coverage % Analytics
    let (st, cov) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/catalog-coverage",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "catalog coverage: {cov}");
    assert_eq!(cov["total_active_products"], 3);
    assert!(cov["brand_pct"].as_f64().unwrap() > 0.0);
    assert!(cov["dimensions_pct"].as_f64().unwrap() > 0.0);
    assert!(cov["highlights_pct"].as_f64().unwrap() > 0.0);
    assert!(cov["accessories_pct"].as_f64().unwrap() > 0.0);
}
