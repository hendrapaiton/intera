# syntax=docker/dockerfile:1

# --- Stage 1: build frontend (Vite lib-mode -> bundle hashed + manifest) ---
# Ruling R14: node:22-alpine lokal gagal "exec format error" (layer korup di
# Docker Desktop ini, terbukti docker run langsung); bookworm-slim terverifikasi
# jalan. Hanya stage build — runtime tidak terpengaruh.
FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

# --- Stage 2: build Rust (server + CLI ingest) ---
# Catatan: proyek ini tidak memakai macro sqlx query! (semua query runtime),
# jadi build TIDAK membutuhkan .sqlx / SQLX_OFFLINE maupun DATABASE_URL.
# Ruling R14 (sama): rust:1-bookworm lokal korup ("exec format error");
# slim-bookworm terverifikasi jalan dan tetap menyediakan cc untuk build.
FROM rust:slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --bin intera --bin intera-ingest

# --- Stage 3: runtime slim, user non-root ---
FROM debian:bookworm-slim AS runtime
RUN useradd --create-home --user-group intera
WORKDIR /app
COPY --from=build /app/target/release/intera /usr/local/bin/intera
COPY --from=build /app/target/release/intera-ingest /usr/local/bin/intera-ingest
COPY --from=web /web/dist /app/web/dist
COPY migrations /app/migrations
RUN mkdir -p /app/content && chown -R intera:intera /app
USER intera
ENV PORT=3000 \
    ASSETS_DIR=/app/web/dist \
    CONTENT_DIR=/app/content
EXPOSE 3000
ENTRYPOINT ["/usr/local/bin/intera"]
