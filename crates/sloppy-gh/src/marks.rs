//! owner: D7-WP4 — 70 §6.7 R58–R59: place_threads, ReviewMark, where_

use indexmap::IndexMap;
use sloppy_core::types::{DiffFile, Hunk, Layout, ReviewThread, Side, in_span, span_at};

/// 70 §5.3: what one gutter row shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReviewMark {
    /// first covered line of some thread here
    pub first: bool,
    /// last covered line of some thread here
    pub last: bool,
    /// every thread covering this line (hairline while one is open)
    pub ids: Vec<String>,
    /// threads whose LAST line this is (the count bubble)
    pub threads: Vec<ReviewThread>,
}

/// `marks` keeps insertion order (the TS Map): keys `"{hunk}:{i}"`, or `"{hunk}:{i}:{side}"` in split.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Placed {
    pub marks: IndexMap<String, ReviewMark>,
    pub unplaced: Vec<ReviewThread>,
}

/// D7-R58 (D3b FileDiff).
pub fn place_threads(file: &DiffFile, hunks: &[Hunk], threads: &[ReviewThread], layout: Layout) -> Placed {
    let mut placed = Placed::default();
    for t in threads {
        if t.path != file.new_path && t.path != file.old_path {
            continue;
        }
        let span = match t.line {
            Some(line) if !t.is_outdated => span_at(std::slice::from_ref(file), &t.path, t.side, line, t.start_line),
            _ => None,
        };
        let Some(span) = span else {
            placed.unplaced.push(t.clone());
            continue;
        };
        let Some(hunk) = hunks.iter().find(|h| h.id == span.hunk) else {
            continue;
        };
        let indexes: Vec<u32> = (span.start..=span.end)
            .filter(|&i| hunk.lines.get(i as usize).is_some_and(|l| in_span(&span, i, l, None)))
            .collect();
        for (n, i) in indexes.iter().enumerate() {
            let key = match layout {
                Layout::Split => format!("{}:{i}:{}", hunk.id, if t.side == Side::Old { "old" } else { "new" }),
                Layout::Unified => format!("{}:{i}", hunk.id),
            };
            let last = n == indexes.len() - 1;
            let mark = placed.marks.entry(key).or_default();
            mark.first |= n == 0;
            mark.last |= last;
            mark.ids.push(t.id.clone());
            if last {
                mark.threads.push(t.clone());
            }
        }
    }
    placed
}

/// D7-R59: `"index.js:281"`.
pub fn where_(t: &ReviewThread) -> String {
    let name = t.path.rsplit('/').next().unwrap_or_default();
    match t.line {
        Some(line) if !t.file => format!("{name}:{line}"),
        _ => name.to_string(),
    }
}
