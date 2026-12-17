FROM rust:1-slim-bookworm AS builder
WORKDIR /src
COPY . .
RUN cargo build --release --locked --bin suyori-plugin-runner

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=builder /src/target/release/suyori-plugin-runner /usr/local/bin/suyori-plugin-runner
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/suyori-plugin-runner"]
