#!/bin/sh
# owner: P0 (frozen wiring; INT after W1) — 04 §2.8. macOS runner only (U2).
# Tests that need git assume it is on PATH; node-only tests are #[ignore]d.
set -eu
cd "$(dirname "$0")/.."
# tests never see the real HOME (prefs, ~/.claude, git config): a fresh one per run; cargo keeps its own home
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
test_home=$(mktemp -d "${TMPDIR:-/tmp}/sloppy-test-home.XXXXXX")

cargo fmt --all --check
sh scripts/file-size.sh                              # files under 800 non-test lines (ceilings in scripts/file-size-exceptions.txt)
cargo build --workspace --all-targets                # fakes always compile; fixtures are a runtime switch
cargo clippy --workspace --all-targets -- -D warnings
HOME="$test_home" cargo test --workspace                               # fixture-mode tests run in their own binary (sloppy-app/tests/fixtures.rs)
