#!/bin/sh
# LightMyMachine installer for macOS and Linux.
#   curl -fsSL https://raw.githubusercontent.com/Sakib-Dalal/LightMyMachine/main/install.sh | sh
# Windows: run install.ps1 instead. No sudo, no daemon, no telemetry.
set -eu

REPO="Sakib-Dalal/LightMyMachine"
BIN="lightmymachine"
DEST="${LMM_PREFIX:-$HOME/.local/bin}"

say() { printf '  %s\n' "$1"; }
die() { printf 'error: %s\n' "$1" >&2; exit 1; }

os=$(uname -s)
arch=$(uname -m)

case "$os" in
    Darwin) plat="apple-darwin" ;;
    Linux)  plat="unknown-linux-gnu" ;;
    *) die "this script covers macOS and Linux. on Windows use install.ps1" ;;
esac

case "$arch" in
    arm64|aarch64) cpu="aarch64" ;;
    x86_64|amd64)  cpu="x86_64" ;;
    armv7l|armhf)  cpu="armv7" ;;
    *) cpu="" ;;
esac

mkdir -p "$DEST"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

say "lightmymachine · ${os} ${arch} · installing to ${DEST}"

URL=""
if [ -n "$cpu" ] && command -v curl >/dev/null 2>&1; then
    target="${cpu}-${plat}"
    LATEST="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null \
        | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -1)" || LATEST=""
    [ -n "${LATEST:-}" ] && URL="https://github.com/$REPO/releases/download/$LATEST/$BIN-$target.tar.gz"
fi

if [ -n "$URL" ] && curl -fsSL "$URL" -o "$TMP/pkg.tar.gz" 2>/dev/null; then
    mkdir -p "$TMP/unpacked"
    tar -xzf "$TMP/pkg.tar.gz" -C "$TMP/unpacked"
    # Archives keep the target name as their top folder, so look one level down.
    found=$(find "$TMP/unpacked" -type f -name "$BIN" -perm -u+x 2>/dev/null | head -1)
    [ -n "$found" ] || die "archive had no $BIN inside"
    install -m 755 "$found" "$DEST/$BIN"
    say "installed the prebuilt binary"
else
    # Any architecture, as long as rust is around: the crate builds natively.
    command -v cargo >/dev/null 2>&1 || die "no release for $arch and no cargo. install rust: https://rustup.rs"
    say "no prebuilt binary for ${arch}, building from source (about a minute)"
    command -v git >/dev/null 2>&1 || die "git is required to build from source"
    git clone --depth 1 "https://github.com/$REPO.git" "$TMP/src" >/dev/null 2>&1 || die "clone failed"
    ( cd "$TMP/src" && cargo build --release --quiet ) || die "build failed"
    install -m 755 "$TMP/src/target/release/$BIN" "$DEST/$BIN"
    say "built from source"
fi

# lmm stays as the short name so old habits and scripts keep working.
ln -sf "$BIN" "$DEST/lmm" 2>/dev/null || true

case ":$PATH:" in
    *":$DEST:"*) ;;
    *) say "add this to your shell profile: export PATH=\"$DEST:\$PATH\"" ;;
esac

say "done. try: lmm"
