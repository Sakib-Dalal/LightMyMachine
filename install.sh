#!/bin/sh
# Light My Mac installer.
#   curl -fsSL https://raw.githubusercontent.com/Sakib-Dalal/LightMyMac/main/install.sh | sh
# Installs lmm into ~/.local/bin. No sudo, no Homebrew, no daemon.
set -eu

REPO="Sakib-Dalal/LightMyMac"
BIN="lightmymac"
DEST="${LMM_PREFIX:-$HOME/.local/bin}"

say() { printf '  %s\n' "$1"; }
die() { printf 'error: %s\n' "$1" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || die "Light My Mac is macOS only"

case "$(uname -m)" in
    arm64) ARCH="aarch64" ;;
    x86_64) ARCH="x86_64" ;;
    *) die "unsupported cpu: $(uname -m)" ;;
esac

mkdir -p "$DEST"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

say "light my mac · $ARCH · installing to $DEST"

# 1. Prefer a release binary: no toolchain needed.
URL=""
if command -v curl >/dev/null 2>&1; then
    LATEST="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null \
        | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -1)" || LATEST=""
    [ -n "${LATEST:-}" ] && URL="https://github.com/$REPO/releases/download/$LATEST/$BIN-$ARCH-apple-darwin.tar.gz"
fi

if [ -n "$URL" ] && curl -fsSL "$URL" -o "$TMP/pkg.tar.gz" 2>/dev/null; then
    tar -xzf "$TMP/pkg.tar.gz" -C "$TMP"
    install -m 755 "$TMP/$BIN" "$DEST/$BIN"
    say "installed from release"
else
    # 2. No release for this cpu: build from source.
    command -v cargo >/dev/null 2>&1 || die "no release binary and no cargo. Install Rust first: https://rustup.rs"
    say "no release asset, building from source (about a minute)"
    command -v git >/dev/null 2>&1 || die "git is required to build from source"
    git clone --depth 1 "https://github.com/$REPO.git" "$TMP/src" >/dev/null 2>&1 || die "clone failed"
    ( cd "$TMP/src" && cargo build --release --quiet ) || die "build failed"
    install -m 755 "$TMP/src/target/release/$BIN" "$DEST/$BIN"
    say "built from source"
fi

ln -sf "$BIN" "$DEST/lmm" 2>/dev/null || true

case ":$PATH:" in
    *":$DEST:"*) ;;
    *) say "add this to your shell profile: export PATH=\"$DEST:\$PATH\"" ;;
esac

say "done. try: lmm scan"
