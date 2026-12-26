FROM rust:1.100-slim-bookworm AS build
WORKDIR /app
COPY Cargo.* ./
COPY src src
RUN cargo build --release --locked -j 4
FROM debian:bookworm-slim
COPY --from=build /app/target/release/tributary /usr/local/bin/
USER 65532:65532
ENV HOME=/tmp
ENTRYPOINT ["tributary"]
CMD ["--demo"]
