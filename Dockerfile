# syntax=docker/dockerfile:1
FROM node:22-bookworm-slim AS web-builder
WORKDIR /app/web
COPY web/package.json web/package-lock.json* ./
RUN npm ci || npm install
COPY web ./
RUN npm run build

FROM rust:1.98-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/sensenova-image-gateway /usr/local/bin/sensenova-image-gateway
COPY --from=web-builder /app/web/dist ./web/dist
EXPOSE 3000
ENV PORT=3000
ENV STATIC_DIR=/app/web/dist
CMD ["/usr/local/bin/sensenova-image-gateway"]
