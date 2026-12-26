FROM rust:1-slim-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
COPY migrations ./migrations
COPY src ./src

RUN cargo build --release --bin marketplace-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 appuser

WORKDIR /app
COPY --from=builder /app/target/release/marketplace-api /usr/local/bin/marketplace-api
USER appuser

EXPOSE 8080
ENV APP_HOST=0.0.0.0
ENV APP_PORT=8080
CMD ["marketplace-api"]
