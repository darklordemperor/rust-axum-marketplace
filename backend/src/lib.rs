pub mod auth;
pub mod config;
pub mod error;
pub mod infra;
pub mod modules;
pub mod openapi;
pub mod state;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::HeaderName,
    middleware::{self, Next},
    response::Response,
    routing::get,
};
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};
use utoipa::OpenApi;

use crate::{infra::ratelimit::rate_limit_middleware, openapi::ApiDoc, state::AppState};

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

async fn track_metrics(State(state): State<AppState>, req: Request, next: Next) -> Response {
    state.metrics.inc_requests();
    next.run(req).await
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api-docs/openapi.json", get(openapi_json))
        .merge(modules::router())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), track_metrics))
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024))
        .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
        .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid))
        .layer(CompressionLayer::new())
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::{
        auth::{
            create_access_token, decode_access_token, generate_refresh_token, hash_password,
            hash_refresh_token, verify_password,
        },
        build_router,
        config::AppConfig,
        infra::{mailer::Mailer, storage::ObjectStorage},
        modules::orders::is_valid_transition,
        state::{AppState, ChatHub, RuntimeMetrics},
    };

    fn test_state() -> AppState {
        let config = AppConfig::from_env();
        AppState {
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
            config,
            metrics: Arc::new(RuntimeMetrics::new()),
        }
    }

    #[tokio::test]
    async fn health_endpoint_reports_modular_monolith_and_request_id() {
        let app = build_router(test_state());
        let response = app
            .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert!(response.headers().contains_key("x-request-id"));
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["architecture"], "modular-monolith");
    }

    #[tokio::test]
    async fn prometheus_metrics_endpoint_exposes_counters() {
        let app = build_router(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/metrics/prometheus")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("marketplace_http_requests_total"));
        assert!(text.contains("marketplace_kafka_consumed_total"));
    }

    #[tokio::test]
    async fn openapi_endpoint_includes_all_v04_routes() {
        let app = build_router(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api-docs/openapi.json")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(body["paths"]["/api/v1/auth/refresh"].is_object());
        assert!(body["paths"]["/api/v1/auth/logout"].is_object());
        assert!(body["paths"]["/api/v1/products/{id}/variants"].is_object());
        assert!(body["paths"]["/api/v1/seller/stock-movements"].is_object());
        assert!(body["paths"]["/api/v1/orders/{id}/messages"].is_object());
    }

    #[tokio::test]
    async fn protected_route_rejects_missing_token() {
        let app = build_router(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/notifications")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn password_jwt_and_refresh_token_helpers_work() {
        let hash = hash_password("Password123!").unwrap();
        assert!(verify_password("Password123!", &hash).unwrap());
        assert!(!verify_password("WrongPass!", &hash).unwrap());

        let uid = Uuid::now_v7();
        let secret = "unit-test-secret-key-at-least-32-chars";
        let token = create_access_token(uid, "seller@demo.local", "seller", secret, 600).unwrap();
        let claims = decode_access_token(&token, secret).unwrap();
        assert_eq!(claims.sub, uid);
        assert_eq!(claims.role, "seller");

        let rt = generate_refresh_token();
        assert!(rt.starts_with("rt_"));
        assert_eq!(hash_refresh_token(&rt).len(), 64);
    }

    #[test]
    fn order_status_transition_rules_are_enforced() {
        assert!(is_valid_transition("paid", "processing"));
        assert!(is_valid_transition("paid", "cancelled"));
        assert!(is_valid_transition("processing", "shipped"));
        assert!(is_valid_transition("shipped", "delivered"));
        assert!(!is_valid_transition("delivered", "cancelled"));
    }
}
