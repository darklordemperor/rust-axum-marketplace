use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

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
        resilience::{CircuitBreaker, compute_backoff_secs},
        singleflight::Singleflight,
        storage::ObjectStorage,
    },
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use tower::ServiceExt;
use uuid::Uuid;

#[test]
fn production_config_validation_rejects_default_secrets_and_wildcard_cors() {
    let mut cfg = AppConfig::from_env();
    cfg.app_env = "production".to_string();
    cfg.cors_allowed_origins = vec!["*".to_string()];

    let errs = cfg.validate().expect_err("default prod config must fail");
    assert!(errs.len() >= 3, "expected 3+ validation errors, got {errs:?}");

    cfg.jwt_secret = "a-very-strong-production-jwt-secret-key-at-least-32-bytes".to_string();
    cfg.payment_webhook_secret = "prod-webhook-secret-key-24plus-chars".to_string();
    cfg.cors_allowed_origins = vec!["https://shop.example.com".to_string()];
    assert!(cfg.validate().is_ok());
}

#[test]
fn circuit_breaker_transitions_closed_open_half_open_closed() {
    let cb = CircuitBreaker::new("test-kafka", 2, Duration::from_millis(25));
    assert_eq!(cb.state_label(), "closed");
    assert!(cb.allow_request());

    cb.record_failure();
    assert_eq!(cb.state_label(), "closed");
    cb.record_failure();
    assert_eq!(cb.state_label(), "open");
    assert!(!cb.allow_request());

    std::thread::sleep(Duration::from_millis(35));
    assert!(cb.allow_request());
    assert_eq!(cb.state_label(), "half_open");

    cb.record_success();
    assert_eq!(cb.state_label(), "closed");
    assert!(cb.allow_request());
}

#[test]
fn exponential_backoff_grows_and_caps_at_300_seconds() {
    assert_eq!(compute_backoff_secs(1), 2);
    assert_eq!(compute_backoff_secs(2), 4);
    assert_eq!(compute_backoff_secs(5), 32);
    assert_eq!(compute_backoff_secs(10), 300);
    assert_eq!(compute_backoff_secs(20), 300);
}

#[tokio::test]
async fn singleflight_coalesces_concurrent_cache_misses_into_one_execution() {
    let sf = Singleflight::<String>::new();
    let executions = Arc::new(AtomicUsize::new(0));

    let mut handles = Vec::new();
    for _ in 0..8 {
        let sf_clone = sf.clone();
        let exec_clone = executions.clone();
        handles.push(tokio::spawn(async move {
            sf_clone
                .run("hot-catalog-key", || async move {
                    exec_clone.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Ok("catalog-payload".to_string())
                })
                .await
                .unwrap()
        }));
    }

    let mut coalesced_count = 0usize;
    for h in handles {
        let (val, coalesced) = h.await.unwrap();
        assert_eq!(val, "catalog-payload");
        if coalesced {
            coalesced_count += 1;
        }
    }

    assert_eq!(executions.load(Ordering::SeqCst), 1);
    assert_eq!(coalesced_count, 7);
}

#[tokio::test]
async fn health_probes_prometheus_metrics_and_production_dev_guards_work() {
    let mut config = AppConfig::from_env();
    config.app_env = "production".to_string();
    config.jwt_secret = "a-very-strong-production-jwt-secret-key-at-least-32-bytes".to_string();
    config.payment_webhook_secret = "prod-webhook-secret-key-24plus-chars".to_string();

    let metrics = Arc::new(RuntimeMetrics::new());
    let state = AppState {
        db: None,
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
        metrics: metrics.clone(),
        config: config.clone(),
    };
    let app = build_router(state);

    // 1. /health/live is always 200 OK even when DB is disconnected
    let live_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(live_res.status(), StatusCode::OK);

    // 2. /health/ready returns 503 when DB is down or draining
    let ready_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready_res.status(), StatusCode::SERVICE_UNAVAILABLE);

    // 3. Dev-only endpoints are blocked in production (403 Forbidden)
    let token = create_access_token(
        Uuid::now_v7(),
        "buyer@example.com",
        "buyer",
        &config.jwt_secret,
        300,
    )
    .unwrap();
    let sim_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/dev/payments/{}/simulate", Uuid::now_v7()))
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"outcome":"succeeded"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sim_res.status(), StatusCode::FORBIDDEN);

    let topup_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/wallet/topup")
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"amount_cents":10000}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(topup_res.status(), StatusCode::FORBIDDEN);

    // 4. Prometheus metrics expose Batch 9 resilience & pool telemetry
    let prom_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/metrics/prometheus")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prom_res.status(), StatusCode::OK);
    let prom_body =
        String::from_utf8(prom_res.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(prom_body.contains("marketplace_db_pool_connections"));
    assert!(prom_body.contains("marketplace_outbox_dead_letter_total"));
    assert!(prom_body.contains("marketplace_cache_singleflight_coalesced_total"));
    assert!(prom_body.contains("marketplace_load_shed_total"));
}
