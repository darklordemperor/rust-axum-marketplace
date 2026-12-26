use std::sync::Arc;

use axum::{
    body::Body,
    http::{Request, StatusCode, header::AUTHORIZATION},
};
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

/// Proves that `SELECT ... FOR UPDATE` prevents overselling when 5 buyers race
/// concurrently for a product with stock = 1.
#[tokio::test]
async fn concurrent_checkouts_do_not_oversell_last_item() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping concurrency test: PostgreSQL not reachable");
        return;
    };

    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    // Ensure a test buyer and shop exist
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
        eprintln!("skipping concurrency test: run `cargo run --bin seed` first");
        return;
    };

    let product_id = Uuid::now_v7();
    let slug = format!("race-item-{}", product_id.simple());
    sqlx::query(
        r#"
        INSERT INTO products (id, shop_id, title, slug, description, price_cents, currency, stock)
        VALUES ($1, $2, 'Limited 1-Stock GPU', $3, 'Concurrency test item', 100000, 'THB', 1)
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

    let mut handles = Vec::new();
    for i in 0..5 {
        let app = build_router(state.clone());
        let tok = token.clone();
        handles.push(tokio::spawn(async move {
            let body = serde_json::json!({
                "items": [{ "product_id": product_id, "quantity": 1 }],
                "idempotency_key": format!("race-{}-{}", product_id.simple(), i)
            })
            .to_string();

            let req = Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header("content-type", "application/json")
                .header(AUTHORIZATION, format!("Bearer {tok}"))
                .body(Body::from(body))
                .unwrap();

            app.oneshot(req).await.unwrap().status()
        }));
    }

    let mut created = 0;
    let mut conflicts = 0;
    for h in handles {
        match h.await.unwrap() {
            StatusCode::CREATED => created += 1,
            StatusCode::CONFLICT => conflicts += 1,
            other => panic!("unexpected status in concurrency race: {other}"),
        }
    }

    let remaining_stock: i32 = sqlx::query_scalar("SELECT stock FROM products WHERE id = $1")
        .bind(product_id)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Clean up test product (orders cascade via checkout cleanup if needed; leave product archived)
    let _ = sqlx::query("UPDATE products SET is_active = FALSE WHERE id = $1")
        .bind(product_id)
        .execute(&pool)
        .await;

    assert_eq!(created, 1, "exactly 1 buyer should win the last item");
    assert_eq!(conflicts, 4, "the other 4 buyers must receive 409 Conflict");
    assert_eq!(remaining_stock, 0, "stock must never go negative");
}
