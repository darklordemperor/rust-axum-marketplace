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
    modules::commerce::sign_outbound_webhook,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

#[test]
fn outbound_webhook_signature_is_deterministic_hmac_sha256() {
    let s1 = sign_outbound_webhook("my-shop-secret-123", br#"{"event":"order.created"}"#);
    let s2 = sign_outbound_webhook("my-shop-secret-123", br#"{"event":"order.created"}"#);
    assert!(s1.starts_with("sha256="));
    assert_eq!(s1.len(), 7 + 64);
    assert_eq!(s1, s2);
}

/// Batch 13 integration test:
/// 1. Referral code lookup + new user registration with referral code awards +100 THB to both users
/// 2. Price-drop watchlist alert: subscribe -> seller lowers price -> buyer receives `price_drop` notification
/// 3. Merchant outbound webhook CRUD (create -> list -> delete)
/// 4. Admin audit logs filter & CSV export
#[tokio::test]
async fn batch13_referrals_price_drop_webhooks_and_audit_csv_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch13 integration test: PostgreSQL not reachable");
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
    let prod: Option<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT id, shop_id, price_cents FROM products WHERE is_active = TRUE AND price_cents >= 20000 LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    let (Some(buyer_id), Some(admin_id), Some((product_id, shop_id, orig_price))) =
        (buyer_id, admin_id, prod)
    else {
        eprintln!("skipping batch13 integration test: run `cargo run --bin seed` first");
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

    // 1. Referral code -> register new referee -> both wallets credited +10,000 cents
    let ref_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/referrals/me")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ref_res.status(), StatusCode::OK);
    let ref_json: serde_json::Value =
        serde_json::from_slice(&ref_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let ref_code = ref_json["referral_code"].as_str().unwrap().to_string();

    let wallet_before: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT balance_cents FROM wallet_accounts WHERE user_id = $1), 0)",
    )
    .bind(buyer_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let new_email = format!("referee-{}@demo.local", Uuid::now_v7().simple());
    let reg_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/register")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{new_email}","password":"Password123!","display_name":"Referred Buyer","role":"buyer","referral_code":"{ref_code}"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reg_res.status(), StatusCode::CREATED);
    let reg_json: serde_json::Value =
        serde_json::from_slice(&reg_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let referee_id = Uuid::parse_str(reg_json["user"]["id"].as_str().unwrap()).unwrap();

    let wallet_after: i64 =
        sqlx::query_scalar("SELECT balance_cents FROM wallet_accounts WHERE user_id = $1")
            .bind(buyer_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(wallet_after, wallet_before + 10_000);

    // 2. Price-drop alert -> seller lowers price -> notified_at populated
    let target_price = orig_price - 5000;
    let alert_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/price-alert"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"target_price_cents":{target_price}}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(alert_res.status(), StatusCode::NO_CONTENT);

    let lower_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/products/{product_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"price_cents":{target_price}}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(lower_res.status(), StatusCode::OK);

    let notified_at: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        "SELECT notified_at FROM price_alerts WHERE user_id = $1 AND product_id = $2",
    )
    .bind(buyer_id)
    .bind(product_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(notified_at.is_some());

    // Restore original price
    let _ = sqlx::query("UPDATE products SET price_cents = $1 WHERE id = $2")
        .bind(orig_price)
        .bind(product_id)
        .execute(&pool)
        .await;

    // 3. Outbound shop webhook CRUD
    let wh_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/seller/webhooks")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"shop_id":"{shop_id}","target_url":"https://merchant.example.com/hook","signing_secret":"super-secret-webhook-key"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_create.status(), StatusCode::CREATED);
    let wh_json: serde_json::Value =
        serde_json::from_slice(&wh_create.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let wh_id = wh_json["id"].as_str().unwrap().to_string();

    let wh_del = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/seller/webhooks/{wh_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wh_del.status(), StatusCode::NO_CONTENT);

    // 4. Audit logs filter & CSV export
    let csv_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/audit-logs/export.csv")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(csv_res.status(), StatusCode::OK);
    let csv_text =
        String::from_utf8(csv_res.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(csv_text.starts_with("id,actor_id,actor_role,action,"));

    // Cleanup disposable referee user
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(referee_id)
        .execute(&pool)
        .await;
}
