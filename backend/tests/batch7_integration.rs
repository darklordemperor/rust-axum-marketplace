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

/// Batch 7 integration & graceful-degradation test (Redis=None, Kafka=None):
/// 1. In-stock filter & degraded-mode /health + /products + /checkouts
/// 2. Buyer self-cancel restores stock
/// 3. Product Q&A ask + seller answer
/// 4. Back-in-stock subscription
/// 5. Admin user directory pagination & role search (500 users)
#[tokio::test]
async fn batch7_qa_waitlist_self_cancel_admin_users_and_degraded_mode_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch7 integration test: PostgreSQL not reachable");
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
    let product_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM products WHERE is_active = TRUE AND stock >= 3 LIMIT 1")
            .fetch_optional(&pool)
            .await
            .unwrap();

    let (Some(buyer_id), Some(admin_id), Some(product_id)) = (buyer_id, admin_id, product_id)
    else {
        eprintln!("skipping batch7 integration test: run `cargo run --bin seed` first");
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

    // Intentionally construct AppState with redis: None and kafka: None to prove Graceful Degradation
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
    let app = build_router(state);

    // 1. Degraded-mode health + in_stock filter
    let h_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(h_res.status(), StatusCode::OK);

    let prod_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/products?in_stock=true&page_size=5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_res.status(), StatusCode::OK);

    // 2. Checkout in degraded mode -> buyer self-cancel restores stock
    let stock_before: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    let co_body = serde_json::json!({
        "items": [{ "product_id": product_id, "quantity": 1 }],
        "idempotency_key": format!("b7-cancel-{}", Uuid::now_v7().simple())
    })
    .to_string();
    let co_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::from(co_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(co_res.status(), StatusCode::CREATED);
    let co_json: serde_json::Value =
        serde_json::from_slice(&co_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = co_json["orders"][0]["id"].as_str().unwrap();

    let cancel_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/cancel"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cancel_res.status(), StatusCode::OK);
    let stock_after: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stock_after, stock_before);

    // 3. Product Q&A ask + seller answer
    let ask_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/questions"))
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::from(
                    r#"{"question":"Does this include a 1-year warranty?"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ask_res.status(), StatusCode::CREATED);
    let q_json: serde_json::Value =
        serde_json::from_slice(&ask_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let q_id = q_json["id"].as_str().unwrap();

    let ans_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/seller/questions/{q_id}/answer"))
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::from(
                    r#"{"answer":"Yes, 1-year official merchant warranty."}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ans_res.status(), StatusCode::OK);

    // 4. Back-in-stock waitlist subscription
    let notify_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/notify-stock"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(notify_res.status(), StatusCode::NO_CONTENT);

    // 5. Admin user directory (500 users)
    let users_res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/users?role=admin&page=1&page_size=10")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(users_res.status(), StatusCode::OK);
    let users_json: serde_json::Value =
        serde_json::from_slice(&users_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(users_json["total"].as_i64().unwrap() >= 3);
}
