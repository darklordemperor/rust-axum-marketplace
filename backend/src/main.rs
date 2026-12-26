use std::{net::SocketAddr, sync::Arc};

use marketplace_api::{
    build_router,
    config::AppConfig,
    infra::{
        kafka::KafkaPublisher, kafka_consumer::spawn_kafka_consumer, mailer::Mailer,
        outbox::spawn_outbox_worker, redis::RedisCache, storage::ObjectStorage,
    },
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let config = AppConfig::from_env();

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,marketplace_api=debug,tower_http=debug".into());

    if config.log_format.eq_ignore_ascii_case("json") {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(tracing_subscriber::fmt::layer().json())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(tracing_subscriber::fmt::layer())
            .init();
    }

    let db = match PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
    {
        Ok(pool) => {
            if let Err(err) = sqlx::migrate!("./migrations").run(&pool).await {
                tracing::error!(error = %err, "database migration failed");
                std::process::exit(1);
            }
            tracing::info!("connected to PostgreSQL 18 and applied migrations");
            Some(pool)
        }
        Err(err) => {
            tracing::warn!(error = %err, "PostgreSQL unavailable on startup; degraded mode");
            None
        }
    };

    let redis = match RedisCache::connect(&config.redis_url).await {
        Ok(cache) => {
            tracing::info!("connected to Redis cache & rate limiter");
            Some(cache)
        }
        Err(err) => {
            tracing::warn!(error = %err, "Redis unavailable on startup; caching disabled");
            None
        }
    };

    let kafka = match KafkaPublisher::connect(&config.kafka_brokers, &config.kafka_topic_orders)
        .await
    {
        Ok(pub_client) => {
            tracing::info!(brokers = %config.kafka_brokers, "connected to Kafka (KRaft)");
            Some(Arc::new(pub_client))
        }
        Err(err) => {
            tracing::warn!(error = %err, "Kafka unavailable on startup; outbox will stay local");
            None
        }
    };

    let storage = ObjectStorage::new(config.s3_endpoint.clone(), config.s3_bucket.clone());
    let mailer = Mailer::new(
        config.smtp_host.clone(),
        config.smtp_port,
        config.smtp_from.clone(),
    );

    let addr: SocketAddr = config
        .bind_addr()
        .parse()
        .expect("APP_HOST:APP_PORT must be a valid socket address");

    let state = AppState {
        db,
        redis,
        kafka,
        storage,
        mailer,
        chat_hub: ChatHub::default(),
        notification_hub: NotificationHub::default(),
        config,
        metrics: Arc::new(RuntimeMetrics::new()),
    };

    spawn_outbox_worker(state.clone());
    spawn_kafka_consumer(state.clone());
    marketplace_api::modules::orders::spawn_payment_reaper(state.clone());

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");

    tracing::info!(%addr, "marketplace-api modular monolith listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server exited with error");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received, draining connections");
}
