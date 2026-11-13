#!/bin/sh
# owner: INT — the fast check while iterating: only the crates a change touches, plus the crates
# that depend on them. Full scripts/ci.sh still runs before merges.
#   scripts/check.sh            # vs main, including uncommitted edits
#   scripts/check.sh <base-ref>
set -eu
cd "$(dirname "$0")/.."
# tests never see the real HOME (prefs, ~/.claude, git config): a fresh one per run; cargo keeps its own home
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
test_home=$(mktemp -d "${TMPDIR:-/tmp}/sloppy-test-home.XXXXXX")
base=${1:-main}
crates=$(python3 - "$base" <<'PY'
import json, subprocess, sys
base = sys.argv[1]
changed = set(subprocess.check_output(["git", "diff", "--name-only", f"{base}...HEAD"], text=True).split())
changed |= set(subprocess.check_output(["git", "diff", "--name-only", "HEAD"], text=True).split())
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"]))
pkgs = {p["name"]: p for p in meta["packages"]}
dirs = {n: p["manifest_path"].rsplit("/", 1)[0] for n, p in pkgs.items()}
root = meta["workspace_root"] + "/"
hit = {n for n, d in dirs.items() for f in changed if (root + f).startswith(d + "/")}
if any(f in ("Cargo.toml", "Cargo.lock") for f in changed): hit = set(pkgs)
rdeps = {n: {m for m, p in pkgs.items() for d in p["dependencies"] if d["name"] == n} for n in pkgs}
todo, seen = list(hit), set(hit)
while todo:
    for m in rdeps[todo.pop()]:
        if m not in seen: seen.add(m); todo.append(m)
print(" ".join(sorted(seen)))
PY
)
[ -z "$crates" ] && { echo "check: nothing changed vs $base"; exit 0; }
echo "check: $crates"
cargo fmt --all --check
args=""; for c in $crates; do args="$args -p $c"; done
cargo clippy $args --all-targets -- -D warnings
HOME="$test_home" cargo test $args
sh scripts/file-size.sh
