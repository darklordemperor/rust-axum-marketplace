use std::sync::Arc;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use marketplace_api::{
    auth::create_access_token,
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

async fn test_app_with_db() -> (axum::Router, sqlx::PgPool, AppConfig) {
    let _ = dotenvy::from_filename(".env");
    let config = AppConfig::from_env();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
        .expect("connect test postgres");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");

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
        config: config.clone(),
        metrics: Arc::new(RuntimeMetrics::new()),
    };
    (build_router(state), pool, config)
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json_val)
}

#[tokio::test]
async fn batch38_cache_ratio_bloat_bookmarks_invoice_sla_tokens_and_funnel() {
    let (app, pool, config) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let admin_tok = create_access_token(
        Uuid::now_v7(),
        "admin-b38@example.com",
        "admin",
        &config.jwt_secret,
        3600,
    )
    .unwrap();

    // 1. App Cache Efficiency & 2. Bloat Candidates
    let (st, cache_eff) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/cache-efficiency",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "app cache eff: {cache_eff}");
    assert!(cache_eff["hit_rate_pct"].as_f64().is_some());

    let (st, bloat) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/db/top-bloat-candidates",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "bloat candidates: {bloat}");
    assert!(bloat.is_array());

    // Register seller & buyer
    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b38-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B38 Seller",
            "role": "seller"
        })),
    )
    .await;
    let seller_tok = seller_auth["access_token"].as_str().unwrap().to_string();

    let (_, buyer_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b38-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B38 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();
    let buyer_id = Uuid::parse_str(buyer_auth["user"]["id"].as_str().unwrap()).unwrap();

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B38 Shop {suffix}"),
            "slug": format!("b38-shop-{suffix}"),
            "description": "Batch 38 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();
    let shop_uuid = Uuid::parse_str(&shop_id).unwrap();

    // 3. Shop Bookmarks (POST -> GET -> DELETE)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/me/bookmarks",
        Some(&buyer_tok),
        Some(json!({ "shop_id": shop_id })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, bms) = send_json(
        &app,
        Method::GET,
        "/api/v1/auth/me/bookmarks",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(bms.as_array().unwrap().iter().any(|b| b["shop_id"] == shop_id));

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/auth/me/bookmarks/{shop_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Shop Shipping SLA (PUT -> GET)
    let (st, sla) = send_json(
        &app,
        Method::PUT,
        "/api/v1/seller/shop/shipping-sla",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "dispatch_sla_hours": 12,
            "cutoff_hour_local": 15
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "shipping sla: {sla}");
    assert_eq!(sla["dispatch_sla_hours"], 12);
    assert_eq!(sla["cutoff_hour_local"], 15);

    // 5. Per-Order Invoice Recipient Override
    let checkout_id = Uuid::now_v7();
    let order_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO checkouts (id, buyer_id, idempotency_key, total_cents, currency, payment_status) VALUES ($1, $2, $3, 42000, 'THB', 'paid')",
    )
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(format!("b38-idem-{suffix}"))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO orders (id, checkout_id, buyer_id, shop_id, subtotal_cents, currency, status) VALUES ($1, $2, $3, $4, 42000, 'THB', 'paid')",
    )
    .bind(order_id)
    .bind(checkout_id)
    .bind(buyer_id)
    .bind(shop_uuid)
    .execute(&pool)
    .await
    .unwrap();

    let (st, inv) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/orders/{order_id}/invoice-recipient"),
        Some(&buyer_tok),
        Some(json!({
            "invoice_recipient_name": "Acme Thailand Co., Ltd.",
            "invoice_tax_id": "0105560001234"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "invoice recipient: {inv}");
    assert_eq!(inv["invoice_tax_id"], "0105560001234");

    // 6. Refresh Tokens Summary & 7. Order Status Funnel
    let (st, rt) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/security/refresh-tokens-summary",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "refresh tokens: {rt}");
    assert!(rt["active_tokens"].as_i64().is_some());

    let (st, funnel) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/analytics/order-status-funnel",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "order status funnel: {funnel}");
    assert!(funnel.is_array());
}
