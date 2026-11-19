#!/bin/sh
# Fetches Symbols Nerd Font Mono (the icons and powerline glyphs shell prompts use; MIT) into
# .cache/nerd-symbols/<version>/, which is git-ignored. crates/sloppy-term/build.rs runs this when the font is
# missing and embeds it in the app, as Ghostty embeds the same font; nothing is downloaded once it's there.
#
# To bump: change V and take the zip's line from
#   https://github.com/ryanoasis/nerd-fonts/releases/download/v<version>/SHA-256.txt
# crates/sloppy-term/build.rs names the version too.
set -eu

V=3.4.0
SHA=8e617904b980fe3648a4b116808788fe50c99d2d495376cb7c0badbd8a564c47

dir="$(cd "$(dirname "$0")/.." && pwd)/.cache/nerd-symbols/$V"
[ -f "$dir/SymbolsNerdFontMono-Regular.ttf" ] && exit 0

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL -o "$tmp/nf.zip" "https://github.com/ryanoasis/nerd-fonts/releases/download/v$V/NerdFontsSymbolsOnly.zip"
echo "$SHA  $tmp/nf.zip" | shasum -a 256 -c - >/dev/null
mkdir -p "$dir"
unzip -q -o "$tmp/nf.zip" SymbolsNerdFontMono-Regular.ttf LICENSE -d "$dir"
echo "Symbols Nerd Font Mono $V in $dir"
