FROM rust:1-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ ./src/
ARG CARGO_PROFILE=release
RUN case "$CARGO_PROFILE" in \
        release) profile=release; output=release ;; \
        debug|dev) profile=dev; output=debug ;; \
        *) echo "Choose release or debug" >&2; exit 1 ;; \
    esac && cargo build --locked --profile "$profile" \
    && cp "target/$output/sallos-ime-sync" /build/sallos-ime-sync

FROM debian:bookworm-slim
RUN install -d -m 0700 -o 10001 -g 10001 /data
COPY --from=build /build/sallos-ime-sync /usr/local/bin/sallos-ime-sync
USER 10001:10001
ENV SALLOS_BIND=0.0.0.0:8787 SALLOS_DB_PATH=/data/sync.sqlite3
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD ["sallos-ime-sync", "--healthcheck"]
ENTRYPOINT ["sallos-ime-sync"]
