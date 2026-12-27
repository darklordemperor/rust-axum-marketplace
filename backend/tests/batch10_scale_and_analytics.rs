use std::sync::Arc;

use axum::{
    body::Body,
    http::{
        Request, StatusCode,
        header::{AUTHORIZATION, ETAG, IF_NONE_MATCH},
    },
};
use http_body_util::BodyExt;
use marketplace_api::{
    auth::create_access_token,
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    modules::orders::remind_abandoned_carts_once,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

/// Batch 10 integration test:
/// 1. HTTP ETag / If-None-Match (304 Not Modified) on /api/v1/categories & /api/v1/products/{id}
/// 2. Checkout price-lock guard (expected_total_cents mismatch -> 409 Conflict without deducting stock)
/// 3. Abandoned cart reminder worker (sends notification once, idempotent on second run)
/// 4. E-Commerce Funnel analytics events + /api/v1/admin/analytics/funnel aggregation
#[tokio::test]
async fn batch10_etag_price_lock_abandoned_cart_and_funnel_analytics_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch10 integration test: PostgreSQL not reachable");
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
    let prod: Option<(Uuid, i32)> = sqlx::query_as(
        "SELECT id, stock FROM products WHERE is_active = TRUE AND stock >= 2 LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    let (Some(buyer_id), Some(admin_id), Some((product_id, stock_before))) =
        (buyer_id, admin_id, prod)
    else {
        eprintln!("skipping batch10 integration test: run `cargo run --bin seed` first");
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

    // 1. ETag / 304 Not Modified on /api/v1/categories and /api/v1/products/{id}
    let cat_res1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/categories")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_res1.status(), StatusCode::OK);
    let etag = cat_res1
        .headers()
        .get(ETAG)
        .expect("ETag header missing")
        .to_str()
        .unwrap()
        .to_string();

    let cat_res2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/categories")
                .header(IF_NONE_MATCH, &etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_res2.status(), StatusCode::NOT_MODIFIED);

    let prod_res1 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/products/{product_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_res1.status(), StatusCode::OK);
    let prod_etag = prod_res1
        .headers()
        .get(ETAG)
        .expect("product ETag missing")
        .to_str()
        .unwrap()
        .to_string();
    let prod_res2 = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/products/{product_id}"))
                .header(IF_NONE_MATCH, &prod_etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_res2.status(), StatusCode::NOT_MODIFIED);

    // 2. Checkout Price-Lock guard: mismatched expected_total_cents returns 409 and preserves stock
    let lock_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("idempotency-key", format!("b10-lock-{}", Uuid::now_v7()))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","quantity":1}}],"expected_total_cents":1}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lock_res.status(), StatusCode::CONFLICT);
    let stock_after_lock: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stock_after_lock, stock_before);

    // 3. Abandoned Cart reminder worker (idempotent: reminds once, then 0)
    sqlx::query("DELETE FROM cart_items WHERE user_id = $1")
        .bind(buyer_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO cart_items (id, user_id, product_id, quantity, updated_at, reminded_at) VALUES ($1, $2, $3, 1, NOW() - INTERVAL '2 hours', NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(buyer_id)
    .bind(product_id)
    .execute(&pool)
    .await
    .unwrap();

    let reminded_1 = remind_abandoned_carts_once(&pool, &config.kafka_topic_orders, 60)
        .await
        .unwrap();
    assert!(reminded_1 >= 1);
    let reminded_2 = remind_abandoned_carts_once(&pool, &config.kafka_topic_orders, 60)
        .await
        .unwrap();
    assert_eq!(reminded_2, 0);

    // 4. Analytics Funnel events + /api/v1/admin/analytics/funnel
    for ev_type in ["view_product", "add_to_cart", "checkout_started"] {
        let ev_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/analytics/events")
                    .header("content-type", "application/json")
                    .body(Body::from(format!(
                        r#"{{"session_id":"test-sess-b10","event_type":"{ev_type}","product_id":"{product_id}","value_cents":50000}}"#
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ev_res.status(), StatusCode::CREATED);
    }

    let funnel_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/analytics/funnel")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(funnel_res.status(), StatusCode::OK);
    let funnel_json: serde_json::Value =
        serde_json::from_slice(&funnel_res.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert!(funnel_json["views"].as_i64().unwrap() >= 1);
    assert!(funnel_json["add_to_carts"].as_i64().unwrap() >= 1);
    assert!(funnel_json["checkouts_started"].as_i64().unwrap() >= 1);
}
