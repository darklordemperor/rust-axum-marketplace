use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode, header::AUTHORIZATION},
};
use http_body_util::BodyExt;
use marketplace_api::{
    auth::create_access_token,
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

/// Batch 12 integration test:
/// 1. Wholesale / Tiered pricing (POST /price-tiers -> checkout qty >= min_qty applies tier price)
/// 2. Shareable cart links (POST /api/v1/cart/share -> GET /api/v1/cart/shared/{code})
/// 3. Dynamic faceted search counts (GET /api/v1/products/facets)
/// 4. Atomic bulk seller product update (PATCH /api/v1/seller/products/bulk)
/// 5. PDPA / GDPR self-service data export (GET /api/v1/auth/me/export)
#[tokio::test]
async fn batch12_tiered_pricing_shared_cart_facets_bulk_update_and_pdpa_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch12 integration test: PostgreSQL not reachable");
        return;
    };

    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let buyer_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'buyer@demo.local'")
            .fetch_optional(&pool)
            .await
            .unwrap();
    let admin_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@demo.local'")
            .fetch_optional(&pool)
            .await
            .unwrap();
    let prod: Option<(Uuid, i64, i32)> = sqlx::query_as(
        "SELECT id, price_cents, stock FROM products WHERE is_active = TRUE AND stock >= 10 AND price_cents >= 50000 LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    let (Some(buyer_id), Some(admin_id), Some((product_id, orig_price, orig_stock))) =
        (buyer_id, admin_id, prod)
    else {
        eprintln!("skipping batch12 integration test: run `cargo run --bin seed` first");
        return;
    };

    let buyer_token = create_access_token(
        buyer_id,
        "buyer@demo.local",
        "buyer",
        &config.jwt_secret,
        600,
    )
    .unwrap();
    let admin_token = create_access_token(
        admin_id,
        "admin@demo.local",
        "admin",
        &config.jwt_secret,
        600,
    )
    .unwrap();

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
        metrics: Arc::new(RuntimeMetrics::new()),
        config: config.clone(),
    };
    let app = build_router(state);

    // 1. Create wholesale price tier (min_qty=3 -> 20,000 cents/ea) & verify checkout uses tier price!
    let tier_price = 20_000i64;
    let tier_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/price-tiers"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"min_qty":3,"unit_price_cents":{tier_price}}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tier_res.status(), StatusCode::CREATED);

    let list_tiers = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/products/{product_id}/price-tiers"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_tiers.status(), StatusCode::OK);

    let co_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("idempotency-key", format!("b12-tier-{}", Uuid::now_v7()))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","quantity":3}}]}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(co_res.status(), StatusCode::CREATED);
    let co_json: serde_json::Value =
        serde_json::from_slice(&co_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(co_json["subtotal_cents"].as_i64().unwrap(), tier_price * 3);

    // 2. Shareable cart link -> retrieve by code
    let share_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/cart/share")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","quantity":2}}]}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(share_res.status(), StatusCode::CREATED);
    let share_json: serde_json::Value =
        serde_json::from_slice(&share_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let code = share_json["code"].as_str().unwrap().to_string();

    let get_share = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/cart/shared/{code}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_share.status(), StatusCode::OK);
    let get_share_json: serde_json::Value =
        serde_json::from_slice(&get_share.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(get_share_json["items"][0]["quantity"], 2);

    // 3. Faceted search counts
    let facet_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/products/facets")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(facet_res.status(), StatusCode::OK);
    let facet_json: serde_json::Value =
        serde_json::from_slice(&facet_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(facet_json["total_active"].as_i64().unwrap() >= 1);
    assert!(!facet_json["categories"].as_array().unwrap().is_empty());

    // 4. Bulk seller product update (restore original price & stock atomically)
    let bulk_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri("/api/v1/seller/products/bulk")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","price_cents":{orig_price},"stock":{orig_stock}}}]}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bulk_res.status(), StatusCode::OK);
    let bulk_json: serde_json::Value =
        serde_json::from_slice(&bulk_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(bulk_json["updated"], 1);

    // 5. PDPA / GDPR self-service data export
    let pdpa_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me/export")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pdpa_res.status(), StatusCode::OK);
    assert!(
        pdpa_res
            .headers()
            .get("content-disposition")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("my-marketplace-data.json")
    );
    let pdpa_json: serde_json::Value =
        serde_json::from_slice(&pdpa_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(pdpa_json["user"]["email"], "buyer@demo.local");
}
