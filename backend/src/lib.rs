pub mod auth;
pub mod config;
pub mod error;
pub mod infra;
pub mod modules;
pub mod openapi;
pub mod state;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use tokio::sync::Semaphore;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowOrigin, Any, CorsLayer},
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};
use utoipa::OpenApi;

use crate::{
    infra::{
        otlp::{TraceSpanRecord, now_unix_nanos},
        ratelimit::rate_limit_middleware,
    },
    openapi::ApiDoc,
    state::AppState,
};

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const TRACEPARENT_HEADER: HeaderName = HeaderName::from_static("traceparent");

async fn track_metrics(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let start_ns = now_unix_nanos();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let incoming_trace = req.headers().get(&TRACEPARENT_HEADER).cloned();
    let incoming_req_id = req.headers().get(&REQUEST_ID_HEADER).cloned();
    state.metrics.inc_requests();
    let mut response = next.run(req).await;
    let elapsed_micros = started.elapsed().as_micros().min(u64::MAX as u128) as u64;
    let is_streaming = path.starts_with("/ws/") || path.ends_with("/stream");
    if elapsed_micros > crate::state::SLOW_ENDPOINT_BUDGET_MS * 1000 && !is_streaming {
        state.metrics.inc_slow_query();
        state.metrics.record_slow_endpoint(
            method.as_str(),
            &path,
            response.status().as_u16(),
            elapsed_micros / 1000,
        );
        response.headers_mut().insert(
            HeaderName::from_static("x-request-budget-exceeded"),
            HeaderValue::from_static("true"),
        );
        tracing::warn!(
            method = %method,
            path = %path,
            elapsed_ms = elapsed_micros / 1000,
            status = response.status().as_u16(),
            "slow HTTP request detected"
        );
    }
    state
        .metrics
        .record_http_response(response.status().as_u16(), elapsed_micros);
    state.metrics.record_route_stat(
        method.as_str(),
        &path,
        response.status().as_u16(),
        elapsed_micros,
    );

    // Batch 29: Emit standard HTTP Server-Timing header for DevTools & SRE latency visibility
    let elapsed_ms_f64 = (elapsed_micros as f64) / 1000.0;
    if let Ok(st_val) = HeaderValue::from_str(&format!("app;dur={elapsed_ms_f64:.2}")) {
        response
            .headers_mut()
            .insert(HeaderName::from_static("server-timing"), st_val);
    }

    let mut trace_id_for_log = String::new();
    let req_id_for_log = incoming_req_id
        .as_ref()
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    if let Some(tp) = incoming_trace {
        if let Ok(tp_str) = tp.to_str() {
            trace_id_for_log = tp_str.split('-').nth(1).unwrap_or("").to_string();
        }
        response.headers_mut().insert(TRACEPARENT_HEADER, tp);
    } else if !req_id_for_log.is_empty() {
        let clean = req_id_for_log.replace('-', "");
        let trace_id = format!("{:0<32}", &clean[..clean.len().min(32)]);
        trace_id_for_log = trace_id.clone();
        let span_id = &trace_id[..16];
        if let Ok(val) = HeaderValue::from_str(&format!("00-{trace_id}-{span_id}-01")) {
            response.headers_mut().insert(TRACEPARENT_HEADER, val);
        }
    }

    let status_u16 = response.status().as_u16();
    let log_level = if status_u16 >= 500 {
        "error"
    } else if status_u16 >= 400 || elapsed_micros > 250_000 {
        "warn"
    } else {
        "info"
    };
    let end_ns = now_unix_nanos();
    if trace_id_for_log.len() == 32 {
        state.metrics.record_span(TraceSpanRecord {
            trace_id: trace_id_for_log.clone(),
            span_id: trace_id_for_log[..16].to_string(),
            name: format!("HTTP {} {}", method.as_str(), path),
            start_unix_ns: start_ns,
            end_unix_ns: end_ns,
            method: method.as_str().to_string(),
            path: path.clone(),
            status_code: status_u16,
            request_id: req_id_for_log.clone(),
        });
    }

    state.metrics.log_to_loki(
        log_level,
        serde_json::json!({
            "msg": "http_request",
            "method": method.as_str(),
            "path": path,
            "status": status_u16,
            "elapsed_ms": elapsed_micros / 1000,
            "request_id": req_id_for_log,
            "trace_id": trace_id_for_log,
        })
        .to_string(),
    );
    response
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let is_render_sandbox = req.uri().path().starts_with("/render/");
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static(if is_render_sandbox { "SAMEORIGIN" } else { "DENY" }),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(if is_render_sandbox {
            "default-src 'self'; img-src 'self' data: http: https:; connect-src 'self' ws: wss: http: https:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; frame-ancestors 'self'"
        } else {
            "default-src 'self'; img-src 'self' data: http: https:; connect-src 'self' ws: wss: http: https:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'"
        }),
    );
    res
}

fn build_cors_layer(allowed_origins: &[String]) -> CorsLayer {
    let allow_methods = [
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
    ];
    let allow_headers = [
        header::AUTHORIZATION,
        header::CONTENT_TYPE,
        HeaderName::from_static("idempotency-key"),
        REQUEST_ID_HEADER,
        TRACEPARENT_HEADER,
        HeaderName::from_static("x-payment-signature"),
    ];
    let expose_headers = [
        REQUEST_ID_HEADER,
        TRACEPARENT_HEADER,
        HeaderName::from_static("x-next-cursor"),
        HeaderName::from_static("server-timing"),
        HeaderName::from_static("x-request-budget-exceeded"),
        HeaderName::from_static("x-render-mode"),
        HeaderName::from_static("x-cache"),
    ];

    if allowed_origins.iter().any(|o| o == "*") {
        CorsLayer::new()
            .allow_origin(Any)
            .allow_methods(allow_methods)
            .allow_headers(allow_headers)
            .expose_headers(expose_headers)
            .max_age(Duration::from_secs(600))
    } else {
        let origins: Vec<HeaderValue> = allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods(allow_methods)
            .allow_headers(allow_headers)
            .expose_headers(expose_headers)
            .max_age(Duration::from_secs(600))
    }
}

async fn load_shed_and_timeout_middleware(
    State((state, limiter)): State<(AppState, Arc<Semaphore>)>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let is_streaming = path.starts_with("/ws/") || path.ends_with("/stream");
    let is_probe = path == "/health" || path == "/health/live" || path == "/health/ready";

    if is_probe {
        return next.run(req).await;
    }

    let Ok(_permit) = limiter.try_acquire_owned() else {
        state.metrics.inc_load_shed();
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": { "code": "SERVICE_OVERLOADED", "message": "server at max in-flight capacity, retry shortly" }
            })),
        )
            .into_response();
    };

    if is_streaming {
        return next.run(req).await;
    }

    let timeout_dur = Duration::from_secs(state.config.request_timeout_secs);
    match tokio::time::timeout(timeout_dur, next.run(req)).await {
        Ok(res) => res,
        Err(_) => {
            state.metrics.inc_timeout();
            (
                StatusCode::GATEWAY_TIMEOUT,
                Json(serde_json::json!({
                    "error": { "code": "REQUEST_TIMEOUT", "message": "request exceeded server timeout" }
                })),
            )
                .into_response()
        }
    }
}

async fn ip_and_maintenance_guard_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if let Some(ip) = req
        .headers()
        .get("x-forwarded-for")
        .or_else(|| req.headers().get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && state.metrics.is_ip_blocked(ip)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": { "code": "IP_BLOCKED", "message": "access denied by administrator IP policy" }
            })),
        )
            .into_response();
    }

    if state.metrics.is_maintenance_mode() {
        let path = req.uri().path();
        let allowed = path.starts_with("/health")
            || path.starts_with("/metrics")
            || path.starts_with("/api/v1/admin/")
            || path == "/api/v1/auth/login";
        if !allowed {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                [(header::RETRY_AFTER, HeaderValue::from_static("60"))],
                Json(serde_json::json!({
                    "error": { "code": "MAINTENANCE_MODE", "message": "platform is temporarily in maintenance mode" }
                })),
            )
                .into_response();
        }
    }

    next.run(req).await
}

pub fn build_router(state: AppState) -> Router {
    let cors = build_cors_layer(&state.config.cors_allowed_origins);
    let limiter = Arc::new(Semaphore::new(state.config.max_inflight_requests));
    Router::new()
        .route("/api-docs/openapi.json", get(openapi_json))
        .merge(modules::router())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            ip_and_maintenance_guard_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            (state.clone(), limiter),
            load_shed_and_timeout_middleware,
        ))
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(middleware::from_fn_with_state(state.clone(), track_metrics))
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024))
        .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
        .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid))
        .layer(CompressionLayer::new())
        .layer(cors)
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
        state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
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
            notification_hub: NotificationHub::default(),
            config,
            metrics: Arc::new(RuntimeMetrics::new()),
        }
    }

    #[tokio::test]
    async fn health_endpoint_reports_modular_monolith_and_request_id() {
        let app = build_router(test_state());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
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
        assert!(is_valid_transition("pending_payment", "paid"));
        assert!(is_valid_transition("pending_payment", "cancelled"));
        assert!(is_valid_transition("paid", "processing"));
        assert!(is_valid_transition("paid", "cancelled"));
        assert!(is_valid_transition("processing", "shipped"));
        assert!(is_valid_transition("shipped", "delivered"));
        assert!(!is_valid_transition("delivered", "cancelled"));
    }

    #[tokio::test]
    async fn security_headers_traceparent_and_latency_histogram_are_present() {
        let app = build_router(test_state());
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get("x-content-type-options").unwrap(),
            "nosniff"
        );
        assert_eq!(response.headers().get("x-frame-options").unwrap(), "DENY");
        assert!(response.headers().contains_key("traceparent"));

        let metrics_res = app
            .oneshot(
                Request::builder()
                    .uri("/metrics/prometheus")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = metrics_res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("marketplace_http_request_duration_seconds_bucket"));
        assert!(text.contains("marketplace_http_responses_total{status_class=\"2xx\"}"));
    }

    #[test]
    fn magic_byte_image_validation_and_hmac_webhook_work() {
        use crate::modules::{
            commerce::is_valid_settlement_transition,
            orders::{compute_hmac_sha256_hex, constant_time_eq},
            system::detect_image_format,
        };

        assert_eq!(
            detect_image_format(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(("jpg", "image/jpeg"))
        );
        assert_eq!(
            detect_image_format(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
            Some(("png", "image/png"))
        );
        assert_eq!(detect_image_format(b"<script>alert(1)</script>"), None);

        let sig = compute_hmac_sha256_hex(
            b"secret-key",
            br#"{"event_type":"payment_intent.succeeded"}"#,
        );
        assert_eq!(sig.len(), 64);
        assert!(constant_time_eq(sig.as_bytes(), sig.as_bytes()));
        assert!(!constant_time_eq(sig.as_bytes(), b"wrong"));

        assert!(is_valid_settlement_transition("pending", "approved"));
        assert!(is_valid_settlement_transition("approved", "paid_out"));
        assert!(!is_valid_settlement_transition("paid_out", "pending"));
    }
}
