use std::{net::SocketAddr, sync::Arc, time::Duration};

use marketplace_api::{
    build_router,
    config::AppConfig,
    infra::{
        kafka::KafkaPublisher, kafka_consumer::spawn_kafka_consumer, loki::LokiShipper,
        mailer::Mailer, otlp::OtlpExporter, outbox::spawn_outbox_worker, redis::RedisCache,
        storage::ObjectStorage,
    },
    state::{AppState, ChatHub, NotificationHub, RuntimeMetrics},
};
use sqlx::postgres::PgPoolOptions;
use tokio::sync::watch;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let config = AppConfig::from_env();
    if let Err(errors) = config.validate() {
        for err in errors {
            eprintln!("CONFIG VALIDATION ERROR: {err}");
        }
        std::process::exit(1);
    }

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
        .max_connections(config.db_max_connections)
        .min_connections(config.db_min_connections)
        .acquire_timeout(Duration::from_secs(config.db_acquire_timeout_secs))
        .idle_timeout(Duration::from_secs(config.db_idle_timeout_secs))
        .connect(&config.database_url)
        .await
    {
        Ok(pool) => {
            if let Err(err) = sqlx::migrate!("./migrations").run(&pool).await {
                tracing::error!(error = %err, "database migration failed");
                std::process::exit(1);
            }
            tracing::info!(
                max_connections = config.db_max_connections,
                min_connections = config.db_min_connections,
                "connected to PostgreSQL 18 and applied migrations"
            );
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

    let db_for_close = db.clone();
    let metrics = Arc::new(RuntimeMetrics::new());
    let metrics_for_shutdown = metrics.clone();

    if let Some(read_url) = &config.database_read_url {
        match PgPoolOptions::new()
            .max_connections(config.db_max_connections)
            .min_connections(config.db_min_connections)
            .acquire_timeout(Duration::from_secs(config.db_acquire_timeout_secs))
            .connect(read_url)
            .await
        {
            Ok(read_pool) => {
                tracing::info!("connected to PostgreSQL read-replica pool");
                metrics.set_read_db(read_pool);
            }
            Err(err) => {
                tracing::warn!(error = %err, "read-replica unavailable; falling back to primary DB");
            }
        }
    }

    let state = AppState {
        db,
        redis,
        kafka,
        storage,
        mailer,
        chat_hub: ChatHub::default(),
        notification_hub: NotificationHub::default(),
        config,
        metrics,
    };

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let (loki_shipper, loki_handle) = LokiShipper::spawn(
        state.config.loki_url.clone(),
        state.config.app_env.clone(),
        shutdown_rx.clone(),
    );
    state.metrics.set_loki(loki_shipper);
    let (otlp_exporter, otlp_handle) = OtlpExporter::spawn(
        state.config.otlp_endpoint.clone(),
        state.config.app_env.clone(),
        shutdown_rx.clone(),
    );
    state.metrics.set_otlp(otlp_exporter);
    state.metrics.log_to_loki(
        "info",
        serde_json::json!({
            "msg": "marketplace-api started",
            "addr": addr.to_string(),
            "env": state.config.app_env,
            "db_connected": state.db.is_some(),
            "redis_connected": state.redis.is_some(),
            "kafka_connected": state.kafka.is_some(),
        })
        .to_string(),
    );

    let outbox_handle = spawn_outbox_worker(state.clone(), shutdown_rx.clone());
    let kafka_handle = spawn_kafka_consumer(state.clone(), shutdown_rx.clone());
    let reaper_handle =
        marketplace_api::modules::orders::spawn_payment_reaper(state.clone(), shutdown_rx.clone());
    let abandoned_handle =
        marketplace_api::modules::orders::spawn_abandoned_cart_worker(state.clone(), shutdown_rx.clone());
    let hygiene_handle =
        marketplace_api::modules::commerce::spawn_hygiene_worker(state.clone(), shutdown_rx);

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");

    tracing::info!(%addr, "marketplace-api modular monolith listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(metrics_for_shutdown, shutdown_tx))
        .await
        .expect("server exited with error");

    // Wait briefly for background workers to finish in-flight batches
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        let _ = outbox_handle.await;
        let _ = kafka_handle.await;
        let _ = reaper_handle.await;
        let _ = abandoned_handle.await;
        let _ = hygiene_handle.await;
        let _ = loki_handle.await;
        let _ = otlp_handle.await;
    })
    .await;

    if let Some(pool) = db_for_close {
        pool.close().await;
    }
    tracing::info!("marketplace-api shutdown complete");
}

async fn shutdown_signal(metrics: Arc<RuntimeMetrics>, shutdown_tx: watch::Sender<bool>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutdown signal received; marking readiness=draining and stopping workers");
    metrics.set_draining(true);
    let _ = shutdown_tx.send(true);
}
