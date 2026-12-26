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

## Quick Start

```powershell
# 1. Start full 5-service Docker infrastructure
docker compose up -d --wait

# 2. Seed demo data (buyer@demo.local, seller@demo.local, admin@demo.local / Password123!)
cd backend
cargo run --bin seed
cargo run

# 3. Web Frontend & Console (new terminal)
cd web
npm run dev

# 4. Mobile App (new terminal)
cd mobile
npx expo start
```
