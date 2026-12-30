//! `system::observability` — modular handlers and DTOs.

use super::*;

pub async fn admin_slo_status(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SloStatusDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let target = 99.9_f64;
    let availability_pct = if total > 0 {
        ((((total - s5) as f64 / total as f64) * 100_000.0).round()) / 1000.0
    } else {
        100.0
    };
    let error_pct = 100.0 - availability_pct;
    let allowed_error_pct = 100.0 - target;
    let error_budget_remaining_pct =
        (((1.0 - (error_pct / allowed_error_pct)).clamp(0.0, 1.0)) * 10_000.0).round() / 100.0;

    let lat_count = state.metrics.latency_count.load(std::sync::atomic::Ordering::Relaxed);
    let lat_sum = state.metrics.latency_sum_micros.load(std::sync::atomic::Ordering::Relaxed);
    let avg_latency_ms = if lat_count > 0 {
        (((lat_sum as f64 / lat_count as f64) / 1000.0) * 100.0).round() / 100.0
    } else {
        0.0
    };

    Ok(Json(SloStatusDto {
        target_availability_pct: target,
        availability_pct,
        error_budget_remaining_pct,
        total_responses: total,
        errors_5xx: s5,
        avg_latency_ms,
        slo_breached: availability_pct < target,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct DbLockSummaryDto {
    pub mode: String,
    pub granted: bool,
    pub count: i64,
}

pub async fn admin_db_lock_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<DbLockSummaryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, DbLockSummaryDto>(
        r#"
        SELECT mode::text AS mode, granted, COUNT(*)::BIGINT AS count
        FROM pg_locks
        WHERE database = (SELECT oid FROM pg_database WHERE datname = current_database())
        GROUP BY mode, granted
        ORDER BY granted ASC, count DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LatencyPercentilesDto {
    pub sample_count: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub buckets_le_5_25_100_250_1000_inf: [u64; 6],
}

pub(super) fn estimate_histogram_quantile_ms(counts: &[u64; 6], q: f64) -> f64 {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return 0.0;
    }
    let target = (total as f64 * q).ceil().max(1.0) as u64;
    let upper_ms: [f64; 6] = [5.0, 25.0, 100.0, 250.0, 1000.0, 2500.0];
    let mut cumulative = 0u64;
    for (idx, &c) in counts.iter().enumerate() {
        cumulative += c;
        if cumulative >= target {
            return upper_ms[idx];
        }
    }
    2500.0
}

pub async fn admin_latency_percentiles(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<LatencyPercentilesDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let mut counts = [0u64; 6];
    for (i, b) in state.metrics.latency_buckets.iter().enumerate() {
        counts[i] = b.load(std::sync::atomic::Ordering::Relaxed);
    }
    let total: u64 = counts.iter().sum();

    Ok(Json(LatencyPercentilesDto {
        sample_count: total,
        p50_ms: estimate_histogram_quantile_ms(&counts, 0.50),
        p95_ms: estimate_histogram_quantile_ms(&counts, 0.95),
        p99_ms: estimate_histogram_quantile_ms(&counts, 0.99),
        buckets_le_5_25_100_250_1000_inf: counts,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbTxStatsDto {
    pub xact_commit: i64,
    pub xact_rollback: i64,
    pub rollback_ratio_pct: f64,
    pub deadlocks: i64,
    pub temp_files: i64,
}

pub async fn admin_db_tx_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbTxStatsDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (xact_commit, xact_rollback, deadlocks, temp_files): (i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COALESCE(xact_commit, 0)::BIGINT,
            COALESCE(xact_rollback, 0)::BIGINT,
            COALESCE(deadlocks, 0)::BIGINT,
            COALESCE(temp_files, 0)::BIGINT
        FROM pg_stat_database
        WHERE datname = current_database()
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let total = xact_commit + xact_rollback;
    let rollback_ratio_pct = if total > 0 {
        (((xact_rollback as f64 / total as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(DbTxStatsDto {
        xact_commit,
        xact_rollback,
        rollback_ratio_pct,
        deadlocks,
        temp_files,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PoolHealthDto {
    pub db_connected: bool,
    pub pool_size: u32,
    pub pool_idle: usize,
    pub pool_active: usize,
    pub pool_utilization_pct: f64,
    pub read_replica_connected: bool,
    pub draining: bool,
}

pub async fn admin_pool_health(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<PoolHealthDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let (db_connected, pool_size, pool_idle) = match &state.db {
        Some(p) => (true, p.size(), p.num_idle()),
        None => (false, 0, 0),
    };
    let pool_active = (pool_size as usize).saturating_sub(pool_idle);
    let pool_utilization_pct = if pool_size > 0 {
        (((pool_active as f64 / pool_size as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };
    let read_replica_connected = state
        .metrics
        .read_db
        .read()
        .map(|g| g.is_some())
        .unwrap_or(false);

    Ok(Json(PoolHealthDto {
        db_connected,
        pool_size,
        pool_idle,
        pool_active,
        pool_utilization_pct,
        read_replica_connected,
        draining: state.metrics.is_draining(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableIndexCoverageDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub index_usage_pct: f64,
}

pub async fn admin_db_index_coverage(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableIndexCoverageDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, TableIndexCoverageDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(
                ROUND(100.0 * idx_scan / NULLIF(seq_scan + idx_scan, 0), 2)::FLOAT8,
                100.0
            ) AS index_usage_pct
        FROM pg_stat_user_tables
        WHERE (seq_scan + idx_scan) > 0
        ORDER BY index_usage_pct ASC, n_live_tup DESC
        LIMIT 12
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorRouteDto {
    pub route: String,
    pub requests: u64,
    pub errors_4xx: u64,
    pub errors_5xx: u64,
    pub error_rate_pct: f64,
}

pub async fn admin_error_routes(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<ErrorRouteDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let mut rows: Vec<ErrorRouteDto> = state
        .metrics
        .top_route_stats(100)
        .into_iter()
        .filter(|r| r.errors_4xx > 0 || r.errors_5xx > 0)
        .map(|r| {
            let errs = r.errors_4xx + r.errors_5xx;
            let error_rate_pct = if r.requests > 0 {
                (((errs as f64 / r.requests as f64) * 10_000.0).round()) / 100.0
            } else {
                0.0
            };
            ErrorRouteDto {
                route: r.route,
                requests: r.requests,
                errors_4xx: r.errors_4xx,
                errors_5xx: r.errors_5xx,
                error_rate_pct,
            }
        })
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.errors_5xx * 1000 + r.errors_4xx));
    rows.truncate(15);
    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DbStorageSummaryDto {
    pub total_db_mb: f64,
    pub tables_mb: f64,
    pub indexes_mb: f64,
    pub index_to_table_pct: f64,
}

pub async fn admin_db_storage_summary(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<DbStorageSummaryDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let (total_bytes, tables_bytes, indexes_bytes): (i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            pg_database_size(current_database())::BIGINT,
            COALESCE(SUM(pg_table_size(relid)), 0)::BIGINT,
            COALESCE(SUM(pg_indexes_size(relid)), 0)::BIGINT
        FROM pg_stat_user_tables
        "#,
    )
    .fetch_one(&pool)
    .await?;

    let to_mb = |b: i64| ((b as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
    let index_to_table_pct = if tables_bytes > 0 {
        (((indexes_bytes as f64 / tables_bytes as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };

    Ok(Json(DbStorageSummaryDto {
        total_db_mb: to_mb(total_bytes),
        tables_mb: to_mb(tables_bytes),
        indexes_mb: to_mb(indexes_bytes),
        index_to_table_pct,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AppCacheEfficiencyDto {
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_coalesced: u64,
    pub hit_rate_pct: f64,
}

pub async fn admin_app_cache_efficiency(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<AppCacheEfficiencyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let hits = state.metrics.cache_hits.load(std::sync::atomic::Ordering::Relaxed);
    let misses = state.metrics.cache_misses.load(std::sync::atomic::Ordering::Relaxed);
    let coalesced = state.metrics.cache_coalesced.load(std::sync::atomic::Ordering::Relaxed);
    let total = hits + misses;
    let hit_rate_pct = if total > 0 {
        (((hits as f64 / total as f64) * 10_000.0).round()) / 100.0
    } else {
        0.0
    };
    Ok(Json(AppCacheEfficiencyDto {
        cache_hits: hits,
        cache_misses: misses,
        cache_coalesced: coalesced,
        hit_rate_pct,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct BloatCandidateDto {
    pub table_name: String,
    pub live_tuples: i64,
    pub dead_tuples: i64,
    pub dead_ratio_pct: f64,
}

pub async fn admin_db_top_bloat_candidates(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<BloatCandidateDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, BloatCandidateDto>(
        r#"
        SELECT
            relname::text AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS live_tuples,
            COALESCE(n_dead_tup, 0)::BIGINT AS dead_tuples,
            COALESCE(
                ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8,
                0.0
            ) AS dead_ratio_pct
        FROM pg_stat_user_tables
        ORDER BY dead_ratio_pct DESC, n_dead_tup DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResetRouteStatsResponse {
    pub cleared_routes: usize,
    pub cleared_slow_samples: usize,
}

pub async fn admin_reset_route_stats(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ResetRouteStatsResponse>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let (cleared_routes, cleared_slow_samples) =
        state.metrics.reset_route_stats_and_slow_endpoints();
    if let Some(pool) = &state.db {
        record_audit_log(
            pool,
            auth.user_id,
            &auth.role,
            "infra.reset_route_stats",
            "metrics",
            None,
            serde_json::json!({
                "cleared_routes": cleared_routes,
                "cleared_slow_samples": cleared_slow_samples
            }),
            None,
        )
        .await;
    }
    Ok(Json(ResetRouteStatsResponse {
        cleared_routes,
        cleared_slow_samples,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct LongQueryDto {
    pub pid: i32,
    pub state: String,
    pub duration_secs: f64,
    pub query_preview: String,
}

pub async fn admin_db_long_queries(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<LongQueryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, LongQueryDto>(
        r#"
        SELECT
            pid,
            COALESCE(state, 'unknown') AS state,
            COALESCE(ROUND(EXTRACT(EPOCH FROM (NOW() - query_start))::NUMERIC, 2)::FLOAT8, 0.0) AS duration_secs,
            LEFT(COALESCE(query, ''), 120) AS query_preview
        FROM pg_stat_activity
        WHERE datname = current_database()
          AND state = 'active'
          AND pid <> pg_backend_pid()
          AND query_start < NOW() - INTERVAL '1 second'
        ORDER BY duration_secs DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SreHealthDigestDto {
    pub status: &'static str,
    pub uptime_seconds: u64,
    pub availability_pct: f64,
    pub pool_utilization_pct: f64,
    pub outbox_pending: i64,
    pub maintenance_mode: bool,
    pub kafka_circuit: &'static str,
    pub storage_circuit: &'static str,
    pub mailer_circuit: &'static str,
}

pub async fn admin_infra_health_digest(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SreHealthDigestDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let s2 = state.metrics.status_2xx.load(std::sync::atomic::Ordering::Relaxed);
    let s4 = state.metrics.status_4xx.load(std::sync::atomic::Ordering::Relaxed);
    let s5 = state.metrics.status_5xx.load(std::sync::atomic::Ordering::Relaxed);
    let total = s2 + s4 + s5;
    let availability_pct = if total > 0 {
        ((((total - s5) as f64 / total as f64) * 100_000.0).round()) / 1000.0
    } else {
        100.0
    };
    let (pool_size, pool_utilization_pct, outbox_pending) = match &state.db {
        Some(p) => {
            let sz = p.size();
            let active = (sz as usize).saturating_sub(p.num_idle());
            let util = if sz > 0 {
                (((active as f64 / sz as f64) * 10_000.0).round()) / 100.0
            } else {
                0.0
            };
            let pend: i64 =
                sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM outbox_events WHERE status = 'pending'")
                    .fetch_one(p)
                    .await
                    .unwrap_or(0);
            (sz, util, pend)
        }
        None => (0, 0.0, 0),
    };
    let maintenance = state.metrics.is_maintenance_mode();
    let status = if maintenance {
        "maintenance"
    } else if availability_pct < 99.9 || (pool_size >= 4 && pool_utilization_pct > 90.0) {
        "degraded"
    } else {
        "healthy"
    };

    Ok(Json(SreHealthDigestDto {
        status,
        uptime_seconds: state.metrics.started_at.elapsed().as_secs(),
        availability_pct,
        pool_utilization_pct,
        outbox_pending,
        maintenance_mode: maintenance,
        kafka_circuit: state.metrics.kafka_cb.state_label(),
        storage_circuit: state.metrics.storage_cb.state_label(),
        mailer_circuit: state.metrics.mailer_cb.state_label(),
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MigrationHistoryDto {
    pub version: i64,
    pub description: String,
    pub success: bool,
    pub execution_time_ms: i64,
    pub installed_on: DateTime<Utc>,
}

pub async fn admin_db_migration_history(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<MigrationHistoryDto>>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let rows = sqlx::query_as::<_, MigrationHistoryDto>(
        r#"
        SELECT
            version,
            description,
            success,
            (execution_time / 1000000)::BIGINT AS execution_time_ms,
            installed_on
        FROM _sqlx_migrations
        ORDER BY version DESC
        LIMIT 15
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RateLimitPolicyDto {
    pub max_inflight_requests: usize,
    pub request_timeout_secs: u64,
    pub max_body_limit_bytes: usize,
    pub slow_budget_ms: u64,
    pub login_lockout_window_secs: u64,
    pub webhook_replay_window_secs: u64,
}

pub async fn admin_rate_limit_policy(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<RateLimitPolicyDto>, AppError> {
    if auth.role != "admin" {
        return Err(AppError::Forbidden("admin role required".to_string()));
    }
    Ok(Json(RateLimitPolicyDto {
        max_inflight_requests: state.config.max_inflight_requests,
        request_timeout_secs: state.config.request_timeout_secs,
        max_body_limit_bytes: 5 * 1024 * 1024,
        slow_budget_ms: crate::state::SLOW_ENDPOINT_BUDGET_MS,
        login_lockout_window_secs: 900,
        webhook_replay_window_secs: 600,
    }))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableAutovacuumPressureDto {
    pub table_name: String,
    pub n_live_tup: i64,
    pub n_dead_tup: i64,
    pub dead_tuple_pct: f64,
    pub autovacuum_count: i64,
    pub last_autovacuum: Option<DateTime<Utc>>,
}

pub async fn admin_db_autovacuum_pressure(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableAutovacuumPressureDto>>, AppError> {
    crate::modules::guards::require_admin(&auth)?;
    let pool = state.require_read_db()?;

    let rows = sqlx::query_as::<_, TableAutovacuumPressureDto>(
        r#"
        SELECT
            relname::TEXT AS table_name,
            COALESCE(n_live_tup, 0)::BIGINT AS n_live_tup,
            COALESCE(n_dead_tup, 0)::BIGINT AS n_dead_tup,
            COALESCE(ROUND(100.0 * n_dead_tup / NULLIF(n_live_tup + n_dead_tup, 0), 2)::FLOAT8, 0.0) AS dead_tuple_pct,
            COALESCE(autovacuum_count, 0)::BIGINT AS autovacuum_count,
            last_autovacuum
        FROM pg_stat_user_tables
        ORDER BY n_dead_tup DESC, n_live_tup DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct TableSeqScanAuditDto {
    pub table_name: String,
    pub seq_scan: i64,
    pub idx_scan: i64,
    pub seq_scan_pct: f64,
    pub seq_tup_read: i64,
    pub n_live_tup: i64,
}

pub async fn admin_db_seq_scan_audit(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<Vec<TableSeqScanAuditDto>>, AppError> {
    crate::modules::guards::require_admin(&auth)?;
    let pool = state.require_read_db()?;

    let rows = sqlx::query_as::<_, TableSeqScanAuditDto>(
        r#"
        SELECT
            relname::TEXT AS table_name,
            COALESCE(seq_scan, 0)::BIGINT AS seq_scan,
            COALESCE(idx_scan, 0)::BIGINT AS idx_scan,
            COALESCE(ROUND(100.0 * seq_scan / NULLIF(seq_scan + idx_scan, 0), 2)::FLOAT8, 0.0) AS seq_scan_pct,
            COALESCE(seq_tup_read, 0)::BIGINT AS seq_tup_read,
            COALESCE(n_live_tup, 0)::BIGINT AS n_live_tup
        FROM pg_stat_user_tables
        ORDER BY seq_tup_read DESC, seq_scan DESC
        LIMIT 20
        "#,
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows))
}
