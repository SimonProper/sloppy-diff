//! Links the official libghostty-vt static library and embeds Symbols Nerd Font Mono, fetching each once if it
//! isn't there.
// ponytail: macOS only, as the app is; other targets need their own archive (Windows zips exist, Linux builds with Zig)

use std::path::PathBuf;
use std::process::Command;

/// Also in scripts/fetch-ghostty.sh.
const VERSION: &str = "1.0.1";
/// Also in scripts/fetch-nerd-symbols.sh.
const SYMBOLS: &str = "3.4.0";

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = root.join("scripts/fetch-ghostty.sh");
    let dir = root.join(".cache/ghostty-vt").join(VERSION);
    let lib = dir.join("libghostty-vt.a");
    println!("cargo:rerun-if-changed={}", script.display());
    println!("cargo:rerun-if-changed={}", lib.display());
    if !lib.exists() {
        let fetched = Command::new(&script).status().is_ok_and(|s| s.success());
        assert!(
            fetched,
            "libghostty-vt {VERSION} isn't in .cache/ghostty-vt and scripts/fetch-ghostty.sh failed (it needs the network once)"
        );
    }
    let script = root.join("scripts/fetch-nerd-symbols.sh");
    let font = root
        .join(".cache/nerd-symbols")
        .join(SYMBOLS)
        .join("SymbolsNerdFontMono-Regular.ttf");
    println!("cargo:rerun-if-changed={}", script.display());
    println!("cargo:rerun-if-changed={}", font.display());
    if !font.exists() {
        let fetched = Command::new(&script).status().is_ok_and(|s| s.success());
        assert!(
            fetched,
            "Symbols Nerd Font {SYMBOLS} isn't in .cache/nerd-symbols and scripts/fetch-nerd-symbols.sh failed (it needs the network once)"
        );
    }
    println!("cargo:rustc-env=NERD_SYMBOLS={}", font.display());
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
}
