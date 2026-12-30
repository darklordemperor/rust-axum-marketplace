use axum::{
    Json, Router,
    extract::{Multipart, Path, State},
    http::{StatusCode, header::CONTENT_TYPE},
    response::IntoResponse,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::AuthUser, error::AppError, modules::commerce::record_audit_log, state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_check))
        .route("/health/live", get(liveness_probe))
        .route("/health/ready", get(readiness_probe))
        .route("/metrics", get(runtime_metrics))
        .route("/metrics/prometheus", get(prometheus_metrics))
        .route("/api/v1/currency/rates", get(get_currency_rates))
        .route("/api/v1/system/outbox", get(list_outbox_events))
        .route("/api/v1/admin/outbox/dead-letter", get(list_dead_letter_outbox))
        .route("/api/v1/admin/outbox/replay", post(replay_dead_letter_outbox))
        .route("/api/v1/admin/outbox/{id}/retry", post(retry_outbox_event))
        .route("/api/v1/admin/db/status", get(admin_db_status))
        .route("/api/v1/admin/db/indexes-health", get(admin_db_indexes_health))
        .route(
            "/api/v1/admin/system/maintenance",
            get(get_maintenance_mode).post(set_maintenance_mode),
        )
        .route("/api/v1/admin/cache/stats", get(admin_cache_stats))
        .route("/api/v1/admin/cache/invalidate", post(admin_cache_invalidate))
        .route("/api/v1/admin/system/dependencies", get(admin_dependencies_health))
        .route("/api/v1/admin/security/summary", get(admin_security_summary))
        .route(
            "/api/v1/admin/security/api-keys-audit",
            get(admin_api_keys_audit),
        )
        .route("/api/v1/admin/db/vacuum-stats", get(admin_db_vacuum_stats))
        .route("/api/v1/admin/db/table-sizes", get(admin_db_table_sizes))
        .route("/api/v1/admin/db/active-queries", get(admin_db_active_queries))
        .route(
            "/api/v1/admin/db/connections-summary",
            get(admin_db_connections_summary),
        )
        .route(
            "/api/v1/admin/infra/circuit-breakers",
            get(admin_list_circuit_breakers),
        )
        .route(
            "/api/v1/admin/infra/circuit-breakers/{name}/reset",
            post(admin_reset_circuit_breaker),
        )
        .route(
            "/api/v1/admin/infra/slow-endpoints",
            get(admin_list_slow_endpoints),
        )
        .route(
            "/api/v1/admin/infra/route-stats",
            get(admin_list_route_stats),
        )
        .route(
            "/api/v1/admin/infra/outbox-health",
            get(admin_outbox_health),
        )
        .route(
            "/api/v1/admin/infra/config-summary",
            get(admin_config_summary),
        )
        .route(
            "/api/v1/admin/infra/slo-status",
            get(admin_slo_status),
        )
        .route(
            "/api/v1/admin/infra/latency-percentiles",
            get(admin_latency_percentiles),
        )
        .route(
            "/api/v1/admin/infra/pool-health",
            get(admin_pool_health),
        )
        .route(
            "/api/v1/admin/infra/error-routes",
            get(admin_error_routes),
        )
        .route(
            "/api/v1/admin/infra/cache-efficiency",
            get(admin_app_cache_efficiency),
        )
        .route(
            "/api/v1/admin/infra/reset-route-stats",
            post(admin_reset_route_stats),
        )
        .route(
            "/api/v1/admin/infra/health-digest",
            get(admin_infra_health_digest),
        )
        .route(
            "/api/v1/admin/infra/db-autovacuum-pressure",
            get(admin_db_autovacuum_pressure),
        )
        .route(
            "/api/v1/admin/infra/db-seq-scan-audit",
            get(admin_db_seq_scan_audit),
        )
        .route(
            "/api/v1/admin/security/rate-limit-policy",
            get(admin_rate_limit_policy),
        )
        .route(
            "/api/v1/admin/db/cache-efficiency",
            get(admin_db_cache_efficiency),
        )
        .route(
            "/api/v1/admin/db/idle-transactions",
            get(admin_db_idle_transactions),
        )
        .route(
            "/api/v1/admin/db/wal-stats",
            get(admin_db_wal_stats),
        )
        .route(
            "/api/v1/admin/db/analyze-freshness",
            get(admin_db_analyze_freshness),
        )
        .route(
            "/api/v1/admin/db/lock-summary",
            get(admin_db_lock_summary),
        )
        .route(
            "/api/v1/admin/db/tx-stats",
            get(admin_db_tx_stats),
        )
        .route(
            "/api/v1/admin/db/index-coverage",
            get(admin_db_index_coverage),
        )
        .route(
            "/api/v1/admin/db/storage-summary",
            get(admin_db_storage_summary),
        )
        .route(
            "/api/v1/admin/db/top-bloat-candidates",
            get(admin_db_top_bloat_candidates),
        )
        .route(
            "/api/v1/admin/db/long-queries",
            get(admin_db_long_queries),
        )
        .route(
            "/api/v1/admin/db/migration-history",
            get(admin_db_migration_history),
        )
        .route("/api/v1/admin/system/runtime", get(admin_runtime_info))
        .route(
            "/api/v1/admin/system/traffic-summary",
            get(admin_traffic_summary),
        )
        .route("/api/v1/uploads/product-image", post(upload_product_image))
}

mod health;
mod ops;
mod sre_and_db;
mod observability;

pub use health::*;
pub use ops::*;
pub use sre_and_db::*;
pub use observability::*;
