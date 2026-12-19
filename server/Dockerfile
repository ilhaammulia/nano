FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM alpine:3.21
COPY --from=build /src/target/release/nano-server /usr/local/bin/nano-server
ENV NANO_DATA=/data NANO_BIND=0.0.0.0:8787
VOLUME /data
EXPOSE 8787
HEALTHCHECK --interval=30s --timeout=5s --retries=3 --start-period=5s \
  CMD wget --quiet --tries=1 --spider http://127.0.0.1:8787/v1/health || exit 1
CMD ["nano-server"]
