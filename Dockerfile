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

# 外部 Caddy 负责入站 SSL；reqwest 使用内置 webpki-roots 访问上游 HTTPS，最终镜像无需 CA 文件
FROM scratch
WORKDIR /app
COPY --from=builder /app/target/x86_64-unknown-linux-musl/release/sensenova-image-gateway /usr/local/bin/sensenova-image-gateway
COPY --from=web-builder /app/web/dist ./web/dist
COPY data ./data
EXPOSE 13333
ENV PORT=13333
ENV STATIC_DIR=/app/web/dist
ENV AUDIT_DB=/app/data/audit.db
CMD ["/usr/local/bin/sensenova-image-gateway"]
