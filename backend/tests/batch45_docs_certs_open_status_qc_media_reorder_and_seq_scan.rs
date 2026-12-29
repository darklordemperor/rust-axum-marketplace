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
use uuid::Uuid;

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
async fn batch45_docs_certs_open_status_qc_media_space_reorder_and_seq_scan() {
    let (app, pool) = test_app_with_db().await;
    let suffix = &Uuid::now_v7().simple().to_string()[22..];

    let (_, admin_reg) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b45-admin-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B45 Admin",
            "role": "buyer"
        })),
    )
    .await;
    let admin_id = Uuid::parse_str(admin_reg["user"]["id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(admin_id)
        .execute(&pool)
        .await
        .unwrap();
    let (_, admin_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({
            "email": format!("b45-admin-{suffix}@example.com"),
            "password": "Password123!"
        })),
    )
    .await;
    let admin_tok = admin_login["access_token"].as_str().unwrap().to_string();

    let (_, seller_auth) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/register",
        None,
        Some(json!({
            "email": format!("b45-seller-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B45 Seller",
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
            "email": format!("b45-buyer-{suffix}@example.com"),
            "password": "Password123!",
            "display_name": "B45 Buyer",
            "role": "buyer"
        })),
    )
    .await;
    let buyer_tok = buyer_auth["access_token"].as_str().unwrap().to_string();

    let (_, shop) = send_json(
        &app,
        Method::POST,
        "/api/v1/shops",
        Some(&seller_tok),
        Some(json!({
            "name": format!("B45 Shop {suffix}"),
            "slug": format!("b45-shop-{suffix}"),
            "description": "Batch 45 shop"
        })),
    )
    .await;
    let shop_id = shop["id"].as_str().unwrap().to_string();

    let cat_id: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (_, cert_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B45 Smart Air Purifier {suffix}"),
            "slug": format!("b45-air-{suffix}"),
            "description": "HEPA H13 smart air purifier",
            "price_cents": 599000,
            "currency": "THB",
            "stock": 2
        })),
    )
    .await;
    let prod_id = cert_prod["id"].as_str().unwrap().to_string();

    let (_, plain_prod) = send_json(
        &app,
        Method::POST,
        "/api/v1/products",
        Some(&seller_tok),
        Some(json!({
            "shop_id": shop_id,
            "category_id": cat_id,
            "title": format!("B45 Replacement Filter {suffix}"),
            "slug": format!("b45-flt-{suffix}"),
            "description": "Generic pre-filter pad",
            "price_cents": 49000,
            "currency": "THB",
            "stock": 50
        })),
    )
    .await;
    let plain_id = plain_prod["id"].as_str().unwrap().to_string();

    // 1. Product Documents POST -> GET -> DELETE
    let (st, doc) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/products/{prod_id}/documents"),
        Some(&seller_tok),
        Some(json!({
            "doc_type": "manual",
            "title": "User Manual TH/EN",
            "file_url": "https://cdn.example.com/docs/b45-manual.pdf"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "add doc: {doc}");
    let doc_id = doc["id"].as_str().unwrap().to_string();

    let (st, docs) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products/{prod_id}/documents"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(docs.as_array().unwrap().len(), 1);

    // 2. Product Certifications PUT -> GET
    let (st, certs) = send_json(
        &app,
        Method::PUT,
        &format!("/api/v1/seller/products/{prod_id}/certifications"),
        Some(&seller_tok),
        Some(json!({
            "certifications": [
                {
                    "cert_code": "TISI-1985",
                    "issuer": "TISI Thailand",
                    "certificate_number": "TH-2026-9988",
                    "verified_until": "2028-12-31"
                }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "certs: {certs}");
    assert_eq!(certs.as_array().unwrap().len(), 1);
    assert_eq!(certs[0]["cert_code"], "TISI-1985");

    // 3. Catalog Filters: ?has_certifications=true & ?has_documents=true
    let (st, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/products?q={suffix}&has_certifications=true&has_documents=true"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "filtered catalog: {filtered}");
    let items = filtered["items"].as_array().unwrap();
    assert!(items.iter().any(|p| p["id"] == prod_id));
    assert!(!items.iter().any(|p| p["id"] == plain_id));

    // Delete doc after filter check
    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/seller/products/{prod_id}/documents/{doc_id}"),
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 4. Shop Real-Time Operating Status Snapshot
    let (st, open_st) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/shops/{shop_id}/open-status"),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "open status: {open_st}");
    assert_eq!(open_st["is_open_now"], true);
    assert_eq!(open_st["status_reason"], "open");

    // 5. Order Pre-Shipment QC Media POST -> GET
    let (st, co) = send_json(
        &app,
        Method::POST,
        "/api/v1/checkouts",
        Some(&buyer_tok),
        Some(json!({
            "items": [{ "product_id": prod_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "checkout: {co}");
    let order_id = co["orders"][0]["id"].as_str().unwrap().to_string();

    let (st, qc) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/seller/orders/{order_id}/qc-media"),
        Some(&seller_tok),
        Some(json!({
            "media_url": "https://cdn.example.com/qc/b45-seal.jpg",
            "media_kind": "photo",
            "inspector_note": "Factory seal intact, serial verified"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "qc media: {qc}");
    assert_eq!(qc["media_kind"], "photo");

    let (st, buyer_qc) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/orders/{order_id}/qc-media"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(buyer_qc["media_url"], "https://cdn.example.com/qc/b45-seal.jpg");

    // 6. Buyer Saved Space / Room Fit Presets POST -> GET -> DELETE
    let (st, sp) = send_json(
        &app,
        Method::POST,
        "/api/v1/account/space-presets",
        Some(&buyer_tok),
        Some(json!({
            "label": "Bedroom Corner",
            "width_cm": 45.0,
            "depth_cm": 40.0,
            "height_cm": 80.0,
            "notes": "Near power outlet"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "space preset: {sp}");
    let sp_id = sp["id"].as_str().unwrap().to_string();

    let (st, sps) = send_json(
        &app,
        Method::GET,
        "/api/v1/account/space-presets",
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sps.as_array().unwrap().len(), 1);

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/account/space-presets/{sp_id}"),
        Some(&buyer_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // 7. Seller Low-Stock Reorder Planning Report
    let (st, plan) = send_json(
        &app,
        Method::GET,
        "/api/v1/seller/analytics/reorder-plan",
        Some(&seller_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "reorder plan: {plan}");
    assert!(
        plan.as_array()
            .unwrap()
            .iter()
            .any(|r| r["product_id"] == prod_id && r["suggested_reorder_qty"].as_i64().unwrap() > 0)
    );

    // 8. PostgreSQL 18 Seq-Scan vs Index-Scan Audit (Admin)
    let (st, seq_audit) = send_json(
        &app,
        Method::GET,
        "/api/v1/admin/infra/db-seq-scan-audit",
        Some(&admin_tok),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "seq scan audit: {seq_audit}");
    assert!(!seq_audit.as_array().unwrap().is_empty());
}
