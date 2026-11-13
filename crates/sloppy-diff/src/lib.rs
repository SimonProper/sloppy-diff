//! owner: P0 (frozen wiring; INT after W1) — 30 §2, §3
//! Diff parse, token annotation, highlighting, tree, split rows, whole-file merge. No Rune here.
//! Types and pure fns are always exported; the IO fns call `fake` while fixtures are on (04 §2.5, gaps/INT-fixtures.md).

mod annotate;
pub mod highlight;
mod hunk_text;
pub mod hunks;
mod parse;
// `sloppy_diff::path::{display_path, split_path, is_generated}`
pub mod path;
mod split;
mod tree;
mod whole;

pub mod fake;
#[cfg(feature = "testing")]
pub mod testing;

pub use crate::highlight::{HighlightError, Language, LineToken, Sources, TokenRole, TokenType, role_of};
pub use crate::hunks::{columns_of, find_hunk, line_stats, span_at, tinted, widest};
pub use crate::split::SplitRow;
pub use crate::tree::TreeNode;
pub use crate::whole::Gaps;
use sloppy_core::types::{DiffFile, WholeFile};

// Pure fns are always real (fakes exist to avoid IO, 04 §4; gap D1-WP2/INT).
pub use crate::{
    annotate::annotate_changes,
    highlight::{
        detect_language, fence_language, highlight_block, highlight_file, highlight_text, open_block, token_ranges,
    },
    hunk_text::hunk_text,
    parse::parse_diff,
    split::split_rows,
    tree::{file_tree, tree_order},
    whole::gaps_of,
};

// IO fns only.
sloppy_core::io_fns! { highlight, fake;
    pub async fn highlight_files(root: &str, from: &str, to: &str, files: &mut [DiffFile]);
}

sloppy_core::io_fns! { whole, fake;
    pub async fn get_whole_file(repo: &str, rev: &str, path: &str) -> sloppy_core::Result<WholeFile>;
}
