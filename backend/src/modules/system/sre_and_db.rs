//! `system::sre_and_db` — modular handlers and DTOs.

use super::*;

pub async fn admin_list_circuit_breakers(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<CircuitBreakerStatusDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let list = [&state.metrics.kafka_cb, &state.metrics.storage_cb, &state.metrics.mailer_cb]
        .into_iter()
        .map(|cb| CircuitBreakerStatusDto {
            name: cb.name(),
            state: cb.state_label(),
            consecutive_failures: cb.consecutive_failures(),
            failure_threshold: cb.failure_threshold(),
        })
        .collect();
    Ok(Json(list))
}

pub async fn admin_reset_circuit_breaker(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(name): Path<String>,
) -> Result<Json<CircuitBreakerStatusDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let cb = match name.trim().to_lowercase().as_str() {
        "kafka" => &state.metrics.kafka_cb,
        "storage" => &state.metrics.storage_cb,
        "mailer" => &state.metrics.mailer_cb,
        _ => {
            return Err(AppError::NotFound(
                "circuit breaker must be kafka, storage, or mailer".to_string(),
            ));
        }
    };
    cb.reset();
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "infra.circuit_breaker_reset",
            "circuit_breaker",
            None,
            serde_json::json!({ "name": cb.name() }),
            None,
        )
        .await;
    }
    Ok(Json(CircuitBreakerStatusDto {
        name: cb.name(),
        state: cb.state_label(),
        consecutive_failures: cb.consecutive_failures(),
        failure_threshold: cb.failure_threshold(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DbConnectionStateDto {
    pub state: String,
    pub count: i64,
}

pub async fn admin_db_connections_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DbConnectionStateDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DbConnectionStateDto>(
        r#"
        SELECT COALESCE(state, 'background') AS state, COUNT(*)::BIGINT AS count
        FROM pg_stat_activity
        WHERE datname = current_database()
        GROUP BY COALESCE(state, 'background')
        ORDER BY count DESC
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize)]
pub struct SlowEndpointsReportDto {
    pub budget_ms: u64,
    pub total_slow_requests: u64,
    pub recent: Vec<crate::state::SlowEndpointSample>,
}

pub async fn admin_list_slow_endpoints(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SlowEndpointsReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(SlowEndpointsReportDto {
        budget_ms: crate::state::SLOW_ENDPOINT_BUDGET_MS,
        total_slow_requests: state
            .metrics
            .slow_queries_total
            .load(std::sync::atomic::Ordering::Relaxed),
        recent: state.metrics.recent_slow_endpoints(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSeqScanStatDto {
    pub table_name: String,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub live_tuples: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbCacheEfficiencyDto {
    pub table_cache_hit_pct: f64,
    pub index_cache_hit_pct: f64,
    pub top_seq_scan_tables: Vec<TableSeqScanStatDto>,
}

pub async fn admin_db_cache_efficiency(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbCacheEfficiencyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (table_cache_hit_pct, index_cache_hit_pct): (f64, f64) = sqlx::query_as(
        r#"
        SELECT
            COALESCE(
                ROUND(100.0 * SUM(heap_blks_hit) / NULLIF(SUM(heap_blks_hit) + SUM(heap_blks_read), 0), 2)::FLOAT8,
                100.0
            ),
            COALESCE(
                ROUND(100.0 * SUM(idx_blks_hit) / NULLIF(SUM(idx_blks_hit) + SUM(idx_blks_read), 0), 2)::FLOAT8,
                100.0
            )
        FROM pg_statio_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let top_seq_scan_tables = sqlx::query_as::<_, TableSeqScanStatDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples
        FROM pg_stat_user_tables
        ORDER BY seq_scan DESC, n_live_tup DESC
        LIMIT 8
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(DbCacheEfficiencyDto {
        table_cache_hit_pct,
        index_cache_hit_pct,
        top_seq_scan_tables,
    }))
}

pub async fn admin_list_route_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<crate::state::RouteStatDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(state.metrics.top_route_stats(20)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdleTransactionsReportDto {
    pub idle_in_tx_count: i64,
    pub long_idle_over_5s_count: i64,
    pub max_idle_secs: f64,
}

pub async fn admin_db_idle_transactions(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<IdleTransactionsReportDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (idle_in_tx_count, long_idle_over_5s_count, max_idle_secs): (i64, i64, f64) =
        sqlx::query_as(
            r#"
            SELECT
                COUNT(*) FILTER (WHERE state = 'idle in transaction')::BIGINT,
                COUNT(*) FILTER (
                    WHERE state = 'idle in transaction'
                      AND state_change < NOW() - INTERVAL '5 seconds'
                )::BIGINT,
                COALESCE(
                    MAX(EXTRACT(EPOCH FROM (NOW() - state_change)))
                        FILTER (WHERE state = 'idle in transaction'),
                    0.0
                )::FLOAT8
            FROM pg_stat_activity
            WHERE datname = current_database()
            "#,
        )
        .fetch_one(&pool)
        .await?;

    Ok(Json(IdleTransactionsReportDto {
        idle_in_tx_count,
        long_idle_over_5s_count,
        max_idle_secs: (max_idle_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxHealthDto {
    pub pending_count: i64,
    pub failed_count: i64,
    pub published_last_hour: i64,
    pub oldest_pending_age_secs: f64,
}

pub async fn admin_outbox_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<OutboxHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (pending_count, failed_count, published_last_hour, oldest_pending_age_secs): (
        i64,
        i64,
        i64,
        f64,
    ) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status = 'pending')::BIGINT,
            COUNT(*) FILTER (WHERE status = 'failed')::BIGINT,
            COUNT(*) FILTER (
                WHERE status = 'published' AND published_at >= NOW() - INTERVAL '1 hour'
            )::BIGINT,
            COALESCE(
                MAX(EXTRACT(EPOCH FROM (NOW() - created_at))) FILTER (WHERE status = 'pending'),
                0.0
            )::FLOAT8
        FROM outbox_events
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(OutboxHealthDto {
        pending_count,
        failed_count,
        published_last_hour,
        oldest_pending_age_secs: (oldest_pending_age_secs * 100.0).round() / 100.0,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbWalStatsDto {
    pub current_wal_lsn: String,
    pub buffers_clean: i64,
    pub buffers_alloc: i64,
}

pub async fn admin_db_wal_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbWalStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (current_wal_lsn, buffers_clean, buffers_alloc): (String, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            pg_current_wal_lsn()::text,
            COALESCE(buffers_clean, 0)::BIGINT,
            COALESCE(buffers_alloc, 0)::BIGINT
        FROM pg_stat_bgwriter
        "#,
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(DbWalStatsDto {
        current_wal_lsn,
        buffers_clean,
        buffers_alloc,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfigSummaryDto {
    pub app_env: String,
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub cors_origins_count: usize,
    pub read_replica_configured: bool,
    pub redis_configured: bool,
    pub kafka_configured: bool,
    pub loki_configured: bool,
    pub otlp_configured: bool,
}

pub async fn admin_config_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ConfigSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let read_replica_configured = state
        .metrics
        .read_db
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);
    let loki_configured = state
        .metrics
        .loki
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);
    let otlp_configured = state
        .metrics
        .otlp
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);

    Ok(Json(ConfigSummaryDto {
        app_env: state.config.app_env.clone(),
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        cors_origins_count: state.config.cors_allowed_origins.len(),
        read_replica_configured,
        redis_configured: state.redis.is_some(),
        kafka_configured: state.kafka.is_some(),
        loki_configured,
        otlp_configured,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct AnalyzeFreshnessDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub mod_since_analyze: i64,
    pub last_autoanalyze: Option<DateTime<Utc>>,
}

pub async fn admin_db_analyze_freshness(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<AnalyzeFreshnessDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, AnalyzeFreshnessDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_mod_since_analyze, 0)::BIGINT AS mod_since_analyze,
            last_autoanalyze
        FROM pg_stat_user_tables
        ORDER BY n_mod_since_analyze DESC, n_live_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SloStatusDto {
    pub target_availability_pct: f64,
    pub availability_pct: f64,
    pub error_budget_remaining_pct: f64,
    pub total_responses: u64,
    pub errors_5xx: u64,
    pub avg_latency_ms: f64,
    pub slo_breached: bool,
}

