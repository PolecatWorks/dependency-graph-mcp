FROM lukemathwalker/cargo-chef:latest-rust-1-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS buildcache
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json

FROM chef AS build
COPY --from=buildcache /app/target target
COPY --from=buildcache /usr/local/cargo /usr/local/cargo
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
COPY config.yaml ./config.yaml
RUN cargo test -- --test-threads=1 --skip db::tests --skip analysis:: --skip graph:: --skip mcp:: --skip routes:: --skip scenario::
RUN cargo build --release --bin app
RUN /app/target/release/app version

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends libssl3 ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/app /usr/local/bin/app
COPY --from=build /app/migrations /app/migrations
COPY --from=build /app/config.yaml /app/config.yaml

EXPOSE 8080 8079
ENTRYPOINT ["/usr/local/bin/app"]
CMD ["serve", "-c", "/app/config.yaml"]
