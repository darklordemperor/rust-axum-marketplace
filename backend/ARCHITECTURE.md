# Backend Architecture Guide (`backend/`)

This guide helps new Rust engineers navigate, maintain, and extend the Axum + SQLx (PostgreSQL 18) + Redis + Kafka backend cleanly.

## 1. Modular Monolith Layout

```text
backend/src/
├── main.rs                  # Server entrypoint, graceful shutdown, tracing init
├── lib.rs                   # Router assembly, middleware stack (CORS, CSP, rate-limit, Server-Timing)
├── config.rs                # Typed environment configuration
├── state.rs                 # AppState (PgPool, Read Replica, Redis, Kafka, Mailer, Storage, Metrics)
├── auth.rs                  # JWT access/refresh tokens, Argon2id hashing, AuthUser extractor
├── error.rs                 # Unified AppError -> HTTP status + JSON envelope
├── openapi.rs               # utoipa OpenAPI 3.1 schema registration
├── infra/                   # Single-responsibility infrastructure adapters (35–155 lines each)
│   ├── outbox.rs            # Transactional Outbox writer + relay worker
│   ├── kafka.rs / kafka_consumer.rs
│   ├── redis.rs / singleflight.rs
│   ├── resilience.rs        # Circuit breakers (Kafka, Storage, Mailer)
│   ├── ratelimit.rs / risk.rs
│   ├── otlp.rs / loki.rs
│   └── storage.rs / mailer.rs
└── modules/                 # Domain modules (mod.rs = Router + pub use; submodules = handlers & DTOs)
    ├── guards.rs            # Shared role & resource-ownership SQL guards
    ├── auth/                # mod.rs, session.rs, security.rs, account.rs
    ├── system/              # mod.rs, health.rs, ops.rs, sre_and_db.rs, observability.rs
    ├── shops/               # mod.rs, storefront.rs, analytics.rs, operations.rs, engagement.rs, policies_and_growth.rs
    ├── orders/              # mod.rs, checkout.rs, fulfillment.rs, cart_and_returns.rs, post_purchase.rs
    ├── catalog/             # mod.rs, products.rs, engagement.rs, merchandising.rs, enrichment.rs, inventory_and_trust.rs
    ├── commerce/            # mod.rs, admin_ops.rs, integrations.rs, analytics.rs, growth.rs, community.rs, insights.rs
    ├── reviews/mod.rs
    ├── coupons/mod.rs
    ├── notifications/mod.rs
    ├── chat/mod.rs
    └── render_lab/mod.rs
```

## 2. Engineering Conventions

1. **Always Use `AppState::require_db()` / `require_read_db()`**:
   - Write handlers: `let pool = state.require_db()?;`
   - Read-only queries: `let pool = state.require_read_db()?;` (automatically uses `DATABASE_READ_URL` when configured, falling back to primary).
2. **Use Shared Guards (`crate::modules::guards`)**:
   - `guards::require_admin(&auth)?;`
   - `guards::assert_shop_owner(pool, shop_id, &auth).await?;`
   - `guards::assert_product_owner(pool, product_id, &auth).await?;`
   - `guards::assert_order_shop_owner(pool, order_id, &auth).await?;`
   - `guards::assert_order_participant(pool, order_id, &auth).await?;`
3. **Keep `mod.rs` as a Thin Router**:
   - Register routes in `pub fn router() -> Router<AppState>` and `pub use submodule::*;` so `openapi.rs` and integration tests keep stable import paths.
4. **Transactional Outbox for Side Effects**:
   - Enqueue Kafka/notification events inside the same SQL transaction via `crate::infra::outbox::enqueue_event`.
5. **Pricing Integrity Rule**:
   - Never apply price discounts outside of Coupons or Flash Sales.
6. **Verification Gate**:
   - `cargo clippy --all-targets -- -D warnings`
   - Live PostgreSQL 18 integration tests in `backend/tests/`
