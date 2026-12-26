# Task & Phase Execution Log — Rust Axum Modular Monolith Marketplace

Repository: `C:\projects\rust-axum-marketplace`  
Date: `2026-12-26`  
Stack: **Rust (Axum 0.8 + Tokio + SQLx)** · **PostgreSQL 18** · **Redis 7** · **Apache Kafka 3.9.2 (KRaft)** · **SeaweedFS S3** · **Mailpit SMTP** · **React + Vite (Tailwind v4)** · **React Native (Expo SDK 58)**

---

## Foundation & Phases 1–4

### Phase 0 — Toolchain & Monorepo Bootstrap
- Installed Rust `1.101.0` (`stable-x86_64-pc-windows-gnu`) via `rustup` and WinLibs MinGW-w64 (`gcc`/`dlltool`) via `winget`.
- Created monorepo root (`README.md`, `.gitignore`, `.env.example`, `compose.yaml`) with non-conflicting local ports (`8090` API, `5173` Web, `5450` Postgres, `6395` Redis, `9096` Kafka, `8340` SeaweedFS S3, `8035`/`1035` Mailpit).
- Configured `[profile.dev] debug = "line-tables-only"` in `backend/Cargo.toml` for fast, low-memory Windows dev builds.

### Phase 1 — Auth, Seller Shops, Product CRUD & Seed Data
- Created PostgreSQL 18 schema migration `20261226000001_init_schema.sql` (`users`, `shops`, `categories`, `products`, `checkouts`, `orders`, `order_items`).
- Implemented Argon2id password hashing + JWT Bearer auth (`POST /api/v1/auth/register`, `POST /api/v1/auth/login`, `GET /api/v1/auth/me`).
- Implemented Seller Shops (`GET /api/v1/shops`, `GET /api/v1/shops/mine`, `POST /api/v1/shops`) and owner-scoped Product CRUD (`GET/POST/PATCH/DELETE /api/v1/products`).
- Built idempotent demo seeder (`backend/src/bin/seed.rs`) creating `buyer@demo.local`, `seller@demo.local`, `admin@demo.local` (`Password123!`), 2 shops, 3 categories, and 5 products.

### Phase 2 — Cart, Transactional Multi-Vendor Checkout & Split Per-Shop Orders
- Implemented `POST /api/v1/checkouts` using a single PostgreSQL transaction with deterministic `ORDER BY id FOR UPDATE` stock locking, `Idempotency-Key` replay safety, optional `simulate_payment_failure` rollback, atomic stock deduction, and automatic per-shop order splitting with immutable `order_items` snapshots.
- Added `GET /api/v1/orders`, `GET /api/v1/seller/orders`, and `PATCH /api/v1/seller/orders/{id}/status` (`paid → processing → shipped → delivered` or `cancelled` with atomic stock restoration).
- Wired Mobile Cart tab (`zustand` cart store) and Web Seller Orders fulfillment queue.

### Phase 3 — Product Reviews & Multi-Vendor Coupons
- Added migration `20261226000002_reviews_and_coupons.sql` (`reviews`, `coupons`, checkout discount fields).
- Implemented `GET/POST /api/v1/products/{id}/reviews` (upsert + average rating) and `GET/POST /api/v1/coupons` (platform-wide & shop-scoped) with transactional `FOR UPDATE` redemption inside checkout.
- Seeded `WELCOME10` (10% sitewide), `TECH15` (15% Bangkok Tech Hub), and an initial review.

### Phase 4 — Hardening, Observability, Dockerfiles & CI
- Added `x-request-id` middleware, 5 MB body limit, `/metrics` runtime counters, graceful `Ctrl+C` shutdown, multi-stage non-root `backend/Dockerfile`, `web/Dockerfile`, and `.github/workflows/ci.yml`.

---

## Modular Monolith + Full Infra + 10 Frontend Features

### Architecture Refactor (`backend/src/`)
- Refactored flat routes into a strict **Modular Monolith** with `infra/` (`redis`, `kafka`, `outbox`, `mailer`, `storage`) and 8 domain modules (`auth`, `shops`, `catalog`, `orders`, `reviews`, `coupons`, `notifications`, `system`).
- Added migration `20261226000003_modular_monolith_features.sql` (`outbox_events`, `notifications`, `wishlists`, `addresses`, `return_requests`, `products.image_url`).
- Brought up all 5 Docker services (`postgres:18-alpine`, `redis:7-alpine`, `apache/kafka:3.9.2` KRaft, `seaweedfs`, `mailpit`).

### 10 Detailed Frontend Features (`web/src/components/` & `mobile/`)
1. **Authentication & Role Switcher** — Login, Register (Buyer/Seller), JWT persistence, 1-click Demo Buyer/Seller presets.
2. **Advanced Catalog & Multi-Filter Search** — Keyword search, category & shop filters, price sorting, Redis cache badge.
3. **Product Detail Modal & Star Reviews** — Full detail view, S3 image preview, average rating, 1–5★ review submission.
4. **Wishlist / Saved Favorites** — Heart toggle on product cards + dedicated Wishlist tab with *Move to Cart*.
5. **Multi-Shop Cart & Promo Coupon Preview** — Quantity controls, distinct-shop counter, promo code input, simulated payment failure toggle.
6. **Transactional Checkout & Split Order Tracking** — Idempotent checkout + per-shop order status cards.
7. **Buyer Shipping Address Book** — List, add, default-mark, and delete shipping addresses.
8. **Order Return & Refund Workflow** — Buyer return submission + Seller approve/reject with atomic stock restoration & `refunded` status.
9. **Seller & Admin Operations Console + Analytics KPIs** — 6 live KPI cards (`/api/v1/seller/analytics`), Shop CRUD, Product CRUD + SeaweedFS S3 image upload, Order Fulfillment, Return Approvals, and Coupon creator.
10. **Notification Inbox & Live Infrastructure Monitor** — In-app notification inbox, Mailpit link (`:8035`), live health badges (Postgres/Redis/Kafka/S3), runtime metrics, and Outbox → Kafka event stream.

---

## Enterprise 10-Task Expansion (Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Git repo initialization | `.git` (`main`) | `git init -b main` |
| 2 | PostgreSQL Full-Text Search (`tsvector` + GIN) & Price-Range Filters | `migrations/20261226000004_enterprise_features.sql`, `modules/catalog/mod.rs`, `web/src/components/CatalogView.tsx` | Live `FTS_PRICE_MATCHES: 1` |
| 3 | Redis Sliding-Window Rate Limiting | `infra/ratelimit.rs`, `infra/redis.rs`, `lib.rs` | Protected `/auth/*` & `/checkouts` (`429` + `Retry-After`) |
| 4 | Refresh-Token Rotation & Redis Logout Revocation | `auth.rs`, `modules/auth/mod.rs` (`POST /refresh`, `POST /logout`) | Live `REFRESH_AND_REDIS_REVOKE_401: True` |
| 5 | Product Variants & Append-Only Stock Ledger | `modules/catalog/mod.rs`, `modules/orders/mod.rs`, `bin/seed.rs` | Live `VARIANTS_COUNT: 2`, `STOCK_LEDGER_ENTRIES: 1` |
| 6 | Dedicated Kafka Consumer + `processed_events` Dedup + DLQ | `infra/kafka.rs`, `infra/outbox.rs`, `infra/kafka_consumer.rs` | Live `KAFKA_CONSUMER_PROCESSED: 1` |
| 7 | Buyer–Seller Live Order Chat (WebSockets + REST) | `modules/chat/mod.rs`, `state.rs` (`ChatHub`), `OrdersAddressesView.tsx`, `mobile/app/(tabs)/two.tsx` | Live `ORDER_CHAT_MESSAGES: 1` |
| 8 | End-to-End OpenAPI TypeScript Codegen | `scripts/generate-api-types.ps1`, `shared/openapi.json`, `web/src/lib/openapi.d.ts`, `mobile/src/lib/openapi.d.ts` | Generated via `openapi-typescript 7.13.0` |
| 9 | Mobile Feature Parity | `mobile/app/product/[id].tsx`, `mobile/app/(tabs)/index.tsx`, `mobile/app/(tabs)/two.tsx`, `mobile/src/lib/api.ts` | `npx tsc --noEmit` (0 errors) |
| 10 | Concurrency Test, k6 Load Script, Prometheus & Compose App/Monitoring Profiles | `backend/tests/concurrency_checkout.rs`, `k6/marketplace-load.js`, `docker/prometheus/prometheus.yml`, `compose.yaml` | 5-way race test passed (`1` created, `4` conflict, `0` stock); `PROMETHEUS_OK: True`; `COMPOSE_PROFILES: OK`; `cargo clippy -- -D warnings` (0 warnings) |

---

## Commerce Platform 10-Task Expansion (Batch 2, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Variant-Aware Cart & Checkout | `migrations/20261226000005_commerce_platform.sql`, `modules/orders/mod.rs` | Live `VARIANT_WALLET_CHECKOUT` deducted variant SKU stock + recorded `variant_id` |
| 2 | Email Verification & Password Reset (Mailpit) | `modules/auth/mod.rs` (`request-verify`, `verify-email`, `forgot-password`, `reset-password`) | Live `EMAIL_VERIFY_AND_RESET: OK` |
| 3 | Admin Shop Moderation Queue | `modules/commerce/mod.rs` (`GET /admin/shops`, `PATCH /admin/shops/{id}/status`), `CommerceHubView.tsx` | Live `ADMIN_MODERATION: active (total_shops=2)` |
| 4 | Flash Sales & Time-Boxed Campaigns | `modules/commerce/mod.rs`, `modules/orders/mod.rs`, `bin/seed.rs`, `CommerceHubView.tsx` | Live `FLASH_SALES: 1` (Sony WH-1000XM5 24h promo) |
| 5 | Buyer Loyalty Points & Wallet Credits | `modules/commerce/mod.rs` (`/wallet`, `/wallet/topup`), `modules/orders/mod.rs` (`use_wallet`), `CartView.tsx` | Live wallet redeemed `50,000` cents (`total=599000`) & earned points on delivery (`BUYER_POINTS: 769`) |
| 6 | CSV Bulk Product Import & Order Export | `modules/commerce/mod.rs` (`import-csv`, `export-csv`), `CommerceHubView.tsx` | Live `CSV_IMPORT: 1`, `CSV_EXPORT_HEADER: True` |
| 7 | Simulated Carrier Parcel Tracking | `modules/orders/mod.rs` (auto-create on `shipped`), `modules/commerce/mod.rs` (`shipment/advance`) | Live `PARCEL_FINAL: delivered` (`packed → in_transit → out_for_delivery → delivered`) |
| 8 | Seller Payout Settlements (5% Fee) | `modules/commerce/mod.rs` (`GET /seller/settlements`), `CommerceHubView.tsx` | Live `SETTLEMENTS: 1` auto-generated on parcel delivery |
| 9 | Web Frontend Vitest Suite & Commerce Hub | `web/vitest.config.ts`, `web/src/components/CartView.test.tsx`, `web/src/components/CommerceHubView.tsx` | `npm test` (2/2 passed) + `npm run build` (1.75 s) |
| 10 | Provisioned Grafana Dashboard & OpenAPI Sync | `docker/grafana/provisioning/**`, `compose.yaml`, `shared/openapi.json`, `web/src/lib/openapi.d.ts`, `mobile/src/lib/openapi.d.ts` | `cargo clippy -- -D warnings` (0 warnings); `openapi-typescript` synced both web & mobile |

---

## Production Hardening & Full-Stack Parity (Batch 3, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Harden CI Pipeline & DB Integration Tests | `.github/workflows/ci.yml`, `backend/tests/batch3_integration.rs` | Postgres 18 + Redis 7 services in CI; `web` runs `oxlint`, `vitest`, `build`; `batch3_integration` passed |
| 2 | Frontend Variant Picker & Variant-Aware Cart (Web & Mobile) | `web/src/components/ProductDetailModal.tsx`, `web/src/components/CartView.tsx`, `web/src/components/CartView.test.tsx`, `mobile/src/store/cart.ts`, `mobile/app/product/[id].tsx` | Variant selector pills + `(product_id, variant_id)` cart keys; `CartView.test.tsx` (2/2 passed) |
| 3 | Email Verification & Password Reset UI Flows | `web/src/App.tsx`, `mobile/app/(tabs)/two.tsx` | Forgot/Reset Password modes + unverified-email banner with Mailpit token verification |
| 4 | Automatic JWT Refresh-Token Rotation & Session Persistence | `web/src/lib/api.ts`, `mobile/src/lib/api.ts`, `mobile/src/store/auth.ts` | Single-flight 401 refresh-and-retry interceptor + server-side `/auth/logout` revocation + session persistence |
| 5 | Production Security Hardening (CORS, Headers & S3 Validation) | `backend/src/config.rs`, `backend/src/lib.rs`, `backend/src/modules/system/mod.rs` | Configurable `CORS_ALLOWED_ORIGINS`, security headers (`nosniff`, `DENY`, `referrer-policy`, `permissions-policy`), magic-byte JPEG/PNG/WEBP/GIF image validation |
| 6 | Mobile Batch 2 Feature Parity | `mobile/app/(tabs)/index.tsx`, `mobile/app/(tabs)/cart.tsx`, `mobile/app/(tabs)/two.tsx` | Flash Sales banner, `use_wallet` checkout switch, Wallet/Loyalty top-up card, Parcel Tracking lookup; `npx tsc --noEmit` (0 errors) |
| 7 | Cursor Pagination & Live Push Notifications (SSE) | `backend/src/state.rs`, `backend/src/modules/notifications/mod.rs`, `backend/src/modules/catalog/mod.rs`, `backend/src/modules/orders/mod.rs`, `backend/src/infra/kafka_consumer.rs`, `web/src/App.tsx` | `cursor`/`next_cursor` & `X-Next-Cursor` headers + `GET /api/v1/notifications/stream` SSE backed by `NotificationHub` |
| 8 | Seller Payout Lifecycle & Refund Reconciliation | `backend/migrations/20261226000006_payouts_and_payments.sql`, `backend/src/modules/commerce/mod.rs`, `backend/src/modules/orders/mod.rs`, `web/src/components/CommerceHubView.tsx` | Admin `pending → approved → paid_out` workflow, automatic negative `refund_clawback` on approved returns, CSV payout export |
| 9 | Real Payment Gateway Flow (Payment Intents + Signed Webhooks) | `backend/src/modules/orders/mod.rs`, `backend/tests/batch3_integration.rs`, `web/src/components/CartView.tsx` | `payment_mode: "intent"`, RFC 2104 HMAC-SHA256 `/api/v1/webhooks/payments` (idempotent replay + stock release on failure), `/api/v1/admin/payments/expire-stale` |
| 10 | HTTP Latency Histograms, Structured JSON Logs & Tracing | `backend/src/state.rs`, `backend/src/lib.rs`, `backend/src/main.rs`, `backend/src/infra/outbox.rs`, `docker/grafana/provisioning/dashboards/marketplace-overview.json` | Prometheus `marketplace_http_request_duration_seconds` histogram + status classes, `LOG_FORMAT=json`, `traceparent` & outbox `trace_id` propagation, Grafana p95 panel |

---

## Scale, Automation & Production Operations (Batch 4, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Offline OpenAPI Generator & Zero-Warning Web Lint | `backend/src/bin/export_openapi.rs`, `scripts/generate-api-types.ps1`, `web/src/lib/cart.ts`, `web/src/components/OrdersAddressesView.tsx` | `oxlint` 0 errors / 0 warnings; `generate-api-types.ps1 -Offline` synced `shared/openapi.json`, `web`, and `mobile` |
| 2 | Background Payment-Intent Expiry Reaper | `backend/src/modules/orders/mod.rs`, `backend/src/main.rs` | `spawn_payment_reaper` (60s interval, `FOR UPDATE SKIP LOCKED`) + `PaymentIntentExpired` outbox event |
| 3 | Persistent Server-Side Cart & Cross-Device Sync | `backend/migrations/20261226000007_batch4_scale_features.sql`, `backend/src/modules/orders/mod.rs`, `web/src/App.tsx`, `mobile/src/lib/api.ts` | `GET/PUT/DELETE /api/v1/cart*` verified in `batch4_integration` |
| 4 | Multi-Image Product Gallery & Primary Thumbnail | `backend/src/modules/catalog/mod.rs`, `web/src/components/ProductDetailModal.tsx`, `mobile/src/lib/api.ts` | Gallery CRUD endpoints + interactive thumbnail switcher in Web |
| 5 | Order Invoices (JSON/HTML) & Seller Packing Slips | `backend/src/modules/orders/mod.rs`, `web/src/components/OrdersAddressesView.tsx` | `GET /api/v1/orders/{id}/invoice` (7% VAT breakdown, `?format=html`) & `/seller/orders/{id}/packing-slip` verified in `batch4_integration` |
| 6 | Immutable Admin & Seller Audit Log | `backend/src/modules/commerce/mod.rs`, `backend/src/modules/orders/mod.rs`, `web/src/components/CommerceHubView.tsx` | `audit_logs` table + `GET /api/v1/admin/audit-logs` viewer wired to shop moderation, settlements, and returns |
| 7 | Product Recommendations ("Frequently Bought Together") | `backend/src/modules/catalog/mod.rs`, `web/src/components/ProductDetailModal.tsx`, `mobile/app/product/[id].tsx` | Redis-cached `GET /api/v1/products/{id}/related` + Web & Mobile shelves |
| 8 | Playwright Web E2E Suite & Mobile Store Tests | `web/playwright.config.ts`, `web/e2e/marketplace.spec.ts`, `mobile/src/store/cart.test.ts`, `.github/workflows/ci.yml` | `web` Vitest 2/2 passed; `mobile` `npm test` 2/2 passed + `tsc --noEmit` 0 errors |
| 9 | Authenticated k6 Stress Suite & Optimized Docker Build | `k6/marketplace-load.js`, `backend/Dockerfile` | Authenticated k6 scenarios (wallet, cart, orders, flash sales, related) + Cargo dependency layer cache & `HEALTHCHECK` |
| 10 | Kubernetes Production Deployment Pack | `deploy/k8s/*.yaml`, `deploy/k8s/README.md` | Namespace, ConfigMap/Secret template, non-root Deployments, Prometheus scrape annotations, Ingress (WS/SSE), and HPA |

---

## Enterprise Marketplace Maturity & Ops (Batch 5, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Playwright E2E Script & Web Test Harness | `web/package.json`, `web/e2e/marketplace.spec.ts` | `test:e2e` script wired; Vitest & `oxlint` 0 errors / 0 warnings |
| 2 | Seller Console Gallery & SKU Variant Manager | `web/src/components/SellerConsoleView.tsx` | Direct UI forms to add SKU variants and gallery images to any product |
| 3 | Verified-Purchase Reviews, Review Images & Seller Replies | `backend/migrations/20261227000008_batch5_enterprise_marketplace.sql`, `backend/src/modules/reviews/mod.rs` | `verified_purchase` auto-check + `POST /api/v1/seller/reviews/{id}/reply` verified in `batch5_integration` |
| 4 | Low-Stock Alerts & Seller Low-Stock KPI | `backend/src/modules/orders/mod.rs`, `backend/src/modules/shops/mod.rs` | Emits `LowStockAlert` outbox event when stock ≤ `low_stock_threshold` + `low_stock_products` KPI |
| 5 | Shop Followers & Public Shop Storefront | `backend/src/modules/shops/mod.rs` | `GET /api/v1/shops/{slug}`, `POST/DELETE /api/v1/shops/{id}/follow` verified in `batch5_integration` |
| 6 | Dynamic Per-Shop Shipping Profiles | `backend/src/modules/shops/mod.rs`, `backend/src/modules/orders/mod.rs` | `PUT /api/v1/shops/{id}/shipping` + Standard/Express & free-shipping threshold in checkout |
| 7 | i18n (TH/EN) & Multi-Currency Display Rates | `backend/src/modules/system/mod.rs`, `web/src/lib/i18n.ts`, `web/src/App.tsx` | Redis-cached `GET /api/v1/currency/rates` + TH/EN & THB/USD/JPY/EUR header controls |
| 8 | 2FA TOTP & Active Session Management | `backend/src/modules/auth/mod.rs` | `/auth/2fa/setup`, `/verify`, `/disable` + `GET/DELETE /api/v1/auth/sessions` verified in `batch5_integration` |
| 9 | Advanced Promotions (Fixed Amount & Auto-Apply) | `backend/src/modules/coupons/mod.rs`, `backend/src/modules/orders/mod.rs` | Supports `discount_type: fixed|percent`, `fixed_discount_cents`, and `auto_apply` fallback |
| 10 | Outbox/DLQ Replay & OpenTelemetry Tempo Stack | `backend/src/modules/system/mod.rs`, `web/src/components/InfraNotificationsView.tsx`, `docker/otel/**`, `docker/tempo/**`, `compose.yaml` | `POST /api/v1/admin/outbox/{id}/retry` + Replay UI button + OTel Collector & Tempo services |

---

## Full-Stack UX, Storefront & Analytics Parity (Batch 6, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | Catalog Pagination (2,001 Products) on Web & Mobile | `web/src/components/CatalogView.tsx`, `mobile/app/(tabs)/index.tsx`, `mobile/src/lib/api.ts` | Prev/Next pagination + `Showing X–Y of 2,001 products` |
| 2 | Live Multi-Currency Conversion (`THB/USD/JPY/EUR`) | `web/src/App.tsx`, `web/src/components/CatalogView.tsx`, `web/src/components/CartView.tsx` | Fetches `/api/v1/currency/rates` and formats prices across Catalog, Wishlist, Storefront & Cart |
| 3 | Public Shop Storefront Modal + Follow/Unfollow | `web/src/components/ShopStorefrontModal.tsx`, `web/src/components/CatalogView.tsx` | Displays followers, product count, avg rating, shipping rates & follow toggle |
| 4 | Account Security UI (2FA TOTP & Active Sessions) | `web/src/components/OrdersAddressesView.tsx` | Setup/Verify/Disable 2FA TOTP + Active Sessions list with per-session Revoke |
| 5 | Cart Shipping Method Selector | `web/src/components/CartView.tsx` | Standard vs Express `<Select />` sent as `shipping_method` |
| 6 | Seller Customer Reviews & Reply UI | `backend/src/modules/reviews/mod.rs`, `web/src/components/SellerConsoleView.tsx` | `GET /api/v1/seller/reviews` + inline merchant reply composer |
| 7 | Mobile Skeleton Loader & Toast Banner | `mobile/src/components/Skeleton.tsx`, `mobile/app/(tabs)/index.tsx` | Dark-theme skeleton cards + top cart toast banner; `npm test` 2/2 + `tsc --noEmit` 0 errors |
| 8 | Debounced Search Autocomplete & Recent Searches | `web/src/components/CatalogView.tsx` | 250ms debounced suggestions dropdown + persisted 5 recent search chips |
| 9 | 7-Day Revenue Trend Chart & Top 5 Products | `backend/src/modules/shops/mod.rs`, `web/src/components/SellerConsoleView.tsx` | `GET /api/v1/seller/analytics/breakdown` + interactive bar chart & top products list |
| 10 | 1-Click Dev Payment Intent Simulator | `backend/src/modules/orders/mod.rs`, `web/src/components/CartView.tsx` | `POST /api/v1/dev/payments/{id}/simulate` triggers HMAC-signed webhook succeeded/failed from Cart UI |

---

## Commerce Polish, Customer Engagement & Resilience (Batch 7, Small → Big)

| # | Task | Key Files | Verification |
|---:|---|---|---|
| 1 | In-Stock Filter & Clear All Filters | `backend/src/modules/catalog/mod.rs`, `web/src/components/CatalogView.tsx` | `in_stock=true` query + active filter count badge & 1-click Clear |
| 2 | Recently Viewed Products Shelf | `web/src/components/CatalogView.tsx` | Persisted 6 recently viewed items horizontal shelf with currency conversion |
| 3 | Product Compare Drawer (up to 3 items) | `web/src/components/CatalogView.tsx` | Side-by-side price/stock/description compare drawer |
| 4 | Seller Shipping Profile Editor UI | `web/src/components/SellerConsoleView.tsx` | Standard/Express/Free threshold form wired to `PUT /api/v1/shops/{id}/shipping` |
| 5 | Buyer Self-Cancel & Order Status Stepper | `backend/src/modules/orders/mod.rs`, `web/src/components/OrdersAddressesView.tsx` | `POST /api/v1/orders/{id}/cancel` restores stock + visual status stepper |
| 6 | Product Q&A (Ask & Merchant Answer) | `backend/migrations/20261227000009_batch7_engagement_and_admin.sql`, `backend/src/modules/catalog/mod.rs`, `web/src/components/ProductDetailModal.tsx` | Verified in `batch7_integration` |
| 7 | Fixed-Amount & Auto-Apply Coupon UI | `web/src/components/SellerConsoleView.tsx` | Toggle `% Off` / `THB Off` + `Auto-apply` option |
| 8 | Back-in-Stock Waitlist Alerts | `backend/src/modules/catalog/mod.rs`, `web/src/components/ProductDetailModal.tsx` | `POST /api/v1/products/{id}/notify-stock` + `Notify Me When Available` button |
| 9 | Admin 500-User Directory & Role Management | `backend/src/modules/commerce/mod.rs`, `web/src/components/CommerceHubView.tsx` | Paginated `GET /api/v1/admin/users` + `PATCH /api/v1/admin/users/{id}/role` with audit log |
| 10 | DB Backup/Restore Scripts & Degraded-Mode Tests | `scripts/db-backup.ps1`, `scripts/db-restore.ps1`, `backend/tests/batch7_integration.rs` | Verified `/health`, `/products`, `/checkouts` succeed with `redis: None, kafka: None` |
