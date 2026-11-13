#!/bin/sh
# owner: INT — keep source files small enough for parallel agents (after Rune's AGENTS.md):
# under 800 non-test lines; 1,500 is a hard cap. Non-test = lines before the first `#[cfg(test)]`.
# Test files/modules (tests.rs, *_tests.rs, tests/, or the test part of a file) must stay under 1,000 lines.
# Folder shape is checked by scripts/folder-shape.sh (exceptions in scripts/folder-shape-exceptions.txt).
# Files already over 800 are listed in scripts/file-size-exceptions.txt with a ceiling that only goes down.
set -eu
cd "$(dirname "$0")/.."
ex=scripts/file-size-exceptions.txt
fail=0
for f in $(git ls-files 'crates/*/src/*.rs' 'crates/*/src/**/*.rs'); do
  case $f in */tests/*|*/tests.rs|*_tests.rs|*_test.rs|*/testing.rs) continue ;; esac
  n=$(awk '/#\[cfg\(test\)\]/{exit} {c++} END{print c+0}' "$f")
  [ "$n" -le 800 ] && continue
  cap=$(awk -v f="$f" '$2==f {print $1}' "$ex" 2>/dev/null)
  if [ -n "$cap" ]; then
    [ "$n" -le "$cap" ] && continue
    echo "file-size: $f has $n non-test lines, over its ceiling $cap (split the area you touched)"; fail=1
  elif [ "$n" -gt 1500 ]; then
    echo "file-size: $f has $n non-test lines (hard cap 1500)"; fail=1
  else
    echo "file-size: $f has $n non-test lines (limit 800; split it or add it to $ex)"; fail=1
  fi
done
for f in $(git ls-files 'crates/*.rs'); do
  case $f in
    */tests/*|*/tests.rs|*_tests.rs|*_test.rs|*/testing.rs) n=$(wc -l <"$f") ;;
    *) n=$(awk '/#\[cfg\(test\)\]/{t=1} t{c++} END{print c+0}' "$f") ;;
  esac
  [ "$n" -le 1000 ] || { echo "file-size: $f has $n test lines (limit 1000; split the tests)"; fail=1; }
done
sh scripts/folder-shape.sh || fail=1
exit $fail
