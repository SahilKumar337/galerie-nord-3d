FROM rust:1.85-slim-bookworm AS builder
WORKDIR /app

# Install Node.js & Trunk to build the WASM frontend + @zerowing/liquid-glass
RUN apt-get update && apt-get install -y curl nodejs npm && rm -rf /var/lib/apt/lists/* \
    && rustup target add wasm32-unknown-unknown \
    && cargo install trunk --version 0.21.14 --locked

COPY package.json package-lock.json* ./
RUN npm install

COPY . .
RUN trunk build --release \
    && cargo build --manifest-path server/Cargo.toml --release

FROM debian:bookworm-slim
WORKDIR /app
RUN apt-get update && apt-get install -y ca-certificates curl && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/server/target/release/galerie-server /app/galerie-server
COPY --from=builder /app/dist /app/dist
COPY --from=builder /app/public /app/public

ENV BIND_ADDR=0.0.0.0:4173
EXPOSE 4173
CMD ["/app/galerie-server"]
