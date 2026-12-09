#!/bin/sh
# Build a local tarball for this machine and, on a mac, a universal binary.
# The eight os/arch release binaries are built by github actions on a tag:
# cross-linking windows and musl from one laptop needs linkers we do not have.
set -eu
cd "$(dirname "$0")"

BIN=lightmymachine
OUT=dist
mkdir -p "$OUT"

cargo build --release
host=$(rustc -vV | sed -n 's/^host: //p')
rm -rf "$OUT/$BIN-$host"
mkdir -p "$OUT/$BIN-$host"
cp "target/release/$BIN" "$OUT/$BIN-$host/"
cp README.md LICENSE.md "$OUT/$BIN-$host/"
tar -czf "$OUT/$BIN-$host.tar.gz" -C "$OUT" "$BIN-$host"
echo "packed $OUT/$BIN-$host.tar.gz"

# Mac only: fuse the two slices so one download runs on either chip.
if [ "$(uname -s)" = "Darwin" ]; then
  rustup target add x86_64-apple-darwin >/dev/null 2>&1 || true
  if rustup target list --installed | grep -qx x86_64-apple-darwin; then
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    lipo -create \
      "target/aarch64-apple-darwin/release/$BIN" \
      "target/x86_64-apple-darwin/release/$BIN" \
      -output "target/release/$BIN-universal"
    echo "built target/release/$BIN-universal"
    lipo -archs "target/release/$BIN-universal"
  fi
fi
