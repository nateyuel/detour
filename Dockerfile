FROM rust:1.95-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Downloaded packages are kept between builds.
RUN --mount=type=cache,id=detour-cargo,target=/usr/local/cargo/registry \
    cargo build --release --locked -p detour-server

FROM debian:bookworm-slim
# The server runs as this user, not as root.
RUN useradd --create-home --uid 10001 detour
COPY --from=build /app/target/release/detour-server /usr/local/bin/detour-server
USER detour
EXPOSE 8200
CMD ["detour-server"]
