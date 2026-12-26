use std::collections::HashMap;
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Instant;

use sqlx::PgPool;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::{
    config::AppConfig,
    infra::{
        kafka::KafkaPublisher, mailer::Mailer, redis::RedisCache, storage::ObjectStorage,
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

#[derive(Debug)]
pub struct RuntimeMetrics {
    pub started_at: Instant,
    pub total_requests: AtomicU64,
    pub outbox_published: AtomicU64,
    pub kafka_consumed: AtomicU64,
    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
}

impl RuntimeMetrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            total_requests: AtomicU64::new(0),
            outbox_published: AtomicU64::new(0),
            kafka_consumed: AtomicU64::new(0),
            cache_hits: AtomicU64::new(0),
            cache_misses: AtomicU64::new(0),
        }
    }

    pub fn inc_requests(&self) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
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
    pub config: AppConfig,
    pub metrics: Arc<RuntimeMetrics>,
}
