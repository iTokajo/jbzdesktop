#!/bin/sh
# Packages releases into dist/: macOS app zip, Windows zip, Linux tar.gz.
# Run scripts/bundle-macos.sh and scripts/build-docker.sh first; missing
# platforms are skipped.
set -e
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
N="jbzdesktop"
rm -rf dist && mkdir -p dist/stage
if [ -d "target/release/jbzdesktop.app" ]; then
  ditto -c -k --keepParent "target/release/jbzdesktop.app" "dist/$N-$V-macos.zip"
fi
WEXE=target/docker/x86_64-pc-windows-gnu/release/jbzdesktop.exe
if [ -f "$WEXE" ]; then
  W="dist/stage/$N-$V-windows-x64"
  mkdir -p "$W"
  cp "$WEXE" "$W/jbzdesktop.exe"
  cp packaging/README.txt "$W/README.txt"
  (cd dist/stage && zip -qr "../$N-$V-windows-x64.zip" "$(basename "$W")")
fi
LBIN=target/docker/x86_64-unknown-linux-gnu/release/jbzdesktop
if [ -f "$LBIN" ]; then
  L="dist/stage/$N-$V-linux-x86_64"
  mkdir -p "$L"
  cp "$LBIN" "$L/jbzdesktop"
  cp assets/icon/icon-256.png "$L/jbzdesktop.png"
  cp packaging/linux/jbzdesktop.desktop packaging/linux/install.sh "$L/"
  cp packaging/README.txt "$L/README.txt"
  tar -C dist/stage -czf "dist/$N-$V-linux-x86_64.tar.gz" "$(basename "$L")"
fi
rm -rf dist/stage
ls -la dist
