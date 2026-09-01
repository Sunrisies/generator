# syntax=docker/dockerfile:1
FROM node:22-bookworm-slim AS web-builder
WORKDIR /app/web
COPY web/package.json web/package-lock.json* ./
RUN npm ci || npm install
COPY web ./
RUN npm run build

FROM rust:1.98-bookworm AS builder
RUN apt-get update \
    && apt-get install -y --no-install-recommends musl-tools \
    && rustup target add x86_64-unknown-linux-musl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release --target x86_64-unknown-linux-musl

# 只从 Debian 构建阶段提取 CA 证书，不把 Debian 运行时带进最终镜像
FROM debian:bookworm-slim AS certs
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# scratch：最终只包含静态 Rust 程序、前端、证书和数据目录
FROM scratch
WORKDIR /app
COPY --from=builder /app/target/x86_64-unknown-linux-musl/release/sensenova-image-gateway /usr/local/bin/sensenova-image-gateway
COPY --from=web-builder /app/web/dist ./web/dist
COPY --from=certs /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY data ./data
EXPOSE 13333
ENV PORT=13333
ENV STATIC_DIR=/app/web/dist
ENV AUDIT_DB=/app/data/audit.db
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
CMD ["/usr/local/bin/sensenova-image-gateway"]
