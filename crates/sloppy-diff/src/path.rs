//! owner: D3a-WP2 — 31 §3 path.ts (spec in 31, code and goldens here, 04 §10 G2)

use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::types::{DiffFile, FileStatus};

static GENERATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|/)(pnpm-lock\.yaml|package-lock\.json|yarn\.lock|bun\.lockb?|Cargo\.lock|go\.sum)$").unwrap()
});

/// `(dir incl. trailing '/', name)`
pub fn split_path(path: &str) -> (&str, &str) {
    path.split_at(path.rfind('/').map_or(0, |i| i + 1))
}

/// `old_path` when Deleted, else `new_path`.
pub fn display_path(file: &DiffFile) -> &str {
    if file.status == FileStatus::Deleted {
        &file.old_path
    } else {
        &file.new_path
    }
}

/// Lockfiles, tested on `new_path` (D3b-R2).
pub fn is_generated(file: &DiffFile) -> bool {
    GENERATED.is_match(&file.new_path)
}
