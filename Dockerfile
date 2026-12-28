# syntax=docker/dockerfile:1

# Stage 1: build the Svelte 5 SPA
FROM node:22-slim AS web-builder
WORKDIR /src/web

COPY web/package.json web/package-lock.json ./
RUN npm ci

COPY web/ ./
RUN npm run build

# Stage 2: build the Rust server binary (gravoxy-server)
FROM rust:slim-bookworm AS server-builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        clang \
        cmake \
        libclang-dev \
        libssl-dev \
        perl \
        pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p gravoxy-server \
    && cp /src/target/release/gravoxy-server /usr/local/bin/gravoxy-server

# Stage 3: minimal non-root runtime image bundling server + SPA
FROM debian:bookworm-slim AS runtime
LABEL org.opencontainers.image.title="Gravoxy" \
      org.opencontainers.image.description="Private reverse proxy control plane with immutable revisions and atomic snapshots" \
      org.opencontainers.image.source="https://github.com/gravspace/gravoxy"

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 gravoxy \
    && useradd --system --uid 10001 --gid gravoxy --home-dir /data --shell /usr/sbin/nologin gravoxy \
    && mkdir -p /data /data/geoip \
    && chown -R 10001:10001 /data \
    && chmod 0700 /data

WORKDIR /app
COPY --from=server-builder /usr/local/bin/gravoxy-server /usr/local/bin/gravoxy-server
COPY --from=web-builder /src/web/dist /app/web/dist

# Admin binds 0.0.0.0 inside the container so Docker port publishing works;
# restrict host exposure with GRAVOXY_ADMIN_BIND=127.0.0.1:8787 (or TLS proxy).
# GRAVOXY_ALLOW_PUBLIC_ADMIN=1 is required when starting with a non-loopback admin bind.
ENV GRAVOXY_DATA_DIR=/data \
    GRAVOXY_STATIC_DIR=/app/web/dist \
    GRAVOXY_ADMIN_ADDR=0.0.0.0:8787 \
    GRAVOXY_PROXY_ADDR=0.0.0.0:80 \
    GRAVOXY_PROXY_TLS_ADDR=0.0.0.0:443 \
    RUST_LOG=info

VOLUME ["/data"]
EXPOSE 80 443 8787
STOPSIGNAL SIGTERM

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${GRAVOXY_ADMIN_ADDR##*:}/api/status" >/dev/null || exit 1

USER 10001:10001
ENTRYPOINT ["/usr/local/bin/gravoxy-server"]
