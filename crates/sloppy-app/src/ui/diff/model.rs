//! owner: D3b-WP1 — 31 R12–R16, R22, R26–R29, R46–R48: the row model
//! Pure: flattening, estimates, widths, question/draft mark maps, split-row ↔ line index, tab expansion.
//! Callers cache per (files version, layout, threads version) (R28); nothing here caches.

use std::collections::HashMap;

use sloppy_core::types::{DiffFile, DiffLine, GuideNote, Hunk, Layout, LineSpan, Side, Thread, in_span, lines_of};
use sloppy_diff::path::is_generated;
use sloppy_diff::{Gaps, SplitRow, split_rows, widest};

use super::view_state::WholeLoad;

/// Row height (mono 12.5 px, 20 px leading, R21); split rows start here and are measured once they wrap.
pub const ROW: f32 = 20.0;
/// A file's header and a hunk's, for guessing heights before they are measured (R26, R27). The file header's
/// 24 px controls sit 8 from its top and bottom, as from its left (`space`: equal padding in a rounded card).
pub const HEADER: f32 = 40.0;
pub const HUNK_TOP: f32 = 28.0;
pub const NOTE: f32 = 44.0;
pub const MESSAGE: f32 = 72.0;
/// R22: 96 gutter + 12 + 32 padding + 14 marker slot around a unified line's code.
pub const CHROME: f32 = 154.0;

/// One row of a FileDiff in its host's virtual list (R27). Host keys are `"{file_key}/{item}"`.
/// `hunk` is an index into the **shown** hunks (`shown_hunks`), as the old `{#each hunks as hunk, h}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowItem {
    Header,
    Message(Msg),
    /// whole-file context line; `before: None` = after the last hunk
    Gap {
        before: Option<usize>,
        n: usize,
    },
    Note {
        hunk: usize,
        n: usize,
    },
    /// 28 px header, or 0 px marker when whole
    HunkTop {
        hunk: usize,
    },
    /// unified: line index; split: split-row index
    Line {
        hunk: usize,
        row: usize,
    },
    /// D7 UnplacedThreads
    Unplaced,
    /// floating card's rounded bottom
    End,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Msg {
    Binary,
    NoChanges,
    WholeError(String),
}

/// A question's state (D5's `Status`, 50 §3).
pub use crate::ui::chats::threads::Status;

fn rank(s: Status) -> u8 {
    match s {
        Status::Live => 3,
        Status::Error => 2,
        Status::Unread => 1,
        Status::Seen => 0,
    }
}

/// One line's piece of a question's marker (R47).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub status: Status,
    pub first: bool,
    pub last: bool,
    /// the thread whose dot sits here, on its first line
    pub dot: Option<String>,
}

/// The hunks a FileDiff shows: all, or those in `only` (file order).
pub fn shown_hunks<'a>(file: &'a DiffFile, only: Option<&[String]>) -> Vec<&'a Hunk> {
    file.hunks
        .iter()
        .filter(|h| only.is_none_or(|o| o.contains(&h.id)))
        .collect()
}

/// R4 / R29: noise files and formatting-only files start collapsed unless `expanded`.
pub fn starts_open(file: &DiffFile, expanded: bool) -> bool {
    expanded || (!is_generated(file) && !file.changes.is_some_and(|c| c.formatting_only))
}

fn line_rows(hunk: &Hunk, layout: Layout) -> usize {
    match layout {
        Layout::Unified => hunk.lines.len(),
        Layout::Split => split_rows(hunk).len(),
    }
}

/// The text of the R19 banner when the whole file can't be shown.
const STALE: &str = "The file changed since the diff was read, reload to see it whole";

/// R8: the rows of one file, in body order.
/// - `whole`: the load when `whole_here` holds (R19), else None.
/// - `unplaced`: D7 has unplaced threads and `only` is not set.
/// - `floating`: an open body ends with the card's rounded bottom.
#[allow(clippy::too_many_arguments)]
pub fn flatten(
    file: &DiffFile,
    hunks: &[&Hunk],
    layout: Layout,
    open: bool,
    whole: Option<&WholeLoad>,
    notes: &[GuideNote],
    unplaced: bool,
    floating: bool,
) -> Vec<RowItem> {
    let mut rows = vec![RowItem::Header];
    if !open {
        return rows;
    }
    if file.binary {
        rows.push(RowItem::Message(Msg::Binary));
    } else if hunks.is_empty() {
        rows.push(RowItem::Message(Msg::NoChanges));
    } else {
        let gaps = whole.and_then(|w| w.gaps.as_ref());
        if let Some(w) = whole.filter(|w| w.gaps.is_none()) {
            rows.push(RowItem::Message(Msg::WholeError(
                w.error.clone().unwrap_or_else(|| STALE.into()),
            )));
        }
        for (h, hunk) in hunks.iter().enumerate() {
            let lead = gaps.and_then(|g| g.before.get(h)).map_or(0, Vec::len);
            rows.extend((0..lead).map(|n| RowItem::Gap { before: Some(h), n }));
            let mine = notes.iter().filter(|n| n.hunk == hunk.id).count();
            rows.extend((0..mine).map(|n| RowItem::Note { hunk: h, n }));
            rows.push(RowItem::HunkTop { hunk: h });
            rows.extend((0..line_rows(hunk, layout)).map(|row| RowItem::Line { hunk: h, row }));
        }
        let after = gaps.map_or(0, |g| g.after.len());
        rows.extend((0..after).map(|n| RowItem::Gap { before: None, n }));
        if unplaced {
            rows.push(RowItem::Unplaced);
        }
    }
    if floating {
        rows.push(RowItem::End);
    }
    rows
}

/// R27: one row's height before it is measured. `whole`: the whole file is shown (hunk tops are 0 px markers).
pub fn item_estimate(item: &RowItem, whole: bool) -> f32 {
    match item {
        RowItem::Header => HEADER,
        RowItem::Message(_) => MESSAGE,
        RowItem::Gap { .. } | RowItem::Line { .. } => ROW,
        RowItem::Note { .. } => NOTE,
        RowItem::HunkTop { .. } if whole => 0.0,
        RowItem::HunkTop { .. } => HUNK_TOP,
        // ponytail: guesses, the virtual list measures them on first mount
        RowItem::Unplaced => 40.0,
        RowItem::End => 16.0,
    }
}

/// R26: a whole file's height before it is measured: `42 + (open ? Σ (28 + rows × 20) : 0)`.
pub fn file_estimate(hunks: &[&Hunk], layout: Layout, open: bool) -> f32 {
    if !open {
        return HEADER;
    }
    HEADER
        + hunks
            .iter()
            .map(|h| HUNK_TOP + line_rows(h, layout) as f32 * ROW)
            .sum::<f32>()
}

/// R22: the widest unified hunk or gap run, `widest × ch + 154`; 0 without lines. The host takes
/// `max(viewport, this)` over its files for the list's `min_w`.
pub fn content_width(hunks: &[&Hunk], gaps: Option<&Gaps>, ch: f32) -> f32 {
    let runs = hunks.iter().map(|h| h.lines.as_slice());
    let gap_runs = gaps
        .into_iter()
        .flat_map(|g| g.before.iter().chain([&g.after]).map(Vec::as_slice));
    runs.chain(gap_runs)
        .filter(|r| !r.is_empty())
        .map(|r| widest(r) as f32 * ch + CHROME)
        .fold(0.0, f32::max)
}

/// R46: the lines of `a` shown in this diff, keyed as the markers are (`hunk:i`, split `hunk:i:side`),
/// on the side it was picked on.
pub fn shown_keys(hunks: &[&Hunk], layout: Layout, a: &LineSpan) -> Vec<String> {
    let Some(hunk) = hunks.iter().find(|h| h.id == a.hunk) else {
        return Vec::new();
    };
    let (start, end) = (a.start as usize, a.end as usize);
    let picked = || hunk.lines.iter().take(end + 1).skip(start);
    // picked in unified layout: on the new side, unless only removed lines were picked
    let side = a.side.unwrap_or(if picked().any(|l| l.new.is_some()) {
        Side::New
    } else {
        Side::Old
    });
    let split = layout == Layout::Split;
    let mut keys = Vec::new();
    for (i, line) in picked().enumerate().map(|(n, l)| (start + n, l)) {
        if !in_span(a, i as u32, line, None) || (split && !on_side(line, side)) {
            continue;
        }
        keys.push(match split {
            true => format!("{}:{i}:{}", a.hunk, side_str(side)),
            false => format!("{}:{i}", a.hunk),
        });
    }
    keys
}

fn on_side(line: &DiffLine, side: Side) -> bool {
    use sloppy_core::types::LineKind::{Add, Del};
    !matches!((side, line.kind), (Side::Old, Add) | (Side::New, Del))
}

pub(super) fn side_str(side: Side) -> &'static str {
    match side {
        Side::Old => "old",
        Side::New => "new",
    }
}

/// R47: the question markers by `shown_keys`. `threads` are `threads.in_(shown hunk ids)` in list order,
/// each with `threads.status(t)`; overlapping questions show the most pressing state.
pub fn marks<'a>(
    hunks: &[&Hunk],
    layout: Layout,
    threads: impl IntoIterator<Item = (&'a Thread, Status)>,
) -> HashMap<String, Mark> {
    let mut map: HashMap<String, Mark> = HashMap::new();
    for (thread, status) in threads {
        let Some(a) = lines_of(&thread.anchor) else { continue };
        let keys = shown_keys(hunks, layout, &a);
        let n_last = keys.len().saturating_sub(1);
        for (n, key) in keys.into_iter().enumerate() {
            let before = map.get(&key);
            let mark = Mark {
                status: match before {
                    Some(b) if rank(b.status) > rank(status) => b.status,
                    _ => status,
                },
                first: n == 0 || before.is_some_and(|b| b.first),
                last: n == n_last || before.is_some_and(|b| b.last),
                dot: if n == 0 {
                    Some(thread.id.clone())
                } else {
                    before.and_then(|b| b.dot.clone())
                },
            };
            map.insert(key, mark);
        }
    }
    map
}

/// R48: drafts put away unsent, by the last of their shown keys → their index in `threads.drafts`.
/// Later drafts win.
pub fn draft_marks<'a>(
    hunks: &[&Hunk],
    layout: Layout,
    spans: impl IntoIterator<Item = Option<&'a LineSpan>>,
) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for (i, span) in spans.into_iter().enumerate() {
        if let Some(last) = span.and_then(|s| shown_keys(hunks, layout, s).pop()) {
            map.insert(last, i);
        }
    }
    map
}

/// The cells of line row `row` as `(line index, side)`: unified one cell (side None); split the
/// present sides, old then new (a context line is in both with the same index, R13).
/// `splits` is `split_rows(hunk)` in split, ignored in unified.
pub fn cells(layout: Layout, hunk: &Hunk, splits: &[SplitRow], row: usize) -> Vec<(usize, Option<Side>)> {
    match layout {
        Layout::Unified => (row < hunk.lines.len()).then_some((row, None)).into_iter().collect(),
        Layout::Split => splits.get(row).map_or(Vec::new(), |r| {
            let old = r.left.map(|i| (i, Some(Side::Old)));
            let new = r.right.map(|i| (i, Some(Side::New)));
            old.into_iter().chain(new).collect()
        }),
    }
}

/// The line row holding line `index` (R50): unified the index itself; split the row whose cell on
/// `side` is that line (either side when None).
pub fn row_of(layout: Layout, hunk: &Hunk, splits: &[SplitRow], index: usize, side: Option<Side>) -> Option<usize> {
    match layout {
        Layout::Unified => (index < hunk.lines.len()).then_some(index),
        Layout::Split => splits.iter().position(|r| match side {
            Some(Side::Old) => r.left == Some(index),
            Some(Side::New) => r.right == Some(index),
            None => r.left == Some(index) || r.right == Some(index),
        }),
    }
}

/// R16: tabs to 8-column stops (Rune's mono stops are 4), with byte `ranges` remapped onto the result.
/// Columns count chars; offsets stay bytes.
pub fn expand_tabs(text: &str, ranges: &[(usize, usize)]) -> (String, Vec<(usize, usize)>) {
    if !text.contains('\t') {
        return (text.to_owned(), ranges.to_vec());
    }
    let mut out = String::with_capacity(text.len() + 8);
    // byte offset in `text` → byte offset in `out`, for every offset 0..=len
    let mut at = Vec::with_capacity(text.len() + 1);
    let mut col = 0;
    for (b, c) in text.char_indices() {
        at.resize(b, out.len()); // offsets inside a char map past it
        at.push(out.len());
        if c == '\t' {
            let n = 8 - col % 8;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            out.push(c);
            col += 1;
        }
    }
    at.resize(text.len(), out.len());
    at.push(out.len());
    let map = |b: usize| at[b.min(text.len())];
    (out, ranges.iter().map(|&(a, b)| (map(a), map(b))).collect())
}
