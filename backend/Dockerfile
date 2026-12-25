# syntax=docker/dockerfile:1

# --- Stage 1: Build release binary with dependency layer caching ---
FROM rust:1-bookworm AS builder

WORKDIR /app

# Pre-build dependencies first so source-only edits reuse cached layers on Coolify rebuilds
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src \
    && echo "pub fn _placeholder() {}" > src/lib.rs \
    && echo "fn main() {}" > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src target/release/exilense-backend target/release/deps/exilense_backend* target/release/deps/libexilense_backend* target/release/.fingerprint/exilense-backend*

# Copy real source and build final release binary
COPY src ./src
RUN touch src/lib.rs src/main.rs \
    && cargo build --release --locked \
    && strip target/release/exilense-backend

# --- Stage 2: Minimal non-root runtime ---
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /home/exilense --shell /usr/sbin/nologin exilense \
    && mkdir -p /data \
    && chown -R exilense:exilense /data

COPY --from=builder /app/target/release/exilense-backend /usr/local/bin/exilense-backend

USER exilense
WORKDIR /data

ENV APP_ENV=production \
    BIND_ADDR=0.0.0.0:8080 \
    LOG_FORMAT=json \
    RUST_LOG=exilense_backend=info,tower_http=info

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1

ENTRYPOINT ["/usr/local/bin/exilense-backend"]
