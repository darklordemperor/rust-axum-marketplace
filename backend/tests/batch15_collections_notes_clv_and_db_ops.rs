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
    modules::commerce::run_hygiene_cleanup_once,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

/// Batch 15 integration test:
/// 1. Buyer Shopping Collections CRUD (create -> add item -> list -> delete)
/// 2. Buyer checkout note & Seller private internal note (PATCH /api/v1/seller/orders/{id}/note)
/// 3. Read-only API Key scope guard (GET allowed -> POST/PATCH rejected with 403)
/// 4. Top VIP Buyers CLV leaderboard + Hygiene cleanup worker + Admin DB diagnostics + CSP header + Outbox lag gauge
#[tokio::test]
async fn batch15_collections_notes_scopes_clv_hygiene_and_db_status_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch15 integration test: PostgreSQL not reachable");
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
        sqlx::query_scalar("SELECT id FROM products WHERE is_active = TRUE AND stock >= 2 LIMIT 1")
            .fetch_optional(&pool)
            .await
            .unwrap();

    let (Some(buyer_id), Some(admin_id), Some(product_id)) = (buyer_id, admin_id, product_id)
    else {
        eprintln!("skipping batch15 integration test: run `cargo run --bin seed` first");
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

    // 1. Buyer Shopping Collections CRUD
    let col_create = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/collections")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Desk Setup 2026"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(col_create.status(), StatusCode::CREATED);
    assert!(col_create.headers().contains_key("content-security-policy"));
    let col_id = serde_json::from_slice::<serde_json::Value>(
        &col_create.into_body().collect().await.unwrap().to_bytes(),
    )
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let add_item = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/collections/{col_id}/items"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"product_id":"{product_id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(add_item.status(), StatusCode::NO_CONTENT);

    let list_cols = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/collections")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(list_cols.status(), StatusCode::OK);

    let del_col = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/collections/{col_id}"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_col.status(), StatusCode::NO_CONTENT);

    // 2. Checkout with buyer_note + Seller private internal note
    let co_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("idempotency-key", format!("b15-note-{}", Uuid::now_v7()))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","quantity":1}}],"buyer_note":"Gift wrap please!"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(co_res.status(), StatusCode::CREATED);
    let co_json: serde_json::Value =
        serde_json::from_slice(&co_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let order_id = co_json["orders"][0]["id"].as_str().unwrap().to_string();

    let note_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/seller/orders/{order_id}/note"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"seller_internal_note":"VIP fragile double box"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(note_res.status(), StatusCode::OK);

    // 3. Read-only API Key scope guard (GET allowed, PATCH blocked with 403)
    let ro_key_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/seller/api-keys")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"ReadOnly BI","scopes":["read:orders"]}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ro_key_res.status(), StatusCode::CREATED);
    let ro_json: serde_json::Value =
        serde_json::from_slice(&ro_key_res.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    let ro_id = ro_json["id"].as_str().unwrap().to_string();
    let ro_raw = ro_json["raw_key"].as_str().unwrap().to_string();

    let ro_get = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/orders")
                .header("x-api-key", &ro_raw)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ro_get.status(), StatusCode::OK);

    let ro_write = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/seller/orders/{order_id}/note"))
                .header("x-api-key", &ro_raw)
                .header("content-type", "application/json")
                .body(Body::from(r#"{"seller_internal_note":"blocked"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ro_write.status(), StatusCode::FORBIDDEN);

    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/v1/seller/api-keys/{ro_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;

    // 4. Top VIP Buyers CLV, Hygiene cleanup, Admin DB Status, and Prometheus Outbox Lag gauge
    let vip_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/analytics/top-buyers")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(vip_res.status(), StatusCode::OK);

    let _ = run_hygiene_cleanup_once(&pool).await.unwrap();

    let db_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/admin/db/status")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(db_res.status(), StatusCode::OK);
    let db_json: serde_json::Value =
        serde_json::from_slice(&db_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(db_json["applied_migrations"].as_i64().unwrap() >= 17);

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
    let prom_text =
        String::from_utf8(prom_res.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(prom_text.contains("marketplace_outbox_pending_gauge"));
    assert!(prom_text.contains("marketplace_outbox_oldest_pending_age_seconds"));
}
