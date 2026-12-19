FROM rust:1-slim-bookworm AS builder
WORKDIR /src

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        cmake \
        pkg-config \
    && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock ./
COPY src ./src
ARG CARGO_BUILD_JOBS=5
RUN cargo build --release --locked --bin suyori-plugin-runner

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=builder /src/target/release/suyori-plugin-runner /usr/local/bin/suyori-plugin-runner
COPY config/plugin-runner.default.yaml /etc/suyori/plugin-runner.yaml
EXPOSE 50051
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/suyori-plugin-runner"]
