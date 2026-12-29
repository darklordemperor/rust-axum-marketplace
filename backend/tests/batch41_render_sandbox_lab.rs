use std::sync::Arc;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use marketplace_api::{
    build_router,
    config::AppConfig,
    infra::{mailer::Mailer, storage::ObjectStorage},
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

async fn test_app_with_db() -> (axum::Router, sqlx::PgPool) {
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
        config,
        metrics: Arc::new(RuntimeMetrics::new()),
    };
    (build_router(state), pool)
}

async fn send_req(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    let req = if let Some(b) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        builder.body(Body::from(b.to_string())).unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn batch41_render_sandbox_isr_ssr_streaming_fragments_islands_and_config() {
    let (app, pool) = test_app_with_db().await;

    // 1. Configurable Render Lab Policy (GET -> PUT)
    let (st, _, raw) = send_req(&app, Method::GET, "/api/v1/render-lab/config", None).await;
    assert_eq!(st, StatusCode::OK);
    let cfg: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(cfg["config"]["categories"], "isr");

    let (st, _, raw) = send_req(
        &app,
        Method::PUT,
        "/api/v1/render-lab/config",
        Some(json!({
            "categories": "isr",
            "product_detail": "streaming_ssr",
            "shop_storefront": "ssr",
            "catalog_search": "html_fragment",
            "flash_sales": "islands",
            "orders_console": "csr",
            "isr_ttl_secs": 45,
            "stream_chunk_delay_ms": 10
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "put config: {raw}");
    let updated: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(updated["config"]["product_detail"], "streaming_ssr");
    assert_eq!(updated["config"]["isr_ttl_secs"], 45);

    // 2. ISR Categories (MISS -> HIT -> Revalidate -> MISS)
    let (st, hdr1, html1) = send_req(&app, Method::GET, "/render/isr/categories", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr1.get("x-render-mode").unwrap(), "isr");
    assert_eq!(hdr1.get("x-cache").unwrap(), "MISS");
    assert!(html1.contains("Category Directory (ISR)"));

    let (st, hdr2, _) = send_req(&app, Method::GET, "/render/isr/categories", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr2.get("x-cache").unwrap(), "HIT");

    let (st, _, _) = send_req(&app, Method::POST, "/api/v1/render-lab/revalidate", None).await;
    assert_eq!(st, StatusCode::OK);

    let (st, hdr3, _) = send_req(&app, Method::GET, "/render/isr/categories", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr3.get("x-cache").unwrap(), "MISS");

    // Pick a seeded product & shop slug
    let prod_slug: String =
        sqlx::query_scalar("SELECT slug FROM products WHERE is_active = TRUE LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    let shop_slug: String = sqlx::query_scalar("SELECT slug FROM shops LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    // 3. SSR Product & Shop
    let (st, hdr, html) = send_req(
        &app,
        Method::GET,
        &format!("/render/ssr/products/{prod_slug}"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr.get("x-render-mode").unwrap(), "ssr");
    assert!(html.contains("application/ld+json"));
    assert!(html.contains("og:title"));

    let (st, hdr, html) = send_req(
        &app,
        Method::GET,
        &format!("/render/ssr/shops/{shop_slug}"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr.get("x-render-mode").unwrap(), "ssr");
    assert!(html.contains("Storefront"));

    // 4. Streaming SSR Product
    let (st, hdr, html) = send_req(
        &app,
        Method::GET,
        &format!("/render/stream/products/{prod_slug}?delay_ms=5"),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr.get("x-render-mode").unwrap(), "streaming-ssr");
    assert!(html.contains("CHUNK 1"));
    assert!(html.contains("CHUNK 2"));
    assert!(html.contains("CHUNK 3"));

    // 5. HTML-over-the-Wire Fragment
    let (st, hdr, frag) =
        send_req(&app, Method::GET, "/render/fragments/products?limit=4", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr.get("x-render-mode").unwrap(), "html-fragment");
    assert!(frag.contains("data-fragment=\"catalog-products\""));

    // 6. Islands Architecture Flash Sales
    let (st, hdr, isl) = send_req(&app, Method::GET, "/render/islands/flash-sales", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(hdr.get("x-render-mode").unwrap(), "islands");
    assert!(isl.contains("data-island=\"countdown\""));
}
