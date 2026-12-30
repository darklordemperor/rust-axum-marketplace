use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use sqlx::PgPool;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::{
    config::AppConfig,
    infra::{
        kafka::KafkaPublisher, loki::LokiShipper, mailer::Mailer,
        otlp::{OtlpExporter, TraceSpanRecord},
        redis::RedisCache, resilience::CircuitBreaker, singleflight::Singleflight,
        storage::ObjectStorage,
    },
};

#[derive(Clone, Default)]
pub struct ChatHub {
    rooms: Arc<RwLock<HashMap<Uuid, broadcast::Sender<String>>>>,
}

impl ChatHub {
    pub fn sender_for(&self, order_id: Uuid) -> broadcast::Sender<String> {
        if let Ok(guard) = self.rooms.read()
            && let Some(tx) = guard.get(&order_id)
        {
            return tx.clone();
        }
        let mut guard = self.rooms.write().expect("chat hub lock poisoned");
        guard
            .entry(order_id)
            .or_insert_with(|| broadcast::channel(64).0)
            .clone()
    }
}

#[derive(Clone, Default)]
pub struct NotificationHub {
    channels: Arc<RwLock<HashMap<Uuid, broadcast::Sender<String>>>>,
}

impl NotificationHub {
    pub fn sender_for(&self, user_id: Uuid) -> broadcast::Sender<String> {
        if let Ok(guard) = self.channels.read()
            && let Some(tx) = guard.get(&user_id)
        {
            return tx.clone();
        }
        let mut guard = self
            .channels
            .write()
            .expect("notification hub lock poisoned");
        guard
            .entry(user_id)
            .or_insert_with(|| broadcast::channel(64).0)
            .clone()
    }

    pub fn publish(&self, user_id: Uuid, payload_json: String) {
        if let Ok(guard) = self.channels.read()
            && let Some(tx) = guard.get(&user_id)
        {
            let _ = tx.send(payload_json);
        }
    }
}

/// Lock-free latency histogram buckets in milliseconds:
/// <=5ms, <=25ms, <=100ms, <=250ms, <=1000ms, +Inf.
pub const LATENCY_BUCKET_BOUNDS_SECS: [f64; 5] = [0.005, 0.025, 0.1, 0.25, 1.0];

pub const SLOW_ENDPOINT_BUDGET_MS: u64 = 200;

#[derive(Debug, Clone, Serialize)]
pub struct SlowEndpointSample {
    pub method: String,
    pub path: String,
    pub status: u16,
    pub elapsed_ms: u64,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct RouteStatEntry {
    pub requests: u64,
    pub errors_4xx: u64,
    pub errors_5xx: u64,
    pub total_micros: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteStatDto {
    pub route: String,
    pub requests: u64,
    pub errors_4xx: u64,
    pub errors_5xx: u64,
    pub avg_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderLabConfig {
    pub categories: String,
    pub product_detail: String,
    pub shop_storefront: String,
    pub catalog_search: String,
    pub flash_sales: String,
    pub orders_console: String,
    pub isr_ttl_secs: u64,
    pub stream_chunk_delay_ms: u64,
}

impl Default for RenderLabConfig {
    fn default() -> Self {
        Self {
            categories: "isr".to_string(),
            product_detail: "ssr".to_string(),
            shop_storefront: "ssr".to_string(),
            catalog_search: "html_fragment".to_string(),
            flash_sales: "islands".to_string(),
            orders_console: "csr".to_string(),
            isr_ttl_secs: 60,
            stream_chunk_delay_ms: 120,
        }
    }
}

#[derive(Debug)]
pub struct RuntimeMetrics {
    pub started_at: Instant,
    pub total_requests: AtomicU64,
    pub outbox_published: AtomicU64,
    pub outbox_retries: AtomicU64,
    pub outbox_dead_letter: AtomicU64,
    pub kafka_consumed: AtomicU64,
    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
    pub cache_coalesced: AtomicU64,
    pub load_shed_total: AtomicU64,
    pub timeouts_total: AtomicU64,
    pub slow_queries_total: AtomicU64,
    pub auth_lockouts_total: AtomicU64,
    pub refresh_reuse_detected_total: AtomicU64,
    pub webhook_replays_blocked_total: AtomicU64,
    pub high_risk_checkouts_total: AtomicU64,
    pub status_2xx: AtomicU64,
    pub status_4xx: AtomicU64,
    pub status_5xx: AtomicU64,
    pub latency_buckets: [AtomicU64; 6],
    pub latency_sum_micros: AtomicU64,
    pub latency_count: AtomicU64,
    pub draining: AtomicBool,
    pub maintenance_mode: AtomicBool,
    pub blocked_ips: RwLock<HashSet<String>>,
    pub kafka_cb: CircuitBreaker,
    pub storage_cb: CircuitBreaker,
    pub mailer_cb: CircuitBreaker,
    pub catalog_sf: Singleflight<String>,
    pub loki: RwLock<Option<LokiShipper>>,
    pub otlp: RwLock<Option<OtlpExporter>>,
    pub read_db: RwLock<Option<PgPool>>,
    pub login_failures: RwLock<HashMap<String, (u32, Instant)>>,
    pub webhook_nonces: RwLock<HashMap<String, Instant>>,
    pub slow_endpoints: RwLock<VecDeque<SlowEndpointSample>>,
    pub route_stats: RwLock<HashMap<String, RouteStatEntry>>,
    pub render_lab_config: RwLock<RenderLabConfig>,
    pub isr_html_cache: RwLock<HashMap<String, (String, String, Instant)>>,
}

impl RuntimeMetrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            total_requests: AtomicU64::new(0),
            outbox_published: AtomicU64::new(0),
            outbox_retries: AtomicU64::new(0),
            outbox_dead_letter: AtomicU64::new(0),
            kafka_consumed: AtomicU64::new(0),
            cache_hits: AtomicU64::new(0),
            cache_misses: AtomicU64::new(0),
            cache_coalesced: AtomicU64::new(0),
            load_shed_total: AtomicU64::new(0),
            timeouts_total: AtomicU64::new(0),
            slow_queries_total: AtomicU64::new(0),
            auth_lockouts_total: AtomicU64::new(0),
            refresh_reuse_detected_total: AtomicU64::new(0),
            webhook_replays_blocked_total: AtomicU64::new(0),
            high_risk_checkouts_total: AtomicU64::new(0),
            status_2xx: AtomicU64::new(0),
            status_4xx: AtomicU64::new(0),
            status_5xx: AtomicU64::new(0),
            latency_buckets: [
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
                AtomicU64::new(0),
            ],
            latency_sum_micros: AtomicU64::new(0),
            latency_count: AtomicU64::new(0),
            draining: AtomicBool::new(false),
            maintenance_mode: AtomicBool::new(false),
            blocked_ips: RwLock::new(HashSet::new()),
            kafka_cb: CircuitBreaker::new("kafka", 3, Duration::from_secs(30)),
            storage_cb: CircuitBreaker::new("storage", 3, Duration::from_secs(30)),
            mailer_cb: CircuitBreaker::new("mailer", 3, Duration::from_secs(30)),
            catalog_sf: Singleflight::new(),
            loki: RwLock::new(None),
            otlp: RwLock::new(None),
            read_db: RwLock::new(None),
            login_failures: RwLock::new(HashMap::new()),
            webhook_nonces: RwLock::new(HashMap::new()),
            slow_endpoints: RwLock::new(VecDeque::with_capacity(50)),
            route_stats: RwLock::new(HashMap::new()),
            render_lab_config: RwLock::new(RenderLabConfig::default()),
            isr_html_cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn inc_auth_lockout(&self) {
        self.auth_lockouts_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_refresh_reuse(&self) {
        self.refresh_reuse_detected_total
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_webhook_replay_blocked(&self) {
        self.webhook_replays_blocked_total
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_high_risk_checkout(&self) {
        self.high_risk_checkouts_total
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn is_maintenance_mode(&self) -> bool {
        self.maintenance_mode.load(Ordering::Relaxed)
    }

    pub fn set_maintenance_mode(&self, enabled: bool) {
        self.maintenance_mode.store(enabled, Ordering::Relaxed);
    }

    pub fn is_ip_blocked(&self, ip: &str) -> bool {
        self.blocked_ips
            .read()
            .map(|set| set.contains(ip))
            .unwrap_or(false)
    }

    pub fn set_ip_blocked(&self, ip: String, blocked: bool) {
        if let Ok(mut set) = self.blocked_ips.write() {
            if blocked {
                set.insert(ip);
            } else {
                set.remove(&ip);
            }
        }
    }

    pub fn record_slow_endpoint(&self, method: &str, path: &str, status: u16, elapsed_ms: u64) {
        if let Ok(mut buf) = self.slow_endpoints.write() {
            if buf.len() >= 50 {
                buf.pop_front();
            }
            buf.push_back(SlowEndpointSample {
                method: method.to_string(),
                path: path.to_string(),
                status,
                elapsed_ms,
                recorded_at: Utc::now(),
            });
        }
    }

    pub fn recent_slow_endpoints(&self) -> Vec<SlowEndpointSample> {
        self.slow_endpoints
            .read()
            .map(|buf| buf.iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    pub fn record_route_stat(&self, method: &str, path: &str, status: u16, elapsed_micros: u64) {
        let normalized = path
            .split('/')
            .map(|seg| {
                if seg.len() == 36 && Uuid::parse_str(seg).is_ok() {
                    "{id}"
                } else {
                    seg
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        let key = format!("{method} {normalized}");
        if let Ok(mut map) = self.route_stats.write()
            && (map.len() < 250 || map.contains_key(&key))
        {
            let entry = map.entry(key).or_default();
            entry.requests += 1;
            entry.total_micros = entry.total_micros.saturating_add(elapsed_micros);
            if (400..500).contains(&status) {
                entry.errors_4xx += 1;
            } else if status >= 500 {
                entry.errors_5xx += 1;
            }
        }
    }

    pub fn top_route_stats(&self, limit: usize) -> Vec<RouteStatDto> {
        let mut items: Vec<RouteStatDto> = self
            .route_stats
            .read()
            .map(|map| {
                map.iter()
                    .map(|(route, st)| {
                        let avg_ms = if st.requests > 0 {
                            (((st.total_micros as f64 / st.requests as f64) / 1000.0) * 100.0)
                                .round()
                                / 100.0
                        } else {
                            0.0
                        };
                        RouteStatDto {
                            route: route.clone(),
                            requests: st.requests,
                            errors_4xx: st.errors_4xx,
                            errors_5xx: st.errors_5xx,
                            avg_ms,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        items.sort_by_key(|a| std::cmp::Reverse(a.requests));
        items.truncate(limit);
        items
    }

    pub fn reset_route_stats_and_slow_endpoints(&self) -> (usize, usize) {
        let cleared_routes = self
            .route_stats
            .write()
            .map(|mut m| {
                let n = m.len();
                m.clear();
                n
            })
            .unwrap_or(0);
        let cleared_slow = self
            .slow_endpoints
            .write()
            .map(|mut b| {
                let n = b.len();
                b.clear();
                n
            })
            .unwrap_or(0);
        (cleared_routes, cleared_slow)
    }

    /// In-memory fallback login failure tracker (15-min sliding window).
    pub fn record_login_failure_local(&self, email: &str) -> u32 {
        let mut map = self
            .login_failures
            .write()
            .expect("login_failures lock poisoned");
        let now = Instant::now();
        let entry = map.entry(email.to_string()).or_insert((0, now));
        if entry.1.elapsed() > Duration::from_secs(900) {
            *entry = (1, now);
        } else {
            entry.0 += 1;
        }
        entry.0
    }

    pub fn is_login_locked_local(&self, email: &str, max_attempts: u32) -> bool {
        if let Ok(map) = self.login_failures.read()
            && let Some((count, ts)) = map.get(email)
        {
            return ts.elapsed() <= Duration::from_secs(900) && *count >= max_attempts;
        }
        false
    }

    pub fn clear_login_failures_local(&self, email: &str) {
        if let Ok(mut map) = self.login_failures.write() {
            map.remove(email);
        }
    }

    /// In-memory fallback webhook nonce deduplicator (10-min window). Returns `true` if fresh, `false` if replay.
    pub fn claim_webhook_nonce_local(&self, nonce: &str) -> bool {
        let mut map = self
            .webhook_nonces
            .write()
            .expect("webhook_nonces lock poisoned");
        let now = Instant::now();
        map.retain(|_, ts| ts.elapsed() <= Duration::from_secs(600));
        if map.contains_key(nonce) {
            return false;
        }
        map.insert(nonce.to_string(), now);
        true
    }

    pub fn set_loki(&self, shipper: LokiShipper) {
        if let Ok(mut g) = self.loki.write() {
            *g = Some(shipper);
        }
    }

    pub fn set_otlp(&self, exporter: OtlpExporter) {
        if let Ok(mut g) = self.otlp.write() {
            *g = Some(exporter);
        }
    }

    pub fn set_read_db(&self, pool: PgPool) {
        if let Ok(mut g) = self.read_db.write() {
            *g = Some(pool);
        }
    }

    pub fn record_span(&self, span: TraceSpanRecord) {
        if let Ok(g) = self.otlp.read()
            && let Some(exporter) = g.as_ref()
        {
            exporter.record(span);
        }
    }

    pub fn log_to_loki(&self, level: &'static str, line: String) {
        if let Ok(g) = self.loki.read()
            && let Some(shipper) = g.as_ref()
        {
            shipper.push(level, line);
        }
    }

    pub fn set_draining(&self, draining: bool) {
        self.draining.store(draining, Ordering::Release);
    }

    pub fn is_draining(&self) -> bool {
        self.draining.load(Ordering::Acquire)
    }

    pub fn inc_outbox_retry(&self) {
        self.outbox_retries.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_outbox_dead_letter(&self) {
        self.outbox_dead_letter.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_cache_coalesced(&self) {
        self.cache_coalesced.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_load_shed(&self) {
        self.load_shed_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_timeout(&self) {
        self.timeouts_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_slow_query(&self) {
        self.slow_queries_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_requests(&self) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_http_response(&self, status_code: u16, elapsed_micros: u64) {
        match status_code {
            200..=399 => {
                self.status_2xx.fetch_add(1, Ordering::Relaxed);
            }
            400..=499 => {
                self.status_4xx.fetch_add(1, Ordering::Relaxed);
            }
            _ => {
                self.status_5xx.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.latency_sum_micros
            .fetch_add(elapsed_micros, Ordering::Relaxed);
        self.latency_count.fetch_add(1, Ordering::Relaxed);

        let secs = elapsed_micros as f64 / 1_000_000.0;
        for (i, bound) in LATENCY_BUCKET_BOUNDS_SECS.iter().enumerate() {
            if secs <= *bound {
                self.latency_buckets[i].fetch_add(1, Ordering::Relaxed);
            }
        }
        self.latency_buckets[5].fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_outbox_published(&self) {
        self.outbox_published.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_kafka_consumed(&self) {
        self.kafka_consumed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_cache_hit(&self) {
        self.cache_hits.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_cache_miss(&self) {
        self.cache_misses.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> (u64, u64, u64, u64, u64, u64) {
        (
            self.started_at.elapsed().as_secs(),
            self.total_requests.load(Ordering::Relaxed),
            self.outbox_published.load(Ordering::Relaxed),
            self.kafka_consumed.load(Ordering::Relaxed),
            self.cache_hits.load(Ordering::Relaxed),
            self.cache_misses.load(Ordering::Relaxed),
        )
    }

    pub fn http_snapshot(&self) -> (u64, u64, u64, [u64; 6], f64, u64) {
        let buckets = [
            self.latency_buckets[0].load(Ordering::Relaxed),
            self.latency_buckets[1].load(Ordering::Relaxed),
            self.latency_buckets[2].load(Ordering::Relaxed),
            self.latency_buckets[3].load(Ordering::Relaxed),
            self.latency_buckets[4].load(Ordering::Relaxed),
            self.latency_buckets[5].load(Ordering::Relaxed),
        ];
        let sum_secs = self.latency_sum_micros.load(Ordering::Relaxed) as f64 / 1_000_000.0;
        (
            self.status_2xx.load(Ordering::Relaxed),
            self.status_4xx.load(Ordering::Relaxed),
            self.status_5xx.load(Ordering::Relaxed),
            buckets,
            sum_secs,
            self.latency_count.load(Ordering::Relaxed),
        )
    }
}

impl Default for RuntimeMetrics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Option<PgPool>,
    pub redis: Option<RedisCache>,
    pub kafka: Option<Arc<KafkaPublisher>>,
    pub storage: ObjectStorage,
    pub mailer: Mailer,
    pub chat_hub: ChatHub,
    pub notification_hub: NotificationHub,
    pub config: AppConfig,
    pub metrics: Arc<RuntimeMetrics>,
}

impl AppState {
    /// Returns the dedicated PostgreSQL read-replica pool when `DATABASE_READ_URL` is configured,
    /// otherwise seamlessly falls back to the primary pool.
    pub fn read_db(&self) -> Option<PgPool> {
        if let Ok(g) = self.metrics.read_db.read()
            && let Some(pool) = g.as_ref()
        {
            return Some(pool.clone());
        }
        self.db.clone()
    }

    /// Returns a reference to the primary PostgreSQL write pool or `503 Service Unavailable`.
    pub fn require_db(&self) -> Result<&PgPool, crate::error::AppError> {
        self.db.as_ref().ok_or_else(|| {
            crate::error::AppError::ServiceUnavailable("Database is not connected".to_string())
        })
    }

    /// Returns the read-replica pool (or primary fallback) or `503 Service Unavailable`.
    pub fn require_read_db(&self) -> Result<PgPool, crate::error::AppError> {
        self.read_db().ok_or_else(|| {
            crate::error::AppError::ServiceUnavailable("Database is not connected".to_string())
        })
    }
}
