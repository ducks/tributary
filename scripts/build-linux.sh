#!/bin/sh
set -eu
stage=$1
mkdir -p "$stage/.cargo"
cp Cargo.lock Cargo.toml "$stage"
cp -R src "$stage/"
(cd "$stage" && cargo vendor --locked --versioned-dirs vendor > .cargo/config.toml)
docker run --rm --network none -u "$(id -u):$(id -g)" -v "$stage:/build" -w /build \
    -e HOME=/tmp -e CARGO_HOME=/tmp/cargo rust:1.100-slim-bookworm cargo build --release --frozen
