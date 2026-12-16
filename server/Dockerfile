FROM rust:1-slim AS build
WORKDIR /src
COPY Cargo.toml ./
COPY src ./src
RUN cargo build --release

FROM debian:stable-slim
COPY --from=build /src/target/release/nano-server /usr/local/bin/nano-server
ENV NANO_DATA=/data NANO_BIND=0.0.0.0:8787
VOLUME /data
EXPOSE 8787
CMD ["nano-server"]
