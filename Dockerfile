# syntax=docker/dockerfile:1
FROM rust:1.98-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY static ./static
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/sensenova-image-gateway /usr/local/bin/sensenova-image-gateway
EXPOSE 3000
ENV PORT=3000
CMD ["/usr/local/bin/sensenova-image-gateway"]
