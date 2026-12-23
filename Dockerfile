# zk-api server image (Phase 4 packaging).
#
# Only the HTTP API server + embedded dashboard is containerised; the
# egui desktop GUI (zk-attendance-tool) is a native app and is NOT in
# this image. See docs/deployment.md for the full LAN guide.
#
# IMPORTANT — first run / authentication:
# The container binds 0.0.0.0:8787, and zk-api refuses a non-loopback
# bind until authentication is in force (ZK_API_TOKEN set, or at least
# one user account exists). So on first run you MUST provide either
#   ZK_ADMIN_USERNAME + ZK_ADMIN_PASSWORD   (bootstraps the first admin)
# or ZK_API_TOKEN. Without one of those the container exits at startup
# by design. After the first admin exists you can drop the ZK_ADMIN_*
# variables. See docker-compose.yml for commented examples.

# ---- frontend stage --------------------------------------------------
FROM node:24-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
# Vite emits into ../crates/zk-api/assets/web relative to web/.
RUN mkdir -p /crates/zk-api/assets && npm run build

# ---- build stage -----------------------------------------------------
FROM rust:1.85-slim AS builder
WORKDIR /build

# rusqlite is built with the `bundled` feature, which compiles SQLite
# from C source, so a C compiler is required even though the app is
# pure Rust otherwise.
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential pkg-config ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# .dockerignore keeps target/, .git/ and local databases out of the
# build context.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY --from=web /crates/zk-api/assets/web ./crates/zk-api/assets/web

# Server only — never the GUI crate.
RUN cargo build --release --locked -p zk-api

# ---- runtime stage ---------------------------------------------------
FROM debian:bookworm-slim AS runtime

# ca-certificates: outbound HTTPS webhooks (ZK_WEBHOOK_URL).
# curl: used by HEALTHCHECK (see below). bash /dev/tcp would only prove
# the port accepts TCP, not that HTTP answers; curl without -f exits 0
# for any HTTP response — including the 401 /health returns once auth
# is set up, which still means "alive" — and non-zero when the server
# is unreachable. That is exactly the health semantics we want, and
# curl is small and handy for debugging inside the container.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 zk \
    && useradd --system --uid 10001 --gid zk --home-dir /data --shell /usr/sbin/nologin zk \
    && mkdir -p /data \
    && chown zk:zk /data

COPY --from=builder /build/target/release/zk-api /usr/local/bin/zk-api

USER zk
WORKDIR /data

ENV ZK_API_BIND=0.0.0.0:8787

# WORKDIR is /data, so the default SQLite database
# (./zk-attendance.db) and the setup-wizard config file
# (./zk-attendance.toml) live on the volume. Set ZK_DATABASE_URL to
# use PostgreSQL instead (see docker-compose.yml profile), or
# ZK_DB_PATH to move the SQLite file.
VOLUME ["/data"]
EXPOSE 8787

# 200 (before setup / with credentials) and 401 (auth in force, no
# credentials sent) both mean the server is up; curl exits non-zero
# only when it cannot get an HTTP response at all.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -s -o /dev/null http://127.0.0.1:8787/health || exit 1

ENTRYPOINT ["/usr/local/bin/zk-api"]
