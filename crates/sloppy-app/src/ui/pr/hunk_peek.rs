//! owner: D7-WP8 — 70 §7.15: HunkPeek

use std::sync::Arc;

use rune::{El, col, el};
use sloppy_core::types::{DiffFile, DiffLine, ReviewThread, find_hunk, span_at};

use crate::ui::diff::diff_rows::diff_rows;
use crate::ui::visual::t;

/// The last `lines` lines a thread is on: from the diff on screen when it has them, else from GitHub's hunk.
pub fn peek_rows(thread: &ReviewThread, files: &[DiffFile], lines: usize) -> Vec<(Arc<DiffLine>, usize)> {
    if thread.file {
        return Vec::new();
    }
    let here = thread
        .line
        .and_then(|line| span_at(files, &thread.path, thread.side, line, thread.start_line.or(Some(line))))
        .and_then(|span| Some((find_hunk(files, &span.hunk)?.1, span.end as usize)));
    if let Some((hunk, end)) = here {
        let from = (end + 1).saturating_sub(lines);
        return (from..=end.min(hunk.lines.len().saturating_sub(1)))
            .map(|i| (Arc::new(hunk.lines[i].clone()), i))
            .collect();
    }
    let p = &thread.path;
    let patch = format!("diff --git a/{p} b/{p}\n--- a/{p}\n+++ b/{p}\n{}", thread.diff_hunk);
    let parsed = sloppy_diff::parse_diff(&patch);
    let Some(hunk) = parsed.first().and_then(|f| f.hunks.first()) else {
        return Vec::new();
    };
    let from = hunk.lines.len().saturating_sub(lines);
    hunk.lines[from..]
        .iter()
        .enumerate()
        .map(|(i, l)| (Arc::new(l.clone()), i))
        .collect()
}

/// 70 §7.15: DiffRows over [`peek_rows`] with a bottom line; nothing without rows.
pub fn hunk_peek(thread: &ReviewThread, files: &[DiffFile], lines: usize) -> El {
    let rows = peek_rows(thread, files, lines);
    if rows.is_empty() {
        return el();
    }
    col()
        .w_full()
        .child(diff_rows::<crate::AppState>(&rows, |_, _| false, |_| false, None))
        .child(el().w_full().h(1.0).fill(t().line))
}
