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
    infra::{
        mailer::Mailer,
        risk::{CheckoutRiskInput, assess_checkout_risk},
        storage::ObjectStorage,
    },
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

#[test]
fn checkout_risk_engine_flags_high_value_velocity_and_allows_normal_orders() {
    let normal = assess_checkout_risk(&CheckoutRiskInput {
        total_cents: 120_000,
        item_count: 2,
        orders_last_10m: 0,
        account_age_hours: 720,
    });
    assert!(!normal.flagged);
    assert_eq!(normal.score, 0);

    let risky = assess_checkout_risk(&CheckoutRiskInput {
        total_cents: 6_000_000,
        item_count: 30,
        orders_last_10m: 6,
        account_age_hours: 2,
    });
    assert!(risky.flagged);
    assert_eq!(risky.score, 100);
    assert!(risky.reasons.contains(&"very_high_order_value"));
    assert!(risky.reasons.contains(&"high_order_velocity_10m"));
}

/// Batch 14 integration test:
/// 1. Digital Gift Card issue -> atomic redeem to wallet -> double-redeem rejected (409)
/// 2. B2B Merchant API Key (`X-Api-Key`) create -> authenticates without JWT -> revoke -> 401
/// 3. Outbound Webhook Test Ping logs `webhook_deliveries` row -> GET /deliveries returns it
/// 4. `GET /api/v1/orders/buy-again` & `GET /api/v1/products/trending`
#[tokio::test]
async fn batch14_gift_cards_api_keys_webhook_deliveries_buy_again_and_trending_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch14 integration test: PostgreSQL not reachable");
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
    let shop_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM shops LIMIT 1")
        .fetch_optional(&pool)
        .await
        .unwrap();

    let (Some(buyer_id), Some(admin_id), Some(shop_id)) = (buyer_id, admin_id, shop_id) else {
        eprintln!("skipping batch14 integration test: run `cargo run --bin seed` first");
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

    // 1. Gift Card issue -> redeem -> double-redeem rejected (409)
    let wallet_before: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT balance_cents FROM wallet_accounts WHERE user_id = $1), 0)",
    )
    .bind(buyer_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let gc_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/gift-cards")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"amount_cents":25000}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gc_create.status(), StatusCode::CREATED);
    let gc_json: serde_json::Value =
        serde_json::from_slice(&gc_create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let gc_code = gc_json["code"].as_str().unwrap().to_string();

    let gc_redeem1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/gift-cards/redeem")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"code":"{gc_code}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gc_redeem1.status(), StatusCode::OK);
    let gc_wallet: serde_json::Value =
        serde_json::from_slice(&gc_redeem1.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    assert_eq!(gc_wallet["balance_cents"].as_i64().unwrap(), wallet_before + 25_000);

    let gc_redeem2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/gift-cards/redeem")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"code":"{gc_code}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gc_redeem2.status(), StatusCode::CONFLICT);

    // 2. B2B Merchant API Key create -> authenticate via X-Api-Key (no JWT!) -> revoke -> 401
    let key_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/seller/api-keys")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Batch14 ERP Sync"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(key_res.status(), StatusCode::CREATED);
    let key_json: serde_json::Value =
        serde_json::from_slice(&key_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let key_id = key_json["id"].as_str().unwrap().to_string();
    let raw_key = key_json["raw_key"].as_str().unwrap().to_string();
    assert!(raw_key.starts_with("mk_live_"));

    let via_apikey = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/orders")
                .header("x-api-key", &raw_key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(via_apikey.status(), StatusCode::OK);

    let rev_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/seller/api-keys/{key_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rev_res.status(), StatusCode::NO_CONTENT);

    let after_revoke = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/orders")
                .header("x-api-key", &raw_key)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);

    // 3. Outbound Webhook Test Ping logs delivery & GET /deliveries returns it
    let wh_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/seller/webhooks")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"shop_id":"{shop_id}","target_url":"http://127.0.0.1:1/unreachable","signing_secret":"batch14-webhook-secret"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_create.status(), StatusCode::CREATED);
    let wh_id = serde_json::from_slice::<serde_json::Value>(
        &wh_create.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let ping_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/seller/webhooks/{wh_id}/test"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ping_res.status(), StatusCode::OK);

    let deliv_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/seller/webhooks/{wh_id}/deliveries"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deliv_res.status(), StatusCode::OK);
    let deliv_json: serde_json::Value =
        serde_json::from_slice(&deliv_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(deliv_json.as_array().unwrap().len(), 1);

    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/seller/webhooks/{wh_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;

    // 4. Buy Again & Trending Products
    let ba_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/orders/buy-again")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ba_res.status(), StatusCode::OK);

    let tr_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/products/trending")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tr_res.status(), StatusCode::OK);
    let tr_json: serde_json::Value =
        serde_json::from_slice(&tr_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(!tr_json.as_array().unwrap().is_empty());
}
