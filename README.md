# Rust Axum Modular Monolith + React Native Marketplace

Multi-vendor marketplace monorepo built with a **Rust/Axum Modular Monolith** backend, **Apache Kafka (KRaft)** Transactional Outbox, **Redis 7** caching, **SeaweedFS S3** image uploads, **Mailpit SMTP**, a **React + Vite** 10-feature web app/console, and a **React Native (Expo)** mobile app.

## Modular Monolith Structure (`backend/src/`)

```text
backend/src/
├── infra/          # PostgreSQL, Redis cache, Kafka KRaft (rskafka), Outbox worker, SeaweedFS S3, Mailpit SMTP
└── modules/
    ├── auth/           # Registration, login, JWT, shipping addresses
    ├── shops/          # Multi-vendor shops & seller KPI analytics
    ├── catalog/        # Categories, Redis-cached products, CRUD, wishlists
    ├── orders/         # Transactional checkout (FOR UPDATE), split orders, returns/refunds, Kafka outbox
    ├── reviews/        # Product ratings & reviews
    ├── coupons/        # Platform & shop-scoped coupons
    ├── notifications/  # In-app notification inbox fed by Outbox/Kafka
    └── system/         # /health, /metrics, /api/v1/system/outbox, S3 uploads
```

## Local Ports (non-conflicting with other local repos)

| Service | Host Port | Notes |
| --- | ---: | --- |
| Rust Axum API | `8090` | OpenAPI JSON at `/api-docs/openapi.json`, `/health`, `/metrics` |
| Web Frontend & Console (Vite) | `5173` | Proxies `/api`, `/health`, `/metrics` to `localhost:8090` |
| PostgreSQL 18 | `5450` | DB `marketplace`, user `marketplace` |
| Redis 7 | `6395` | Catalog response cache |
| Apache Kafka 3.9.2 (KRaft) | `9096` | Topic `marketplace.orders` via Transactional Outbox |
| SeaweedFS S3 | `8340` | Product image uploads (`product-images` bucket) |
| Mailpit UI / SMTP | `8035` / `1035` | Local email inbox (`http://localhost:8035`) |
| Grafana (RED + Loki + Tempo) | `3005` | Auto-provisioned dashboards & LogQL Explore (`--profile monitoring`) |
| Prometheus + SLO Alerts | `9095` | Scrapes `/metrics/prometheus` + `deploy/observability/prometheus-alerts.yml` |
| Grafana Loki / Tempo | `3100` / `3205` | Structured JSON logs (`LOKI_URL`) & OTLP/HTTP traces (`OTLP_ENDPOINT`) |
| Edge NGINX Reverse Proxy | `8088` | Optional edge proxy (`--profile edge`) with SSE/WS + rate-limit |

## Enterprise Capabilities (Batches 1–13)
- **Resilience & Infra**: Coordinated graceful shutdown (`SIGTERM` + `watch`), `/health/live` & `/health/ready` probes, DB read-replica routing (`DATABASE_READ_URL`), Singleflight cache-stampede protection, lock-free Circuit Breakers, Outbox `FOR UPDATE SKIP LOCKED` + exponential backoff + DLQ, HTTP `ETag`/`304`, load shedding (`503`), and request timeouts (`504`).
- **Security & Compliance**: Argon2id, JWT JTI revocation, OWASP Refresh Token Reuse family revocation, Brute-Force login lockout (`429`), 2FA TOTP, HMAC-SHA256 payment webhooks with ±5m replay guard, PDPA/GDPR self-service JSON export (`/api/v1/auth/me/export`), immutable Audit Logs + CSV export.
- **Commerce & Growth**: Multi-vendor split checkout with price-lock (`expected_total_cents`), Wholesale Tiered Pricing, Flash Sales with per-user limits, Verified-Purchase Reviews, Product Q&A, Back-in-Stock & Price-Drop Auto-Alerts, Shareable Carts, Referral Rewards, `pg_trgm` Fuzzy Search & Dynamic Facets, Conversion Funnel Analytics, and Merchant Outbound Webhooks.

## Quick Start & Operations

```powershell
# 1. Start core infra + Grafana/Loki/Prometheus/Tempo observability stack
docker compose --profile monitoring up -d

# 2. Seed demo data (500 users, 50 shops, 2,000 products — buyer/seller/admin@demo.local / Password123!)
cd backend
cargo run --bin seed
cargo run --bin marketplace-api

# 3. Web Frontend & Console (new terminal)
cd web
npm run dev

# 4. Mobile App (new terminal)
cd mobile
npx expo start

# 5. Automated Post-Deploy Smoke Test & DB EXPLAIN Audit
powershell -ExecutionPolicy Bypass -File scripts/smoke-test.ps1
powershell -ExecutionPolicy Bypass -File scripts/db-explain-audit.ps1
```

## Milestone Highlights (Batches 14–20)

- **Commerce & Growth**: Digital Gift Cards, Product Bundles/Combos, Wholesale Price Tiers, Private Vouchers (`/api/v1/coupons/mine`), Storefront Hero Banners, Product Tags, Side-by-Side Comparison, Buyer Collections, Loyalty Tiers (`Bronze`–`Platinum`), Recently Viewed Products, and Review Helpfulness Voting.
- **Merchant & Operations**: Shop Vacation Mode & Announcement Banners, Shipping Zones & Postal Quotes, Atomic Stock Adjustments with Audit Trail, Order Disputes & Escrow Refunds, Paid-Order Self-Cancel with Auto Wallet Refund, Support Tickets, Content Moderation Reports, and Outbound Webhooks with HMAC Signing, Live Dispatch, Replay & Auto-Disable Circuit Guard.
- **Security & Compliance**: Brute-Force Lockout, Refresh Token Reuse Detection, Active Sessions & Logout-All, Authenticated Change Password, Login Audit History, B2B `X-Api-Key` Scope Guards, Admin IP Blocklist, PDPA Data Export & Account Anonymization, Tax Invoice Profiles, and Runtime Feature Flags.
- **Analytics, Scale & Observability**: Brotli + Gzip Compression, Keyset Cursor Pagination (`X-Next-Cursor`), Singleflight + Redis Prefix Invalidation, PostgreSQL Read-Replica Support, Outbox Dead-Letter Inspector & Bulk Replay, Graceful Maintenance Mode, Product Velocity / Stockout Forecast, Fulfillment SLA, Monthly Cohort Retention, Refund-Rate & Search Demand-Gap Analytics, Executive Summary, Deep Dependencies Ping, Grafana + Prometheus + Loki + Tempo, and one-command CI gate (`scripts/ci-verify.ps1`).
- **Milestone 40 (Batches 21–40)**: Auctions, Recurring Subscriptions, Multi-Warehouse Stock, Affiliate Links, B2B RFQ & PO#, Digital Warranties & Claims, Flash Polls, Deadlock-Free P2P Wallet Transfers, Click & Collect, Seller KYC, Structured Specs & Size Guides, Proof of Delivery, Gift Registries, Multi-Stop Tracking, `Server-Timing` & `X-Request-Budget-Exceeded` Telemetry, Slow-Endpoint & Per-Route Stats, SLO 99.9% Error-Budget Burn Tracker, Latency p50/p95/p99 Percentiles, Unified SRE Health Digest, PG Cache/WAL/Locks/Bloat/Tx/Index-Coverage/Migration-History Audits, 1-Click Reorder, Saved Size Profiles, Private Product Notes, Restock ETA, and Top Shops 30d GMV Leaderboard (42 SQLx migrations).
