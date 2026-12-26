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
    modules::catalog::escape_csv_cell,
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

#[test]
fn csv_escape_neutralizes_formulas_and_quotes_commas() {
    assert_eq!(escape_csv_cell("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");
    assert_eq!(escape_csv_cell("+1234"), "'+1234");
    assert_eq!(escape_csv_cell("-100"), "'-100");
    assert_eq!(escape_csv_cell("@SUM(A1:A2)"), "'@SUM(A1:A2)");
    assert_eq!(
        escape_csv_cell("Coffee, \"Dark\" Roast"),
        "\"Coffee, \"\"Dark\"\" Roast\""
    );
}

/// Batch 8 end-to-end integration test:
/// 1. Seller Q&A inbox + answer notifies buyer
/// 2. Back-in-stock auto-alert when seller restocks from 0 -> >0
/// 3. Seller ship with carrier + tracking number hydrated on OrderDto
/// 4. Return approval credits buyer wallet balance
/// 5. Seller Orders & Products CSV exports
/// 6. Admin self-suspend guard, user suspend/unsuspend login block, and shop verify badge
#[tokio::test]
async fn batch8_qa_restock_tracking_refund_csv_and_admin_governance_work() {
    let config = AppConfig::from_env();
    let Ok(pool) = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await
    else {
        eprintln!("skipping batch8 integration test: PostgreSQL not reachable");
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
    let prod_row: Option<(Uuid, Uuid, String, i32)> = sqlx::query_as(
        "SELECT p.id, p.shop_id, s.slug, p.stock FROM products p JOIN shops s ON s.id = p.shop_id WHERE p.is_active = TRUE AND p.stock >= 2 LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    let (Some(buyer_id), Some(admin_id), Some((product_id, shop_id, shop_slug, orig_stock))) =
        (buyer_id, admin_id, prod_row)
    else {
        eprintln!("skipping batch8 integration test: run `cargo run --bin seed` first");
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

    // 1. Buyer asks a question, Seller lists /api/v1/seller/questions, answers -> buyer gets qa_answer notification
    let ask_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/questions"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"question":"Does it ship with Thai plug?"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ask_res.status(), StatusCode::CREATED);
    let ask_json: serde_json::Value =
        serde_json::from_slice(&ask_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let question_id = ask_json["id"].as_str().unwrap().to_string();

    let seller_qs_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/questions")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(seller_qs_res.status(), StatusCode::OK);
    let seller_qs_body =
        String::from_utf8(seller_qs_res.into_body().collect().await.unwrap().to_bytes().to_vec())
            .unwrap();
    assert!(seller_qs_body.contains(&question_id));

    let ans_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/seller/questions/{question_id}/answer"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"answer":"Yes, universal 220V plug included!"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ans_res.status(), StatusCode::OK);

    let qa_notif_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notifications WHERE user_id = $1 AND kind = 'qa_answer'",
    )
    .bind(buyer_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(qa_notif_count >= 1);

    // 2. Back-in-stock auto-alert: set stock=0, subscribe, restock to orig_stock -> notified_at set + stock_alert notification
    let zero_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/products/{product_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"stock":0}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(zero_res.status(), StatusCode::OK);

    let sub_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/products/{product_id}/notify-stock"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sub_res.status(), StatusCode::NO_CONTENT);

    let restock_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/products/{product_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"stock":{orig_stock}}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(restock_res.status(), StatusCode::OK);

    let notified_at: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        "SELECT notified_at FROM stock_subscriptions WHERE user_id = $1 AND product_id = $2",
    )
    .bind(buyer_id)
    .bind(product_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(notified_at.is_some());

    // 3. Checkout -> Ship with carrier/tracking -> Request Return -> Approve Return -> Wallet credited
    let checkout_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/checkouts")
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("idempotency-key", format!("b8-{}", Uuid::now_v7()))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"items":[{{"product_id":"{product_id}","quantity":1}}]}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(checkout_res.status(), StatusCode::CREATED);
    let co_json: serde_json::Value =
        serde_json::from_slice(&checkout_res.into_body().collect().await.unwrap().to_bytes())
            .unwrap();
    let order_id = co_json["orders"][0]["id"].as_str().unwrap().to_string();
    let subtotal_cents = co_json["orders"][0]["subtotal_cents"].as_i64().unwrap();

    let tracking_code = format!("KER-{}", Uuid::now_v7().simple().to_string()[..8].to_uppercase());
    let ship_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/seller/orders/{order_id}/ship"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"carrier":"Kerry Express","tracking_number":"{tracking_code}"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ship_res.status(), StatusCode::OK);
    let ship_json: serde_json::Value =
        serde_json::from_slice(&ship_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(ship_json["status"], "shipped");
    assert_eq!(ship_json["carrier"], "Kerry Express");
    assert_eq!(ship_json["tracking_number"], tracking_code);

    let wallet_before: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT balance_cents FROM wallet_accounts WHERE user_id = $1), 0)",
    )
    .bind(buyer_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let ret_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/return"))
                .header(AUTHORIZATION, format!("Bearer {buyer_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"reason":"Changed my mind during batch 8 test"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ret_res.status(), StatusCode::CREATED);
    let ret_json: serde_json::Value =
        serde_json::from_slice(&ret_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let return_id = ret_json["id"].as_str().unwrap().to_string();

    let resolve_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/seller/returns/{return_id}"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"decision":"approved","resolution_note":"Refunded to wallet"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resolve_res.status(), StatusCode::OK);

    let wallet_after: i64 =
        sqlx::query_scalar("SELECT balance_cents FROM wallet_accounts WHERE user_id = $1")
            .bind(buyer_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(wallet_after, wallet_before + subtotal_cents);

    // 4. Seller CSV exports (orders + products)
    let orders_csv_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/orders/export.csv")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(orders_csv_res.status(), StatusCode::OK);
    let orders_csv = String::from_utf8(
        orders_csv_res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(orders_csv.starts_with("order_id,shop_name,"));

    let prods_csv_res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/seller/products/export.csv")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prods_csv_res.status(), StatusCode::OK);
    let prods_csv = String::from_utf8(
        prods_csv_res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
    .unwrap();
    assert!(prods_csv.starts_with("product_id,shop_name,title,"));

    // 5. Admin governance: self-suspend rejected (400), buyer suspend blocks login (403), unsuspend restores (200), shop verify badge
    let self_susp_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/admin/users/{admin_id}/suspend"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"is_suspended":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(self_susp_res.status(), StatusCode::BAD_REQUEST);

    let susp_buyer = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/admin/users/{buyer_id}/suspend"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"is_suspended":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(susp_buyer.status(), StatusCode::OK);

    let blocked_login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"email":"buyer@demo.local","password":"Password123!"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked_login.status(), StatusCode::FORBIDDEN);

    let unsusp_buyer = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/admin/users/{buyer_id}/suspend"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"is_suspended":false}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unsusp_buyer.status(), StatusCode::OK);

    let verify_shop = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/v1/admin/shops/{shop_id}/verify"))
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"is_verified":true}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(verify_shop.status(), StatusCode::OK);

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
    assert_eq!(sf_json["shop"]["is_verified"], true);
}
