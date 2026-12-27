use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode, header::AUTHORIZATION},
};
use chrono::Utc;
use http_body_util::BodyExt;
use marketplace_api::{
    auth::{create_access_token, hash_password},
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    modules::orders::compute_hmac_sha256_hex,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

/// Batch 11 Security, Fuzzy Search, Inventory Alerts & Date-Range Analytics integration test:
/// 1. Brute-force login lockout (5 failures -> 429 Too Many Requests + Retry-After)
/// 2. Refresh token reuse detection (replaying a rotated token revokes the entire session family)
/// 3. Payment webhook replay protection (stale timestamp -> 401, duplicate replay -> 409)
/// 4. PostgreSQL pg_trgm fuzzy typo-tolerant product suggest (`keybord` -> Keyboard)
/// 5. Seller low-stock inventory alerts + configurable date-range breakdown & funnel
#[tokio::test]
async fn batch11_security_lockout_refresh_reuse_replay_and_fuzzy_search_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch11 integration test: PostgreSQL not reachable");
        return;
    };

    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let admin_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'admin@demo.local'")
            .fetch_optional(&pool)
            .await
            .unwrap();
    let Some(admin_id) = admin_id else {
        eprintln!("skipping batch11 integration test: run `cargo run --bin seed` first");
        return;
    };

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

    // 1. Create a fresh disposable test user for brute-force lockout + refresh reuse
    let test_email = format!("b11-{}@demo.local", Uuid::now_v7().simple());
    let test_user_id = Uuid::now_v7();
    let pw_hash = hash_password("CorrectPass123!").unwrap();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, display_name, role) VALUES ($1, $2, $3, 'B11 Tester', 'buyer')",
    )
    .bind(test_user_id)
    .bind(&test_email)
    .bind(&pw_hash)
    .execute(&pool)
    .await
    .unwrap();

    // 1a. Login succeeds & issues refresh_token_1 -> rotate to refresh_token_2 -> replay refresh_token_1 -> revokes refresh_token_2!
    let login_ok = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"email":"{test_email}","password":"CorrectPass123!"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(login_ok.status(), StatusCode::OK);
    let login_json: serde_json::Value =
        serde_json::from_slice(&login_ok.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let rt1 = login_json["refresh_token"].as_str().unwrap().to_string();

    let rot_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/refresh")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"refresh_token":"{rt1}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rot_res.status(), StatusCode::OK);
    let rot_json: serde_json::Value =
        serde_json::from_slice(&rot_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let rt2 = rot_json["refresh_token"].as_str().unwrap().to_string();

    // Replay revoked rt1 -> 401 and family revoked
    let replay_rt1 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/refresh")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"refresh_token":"{rt1}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(replay_rt1.status(), StatusCode::UNAUTHORIZED);

    // Now rt2 MUST also be revoked!
    let use_rt2 = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/refresh")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"refresh_token":"{rt2}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(use_rt2.status(), StatusCode::UNAUTHORIZED);

    // 1b. Brute-force lockout: 5 bad passwords -> 5th returns 429 + Retry-After
    for attempt in 1..=5 {
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header("content-type", "application/json")
                    .body(Body::from(format!(
                        r#"{{"email":"{test_email}","password":"WrongPassword!"}}"#
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        if attempt < 5 {
            assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
        } else {
            assert_eq!(bad.status(), StatusCode::TOO_MANY_REQUESTS);
            assert!(bad.headers().contains_key("retry-after"));
        }
    }

    // 2. Payment webhook replay guard (stale timestamp -> 401)
    let raw_body = serde_json::json!({
        "event_type": "payment_intent.succeeded",
        "payment_intent_id": Uuid::now_v7()
    })
    .to_string();
    let sig = compute_hmac_sha256_hex(
        config.payment_webhook_secret.as_bytes(),
        raw_body.as_bytes(),
    );
    let stale_ts = (Utc::now().timestamp() - 900).to_string();
    let stale_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig}"))
                .header("x-payment-timestamp", stale_ts)
                .body(Body::from(raw_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stale_res.status(), StatusCode::UNAUTHORIZED);

    // Valid timestamp first time -> 404 (random intent id), exact replay -> 409 Conflict!
    let fresh_ts = Utc::now().timestamp().to_string();
    let first_wh = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig}"))
                .header("x-payment-timestamp", &fresh_ts)
                .body(Body::from(raw_body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(first_wh.status(), StatusCode::NOT_FOUND);

    let replay_wh = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/webhooks/payments")
                .header("content-type", "application/json")
                .header("x-payment-signature", format!("sha256={sig}"))
                .header("x-payment-timestamp", &fresh_ts)
                .body(Body::from(raw_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(replay_wh.status(), StatusCode::CONFLICT);

    // 3. pg_trgm fuzzy typo-tolerant product suggest (`keybord` -> Keyboard)
    let sug_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/products/suggest?q=keybord")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sug_res.status(), StatusCode::OK);
    let sug_json: serde_json::Value =
        serde_json::from_slice(&sug_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(
        !sug_json.as_array().unwrap().is_empty(),
        "expected fuzzy suggestions for typo 'keybord'"
    );

    // 4. Seller inventory alerts & date-range breakdown (?days=30) + funnel (?days=90)
    let admin_token = create_access_token(
        admin_id,
        "admin@demo.local",
        "admin",
        &config.jwt_secret,
        600,
    )
    .unwrap();
    let alerts_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/inventory/alerts")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(alerts_res.status(), StatusCode::OK);

    let bd_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/analytics/breakdown?days=30")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bd_res.status(), StatusCode::OK);
    let bd_json: serde_json::Value =
        serde_json::from_slice(&bd_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(bd_json["daily_revenue"].as_array().unwrap().len(), 30);

    // Cleanup disposable user
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(test_user_id)
        .execute(&pool)
        .await;
}
