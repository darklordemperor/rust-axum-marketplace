use axum::{
    Json,
    extract::{Request, State},
    http::{StatusCode, header::RETRY_AFTER},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{
    error::{ErrorDetail, ErrorEnvelope},
    state::AppState,
};

pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let (bucket, limit, window_secs) =
        if path.starts_with("/api/v1/auth/login") || path.starts_with("/api/v1/auth/register") {
            ("auth", 30_i64, 60_i64)
        } else if path.starts_with("/api/v1/checkouts") {
            ("checkout", 40_i64, 60_i64)
        } else {
            return next.run(req).await;
        };

    let Some(redis) = &state.redis else {
        return next.run(req).await;
    };

    let client_ip = req
        .headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("local");

    let key = format!("rl:{bucket}:{client_ip}");
    if let Some(count) = redis.incr_with_ttl(&key, window_secs).await
        && count > limit
    {
        let mut resp = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ErrorEnvelope {
                error: ErrorDetail {
                    code: "RATE_LIMITED",
                    message: format!("rate limit exceeded for {bucket}; retry later"),
                },
            }),
        )
            .into_response();
        if let Ok(val) = window_secs.to_string().parse() {
            resp.headers_mut().insert(RETRY_AFTER, val);
        }
        return resp;
    }

    next.run(req).await
}
