# syntax=docker/dockerfile:1.7
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# 1. Cache dependency compilation separately from application source
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src/bin \
    && echo "fn main() {}" > src/main.rs \
    && echo "pub fn _stub() {}" > src/lib.rs \
    && echo "fn main() {}" > src/bin/seed.rs \
    && echo "fn main() {}" > src/bin/export_openapi.rs \
    && cargo build --release --bin marketplace-api \
    && rm -rf src

# 2. Build real application binary
COPY migrations ./migrations
COPY src ./src
RUN touch src/main.rs src/lib.rs \
    && cargo build --release --bin marketplace-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 appuser

WORKDIR /app
COPY --from=builder /app/target/release/marketplace-api /usr/local/bin/marketplace-api
USER appuser

EXPOSE 8090
ENV APP_HOST=0.0.0.0
ENV APP_PORT=8090
ENV LOG_FORMAT=json

HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8090/health || exit 1

CMD ["marketplace-api"]
