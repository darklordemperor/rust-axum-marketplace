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
    modules::orders::compute_hmac_sha256_hex,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

/// End-to-end DB integration test for Batch 3:
/// 1. Payment-intent checkout -> pending_payment
/// 2. Signed HMAC webhook -> paid (idempotent replay)
/// 3. Failed payment webhook -> stock released
/// 4. Cursor pagination on catalog & orders
#[tokio::test]
async fn payment_intent_webhook_and_cursor_pagination_work_end_to_end() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch3 integration test: PostgreSQL not reachable");
        return;
    };

    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let buyer_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'buyer@demo.local'")
            .fetch_optional(&pool)
            .await
            .unwrap();
    let shop_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM shops WHERE slug = 'bangkok-tech-hub'")
            .fetch_optional(&pool)
            .await
            .unwrap();

    let (Some(buyer_id), Some(shop_id)) = (buyer_id, shop_id) else {
        eprintln!("skipping batch3 integration test: run `cargo run --bin seed` first");
        return;
    };

    let product_id = Uuid::now_v7();
    let slug = format!("pi-test-{}", product_id.simple());
    sqlx::query(
        r#"
        INSERT INTO products (id, shop_id, title, slug, description, price_cents, currency, stock)
        VALUES ($1, $2, 'Webhook Test Keyboard', $3, 'Batch 3 integration test', 250000, 'THB', 5)
        "#,
    )
    .bind(product_id)
    .bind(shop_id)
    .bind(&slug)
    .execute(&pool)
    .await
    .unwrap();

    let token = create_access_token(
        buyer_id,
        "buyer@demo.local",
        "buyer",
        &config.jwt_secret,
        600,
    )
    .unwrap();

    let webhook_secret = config.payment_webhook_secret.clone();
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

    // 1. Create checkout in "intent" mode
    let checkout_body = serde_json::json!({
        "items": [{ "product_id": product_id, "quantity": 2 }],
        "payment_mode": "intent",
        "idempotency_key": format!("pi-ok-{}", product_id.simple())
    })
    .to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(checkout_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let checkout_json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(checkout_json["payment_status"], "pending");
    let pi_id = checkout_json["payment_intent_id"].as_str().unwrap();
    assert!(checkout_json["payment_client_secret"].as_str().is_some());

    // 2. Reject unsigned webhook
    let hook_body = serde_json::json!({
        "event_type": "payment_intent.succeeded",
        "payment_intent_id": pi_id,
        "external_ref": "ch_test_001"
    })
    .to_string();
    let bad_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", "sha256=deadbeef")
                .body(Body::from(hook_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_res.status(), StatusCode::UNAUTHORIZED);

    // 3. Accept HMAC-signed webhook + verify idempotent replay
    let sig = compute_hmac_sha256_hex(webhook_secret.as_bytes(), hook_body.as_bytes());
    let ok_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig}"))
                .body(Body::from(hook_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_res.status(), StatusCode::OK);
    let ok_json: serde_json::Value =
        serde_json::from_slice(&ok_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(ok_json["status"], "succeeded");
    assert_eq!(ok_json["already_processed"], false);

    let replay_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig}"))
                .body(Body::from(hook_body))
                .unwrap(),
        )
        .await
        .unwrap();
    let replay_json: serde_json::Value =
        serde_json::from_slice(&replay_res.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(replay_json["already_processed"], true);

    // 4. Failed payment intent releases reserved stock
    let fail_checkout = serde_json::json!({
        "items": [{ "product_id": product_id, "quantity": 2 }],
        "payment_mode": "intent",
        "idempotency_key": format!("pi-fail-{}", product_id.simple())
    })
    .to_string();
    let res2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(fail_checkout))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res2.status(), StatusCode::CREATED);
    let c2: serde_json::Value =
        serde_json::from_slice(&res2.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let pi2 = c2["payment_intent_id"].as_str().unwrap();

    let fail_hook = serde_json::json!({
        "event_type": "payment_intent.failed",
        "payment_intent_id": pi2
    })
    .to_string();
    let sig2 = compute_hmac_sha256_hex(webhook_secret.as_bytes(), fail_hook.as_bytes());
    let fail_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig2}"))
                .body(Body::from(fail_hook))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(fail_res.status(), StatusCode::OK);

    // Original stock was 5, first checkout took 2, second took 2 and failed -> restored to 3
    let stock_after: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stock_after, 3);

    // 5. Verify cursor pagination on orders
    let orders_res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/orders?limit=1")
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(orders_res.status(), StatusCode::OK);
    assert!(orders_res.headers().contains_key("x-next-cursor"));

    let _ = sqlx::query("UPDATE products SET is_active = FALSE WHERE id = $1")
        .bind(product_id)
        .execute(&pool)
        .await;
}
