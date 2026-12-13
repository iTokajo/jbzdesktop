#!/bin/sh
# Builds Linux x86_64 and Windows x86_64 release binaries in Docker (works from a Mac).
# Output: target/docker/{x86_64-unknown-linux-gnu,x86_64-pc-windows-gnu}/release/
set -e
cd "$(dirname "$0")/.."
docker build --platform linux/amd64 -t jbzdesktop-build docker
REG="$HOME/.cargo/registry"
mkdir -p "$REG"
run() {
  docker run --rm --platform linux/amd64 \
    -v "$PWD":/src -v "$REG":/usr/local/cargo/registry \
    -e CARGO_TARGET_DIR=/src/target/docker \
    jbzdesktop-build "$@"
}
run cargo build --release --target x86_64-unknown-linux-gnu
run cargo build --release --target x86_64-pc-windows-gnu
