#!/bin/sh
# Fetches the official libghostty-vt static library (macOS, arm64 + x86_64) and its headers into
# .cache/ghostty-vt/<version>/, which is git-ignored. crates/sloppy-term/build.rs runs this when the
# library is missing; nothing is downloaded once it's there.
#
# To bump: change V, take the new zip's line from
#   https://release.files.ghostty.org/libghostty-vt/<version>/SHA256SUMS
# and check that file's signature once (key from https://lib.ghostty.org/vt/installing.html):
#   minisign -V -P RWQlAjJC23149WL2sEpT/l0QKy7hMIFhYdQOFy0Z7z7PbneUgvlsnYcV -m SHA256SUMS
# crates/sloppy-term/build.rs names the version too.
set -eu

V=1.0.1
SHA=c0f9631277f726154c8f521954d17cdc41aac4626fc0df8cf925a19ee58e829b

dir="$(cd "$(dirname "$0")/.." && pwd)/.cache/ghostty-vt/$V"
[ -f "$dir/libghostty-vt.a" ] && exit 0

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL -o "$tmp/vt.zip" "https://release.files.ghostty.org/libghostty-vt/$V/ghostty-vt-$V.xcframework.zip"
echo "$SHA  $tmp/vt.zip" | shasum -a 256 -c - >/dev/null
unzip -q "$tmp/vt.zip" -d "$tmp"
mkdir -p "$dir"
cp -R "$tmp/ghostty-vt.xcframework/macos-arm64_x86_64/." "$dir/"
echo "libghostty-vt $V in $dir"
