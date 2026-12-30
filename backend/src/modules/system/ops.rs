//! `system::ops` — modular handlers and DTOs.

use super::*;

/// Admin PostgreSQL Buffer Cache Hit Ratio & Unused Index diagnostics.
pub async fn admin_db_indexes_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbIndexesHealthResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let ratio: f64 = sqlx::query_scalar(
        r#"
        SELECT COALESCE(
            ROUND(
                100.0 * SUM(heap_blks_hit) / NULLIF(SUM(heap_blks_hit + heap_blks_read), 0),
                2
            )::FLOAT8,
            100.0
        )
        FROM pg_statio_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let unused_indexes = sqlx::query_as::<_, UnusedIndexDto>(
        r#"
        SELECT
            relname::text AS table_name,
            indexrelname::text AS index_name,
            (pg_relation_size(indexrelid) / 1024)::BIGINT AS index_size_kb,
            idx_scan::BIGINT AS idx_scan
        FROM pg_stat_user_indexes
        WHERE idx_scan = 0
          AND indexrelname NOT LIKE '%_pkey'
        ORDER BY pg_relation_size(indexrelid) DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(DbIndexesHealthResponse {
        cache_hit_ratio_pct: ratio,
        unused_indexes,
    }))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MaintenanceModeDto {
    pub enabled: bool,
}

pub async fn get_maintenance_mode(
    State(state): State<AppState>,
) -> Json<MaintenanceModeDto> {
    Json(MaintenanceModeDto {
        enabled: state.metrics.is_maintenance_mode(),
    })
}

pub async fn set_maintenance_mode(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<MaintenanceModeDto>,
) -> Result<Json<MaintenanceModeDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    state.metrics.set_maintenance_mode(payload.enabled);
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "system.maintenance_toggled",
            "system",
            None,
            serde_json::json!({ "enabled": payload.enabled }),
            None,
        )
        .await;
    }
    Ok(Json(MaintenanceModeDto {
        enabled: payload.enabled,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CacheStatsDto {
    pub redis_connected: bool,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_coalesced: u64,
    pub hit_ratio_pct: f64,
}

pub async fn admin_cache_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<CacheStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let hits = state.metrics.cache_hits.load(std::sync::atomic::Ordering::Relaxed);
    let misses = state.metrics.cache_misses.load(std::sync::atomic::Ordering::Relaxed);
    let coalesced = state.metrics.cache_coalesced.load(std::sync::atomic::Ordering::Relaxed);
    let total = hits + misses;
    let hit_ratio_pct = if total > 0 {
        ((hits as f64 / total as f64) * 10_000.0).round() / 100.0
    } else {
        100.0
    };

    Ok(Json(CacheStatsDto {
        redis_connected: state.redis.is_some(),
        cache_hits: hits,
        cache_misses: misses,
        cache_coalesced: coalesced,
        hit_ratio_pct,
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InvalidateCacheRequest {
    pub prefix: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvalidateCacheResponse {
    pub prefix: String,
    pub invalidated: bool,
}

pub async fn admin_cache_invalidate(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<InvalidateCacheRequest>,
) -> Result<Json<InvalidateCacheResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let prefix = payload.prefix.trim().to_string();
    if prefix.len() < 2 || prefix.len() > 64 {
        return Err(AppError::BadRequest(
            "prefix must be 2..64 characters".to_string(),
        ));
    }
    let invalidated = if let Some(redis) = &state.redis {
        redis.invalidate_prefix(&prefix).await;
        true
    } else {
        false
    };
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "cache.invalidated",
            "redis",
            None,
            serde_json::json!({ "prefix": prefix }),
            None,
        )
        .await;
    }

    Ok(Json(InvalidateCacheResponse {
        prefix,
        invalidated,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DependenciesHealthDto {
    pub uptime_seconds: u64,
    pub postgres_up: bool,
    pub postgres_latency_ms: i64,
    pub redis_configured: bool,
    pub kafka_circuit: &'static str,
    pub storage_circuit: &'static str,
    pub mailer_circuit: &'static str,
    pub maintenance_mode: bool,
}

pub async fn admin_dependencies_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DependenciesHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let started = std::time::Instant::now();
    let postgres_up = match &state.db {
        Some(pool) => sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(pool)
            .await
            .is_ok(),
        None => false,
    };
    let postgres_latency_ms = started.elapsed().as_millis().min(i64::MAX as u128) as i64;

    Ok(Json(DependenciesHealthDto {
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        postgres_up,
        postgres_latency_ms,
        redis_configured: state.redis.is_some(),
        kafka_circuit: state.metrics.kafka_cb.state_label(),
        storage_circuit: state.metrics.storage_cb.state_label(),
        mailer_circuit: state.metrics.mailer_cb.state_label(),
        maintenance_mode: state.metrics.is_maintenance_mode(),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecuritySummaryDto {
    pub auth_lockouts_total: u64,
    pub refresh_reuse_detected_total: u64,
    pub webhook_replays_blocked_total: u64,
    pub high_risk_checkouts_total: u64,
    pub blocked_ips_count: i64,
    pub failed_logins_24h: i64,
}

pub async fn admin_security_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SecuritySummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let blocked_ips_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM ip_rules WHERE action = 'block'")
            .fetch_one(&pool)
            .await?;
    let failed_logins_24h: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT FROM login_history WHERE outcome = 'failed' AND created_at >= NOW() - INTERVAL '24 hours'",
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(SecuritySummaryDto {
        auth_lockouts_total: state
            .metrics
            .auth_lockouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        refresh_reuse_detected_total: state
            .metrics
            .refresh_reuse_detected_total
            .load(std::sync::atomic::Ordering::Relaxed),
        webhook_replays_blocked_total: state
            .metrics
            .webhook_replays_blocked_total
            .load(std::sync::atomic::Ordering::Relaxed),
        high_risk_checkouts_total: state
            .metrics
            .high_risk_checkouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        blocked_ips_count,
        failed_logins_24h,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableVacuumStatDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub dead_tuples: i64,
    pub dead_tuple_pct: f64,
    pub last_autovacuum: Option<DateTime<Utc>>,
}

pub async fn admin_db_vacuum_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableVacuumStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableVacuumStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_dead_tup, 0)::BIGINT AS dead_tuples,
            COALESCE(
                ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8,
                0.0
            ) AS dead_tuple_pct,
            last_autovacuum
        FROM pg_stat_user_tables
        ORDER BY n_dead_tup DESC, n_live_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RuntimeInfoDto {
    pub app_env: String,
    pub crate_version: &'static str,
    pub uptime_seconds: u64,
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
    pub error_rate_5xx_pct: f64,
}

pub async fn admin_runtime_info(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RuntimeInfoDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let err_pct = if total > 0 {
        ((s5 as f64 / total as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(RuntimeInfoDto {
        app_env: state.config.app_env.clone(),
        crate_version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        status_2xx: s2,
        status_4xx: s4,
        status_5xx: s5,
        error_rate_5xx_pct: err_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSizeStatDto {
    pub table_name: String,
    pub table_size_kb: i64,
    pub index_size_kb: i64,
    pub total_size_kb: i64,
}

pub async fn admin_db_table_sizes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableSizeStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableSizeStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            (pg_table_size(relid) / 1024)::BIGINT AS table_size_kb,
            (pg_indexes_size(relid) / 1024)::BIGINT AS index_size_kb,
            (pg_total_relation_size(relid) / 1024)::BIGINT AS total_size_kb
        FROM pg_stat_user_tables
        ORDER BY pg_total_relation_size(relid) DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TrafficSummaryDto {
    pub total_requests: u64,
    pub avg_latency_ms: f64,
    pub slow_queries_total: u64,
    pub load_shed_total: u64,
    pub timeouts_total: u64,
    pub status_2xx: u64,
    pub status_4xx: u64,
    pub status_5xx: u64,
}

pub async fn admin_traffic_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<TrafficSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let lat_count = state
        .metrics
        .latency_count
        .load(std::sync::atomic::Ordering::Relaxed);
    let lat_sum = state
        .metrics
        .latency_sum_micros
        .load(std::sync::atomic::Ordering::Relaxed);
    let avg_latency_ms = if lat_count > 0 {
        (((lat_sum as f64 / lat_count as f64) / 1000.0) * 100.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(TrafficSummaryDto {
        total_requests: state
            .metrics
            .total_requests
            .load(std::sync::atomic::Ordering::Relaxed),
        avg_latency_ms,
        slow_queries_total: state
            .metrics
            .slow_queries_total
            .load(std::sync::atomic::Ordering::Relaxed),
        load_shed_total: state
            .metrics
            .load_shed_total
            .load(std::sync::atomic::Ordering::Relaxed),
        timeouts_total: state
            .metrics
            .timeouts_total
            .load(std::sync::atomic::Ordering::Relaxed),
        status_2xx: state
            .metrics
            .status_2xx
            .load(std::sync::atomic::Ordering::Relaxed),
        status_4xx: state
            .metrics
            .status_4xx
            .load(std::sync::atomic::Ordering::Relaxed),
        status_5xx: state
            .metrics
            .status_5xx
            .load(std::sync::atomic::Ordering::Relaxed),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiKeysAuditDto {
    pub active_keys: i64,
    pub revoked_keys: i64,
    pub stale_30d_keys: i64,
}

pub async fn admin_api_keys_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ApiKeysAuditDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_keys, revoked_keys, stale_30d_keys): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE revoked_at IS NULL)::BIGINT,
            COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::BIGINT,
            COUNT(*) FILTER (
                WHERE revoked_at IS NULL
                  AND (last_used_at IS NULL OR last_used_at < NOW() - INTERVAL '30 days')
                  AND created_at < NOW() - INTERVAL '30 days'
            )::BIGINT
        FROM api_keys
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(ApiKeysAuditDto {
        active_keys,
        revoked_keys,
        stale_30d_keys,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ActiveDbQueriesDto {
    pub active_queries: i64,
    pub waiting_locks: i64,
    pub longest_running_secs: f64,
}

pub async fn admin_db_active_queries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ActiveDbQueriesDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (active_queries, waiting_locks, longest_running_secs): (i64, i64, f64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE state = 'active')::BIGINT,
            COUNT(*) FILTER (WHERE wait_event_type = 'Lock')::BIGINT,
            COALESCE(MAX(EXTRACT(EPOCH FROM (NOW() - query_start))) FILTER (WHERE state = 'active'), 0.0)::FLOAT8
        FROM pg_stat_activity
        WHERE datname = current_database()
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(ActiveDbQueriesDto {
        active_queries,
        waiting_locks,
        longest_running_secs: (longest_running_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CircuitBreakerStatusDto {
    pub name: &'static str,
    pub state: &'static str,
    pub consecutive_failures: u32,
    pub failure_threshold: u32,
}

