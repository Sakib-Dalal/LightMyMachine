#!/bin/sh
# Build one binary that runs on Apple silicon and Intel Macs.
set -eu
cd "$(dirname "$0")"

rustup target add x86_64-apple-darwin >/dev/null 2>&1 || true

if rustup target list --installed | grep -qx x86_64-apple-darwin; then
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  lipo -create \
    target/aarch64-apple-darwin/release/lightmymac \
    target/x86_64-apple-darwin/release/lightmymac \
    -output target/release/lightmymac-universal
  echo "built target/release/lightmymac-universal"
  lipo -archs target/release/lightmymac-universal
else
  echo "x86_64 target unavailable (no network or no rustup); building native only" >&2
  cargo build --release
fi
