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

/// End-to-end DB integration test for Batch 5:
/// 1. 2FA TOTP setup -> verify -> disable & active sessions list
/// 2. Shop storefront + follow/unfollow + dynamic shipping profile
/// 3. Verified-purchase review + seller reply
/// 4. Currency exchange rates endpoint
#[tokio::test]
async fn batch5_totp_storefront_shipping_reviews_and_currency_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch5 integration test: PostgreSQL not reachable");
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
    let shop_row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT id, slug FROM shops WHERE status = 'active' LIMIT 1")
            .fetch_optional(&pool)
            .await
            .unwrap();
    let product_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM products WHERE is_active = TRUE LIMIT 1")
            .fetch_optional(&pool)
            .await
            .unwrap();

    let (Some(buyer_id), Some(admin_id), Some((shop_id, shop_slug)), Some(product_id)) =
        (buyer_id, admin_id, shop_row, product_id)
    else {
        eprintln!("skipping batch5 integration test: run `cargo run --bin seed` first");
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
        config,
        metrics: Arc::new(RuntimeMetrics::new()),
    };
    let app = build_router(state);

    // 1. 2FA TOTP setup -> verify -> disable
    let setup_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/2fa/setup")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(setup_res.status(), StatusCode::OK);
    let setup_json: serde_json::Value =
        serde_json::from_slice(&setup_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let code = setup_json["current_dev_code"].as_str().unwrap();

    let verify_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/2fa/verify")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::from(format!(r#"{{"code":"{code}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(verify_res.status(), StatusCode::OK);

    let disable_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/2fa/disable")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disable_res.status(), StatusCode::OK);

    // Active sessions list
    let sess_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/sessions")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sess_res.status(), StatusCode::OK);

    // 2. Shop follow + shipping profile + public storefront
    let follow_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/shops/{shop_id}/follow"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(follow_res.status(), StatusCode::NO_CONTENT);

    let ship_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/shops/{shop_id}/shipping"))
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::from(
                    r#"{"standard_fee_cents":4500,"express_fee_cents":12000,"free_shipping_threshold_cents":150000}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ship_res.status(), StatusCode::OK);

    let sf_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/shops/{shop_slug}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sf_res.status(), StatusCode::OK);
    let sf_json: serde_json::Value =
        serde_json::from_slice(&sf_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(sf_json["follower_count"].as_i64().unwrap() >= 1);

    // 3. Enforce purchase-only review strictly (even for admin if unpurchased), then verify after purchase
    let unbought_product: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT p.id FROM products p
        WHERE p.is_active = TRUE
          AND NOT EXISTS (
            SELECT 1 FROM orders o JOIN order_items oi ON oi.order_id = o.id
            WHERE o.buyer_id = $1 AND oi.product_id = p.id
          )
        LIMIT 1
        "#,
    )
    .bind(admin_id)
    .fetch_optional(&pool)
    .await
    .unwrap();
    if let Some(unbought_id) = unbought_product {
        let denied_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/products/{unbought_id}/reviews"))
                    .header("content-type", "application/json")
                    .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                    .body(Body::from(r#"{"rating":5,"comment":"Should be denied"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied_res.status(), StatusCode::FORBIDDEN);
    }

    // Buy product_id as buyer so buyer has a verified purchase, then review + seller reply
    let buy_body = serde_json::json!({
        "items": [{ "product_id": product_id, "quantity": 1 }],
        "idempotency_key": format!("b5-rev-{}", Uuid::now_v7().simple())
    })
    .to_string();
    let buy_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::from(buy_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(buy_res.status(), StatusCode::CREATED);

    let rev_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/reviews"))
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::from(
                    r#"{"rating":5,"comment":"Batch 5 verified review test","image_url":"https://example.com/rev.jpg"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rev_res.status(), StatusCode::CREATED);
    let rev_json: serde_json::Value =
        serde_json::from_slice(&rev_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let rev_id = rev_json["id"].as_str().unwrap();

    let reply_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/seller/reviews/{rev_id}/reply"))
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::from(r#"{"reply":"Thank you for your feedback!"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply_res.status(), StatusCode::OK);

    // 4. Currency rates
    let cur_res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/currency/rates")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cur_res.status(), StatusCode::OK);
    let cur_json: serde_json::Value =
        serde_json::from_slice(&cur_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(cur_json["base"], "THB");
    assert!(cur_json["rates"]["USD"].as_f64().unwrap() > 0.0);
}
