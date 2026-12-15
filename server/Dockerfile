FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY cli ./cli
COPY server/Cargo.toml ./server/
COPY server/src ./server/src
RUN mkdir src && touch src/lib.rs && cargo build --locked --release -p upass-cli
FROM debian:bookworm-slim
RUN install -d -m 700 -o 10001 -g 10001 /data
COPY --from=build /src/target/release/upass /usr/local/bin/upass
USER 10001:10001
ENV UPASS_DB=/data/sync.db
CMD ["upass", "server", "--bind", "0.0.0.0:8080"]
