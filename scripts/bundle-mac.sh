#!/bin/sh
# Build the release binary and stage a signed sloppy-code.app at target/release/bundle/.
#   scripts/bundle-mac.sh                  stage only (nothing installed, nothing launched)
#   scripts/bundle-mac.sh --install [-- APP ARGS]   install to ~/Applications and relaunch (scripts/mac-app)
set -eu
cd "$(dirname "$0")/.."
REPO=$(pwd)
export CARGO_HOME=${CARGO_HOME:-$HOME/.cargo} CARGO_NET_OFFLINE=${CARGO_NET_OFFLINE:-true}
# sccache only where it's installed; without it cargo builds plain
if sccache=$(command -v sccache); then
  export RUSTC_WRAPPER=${RUSTC_WRAPPER:-$sccache} SCCACHE_DIR=${SCCACHE_DIR:-$REPO/.cache/sccache} SCCACHE_CACHE_SIZE=${SCCACHE_CACHE_SIZE:-40G}
fi
install=
if [ "${1:-}" = --install ]; then install=1; shift; fi
[ "${1:-}" = -- ] && shift
scripts/lease cargo build --release -p sloppy-app --bin sloppy-code
target=${CARGO_TARGET_DIR:-target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
set -- --name sloppy-code --id dev.sloppy-code --exe sloppy-code --bin "$target/release/sloppy-code" \
  --icon packaging/icon.icns --version "$version" -- "$@"
if [ -n "$install" ]; then exec scripts/mac-app "$@"; fi
exec python3 scripts/mac_app_install.py --out "$target/release/bundle" "$@"
