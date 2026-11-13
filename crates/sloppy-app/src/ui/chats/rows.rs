//! owner: D5-WP4 — 50 §6.7 R80–R89: cursor moves over RowIndex
//! Skeleton (D5-WP0): the API D1/D3b/D7 call. `start_cursor`/`move_cursor`/`switch_side` are WP4-private.

use futures::FutureExt;
use rune::Tx;
use sloppy_core::types::{Anchor, HEADER, LineKind, LineSpan, Side, lines_of};

use super::threads::Cursor;
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::diff::{Align, DiffViewState, Rect, RowIndex, RowRef};
use crate::ui::shell::page;

/// What the page header and the sticky bars cover at the top.
const COVERED: f32 = HEADER + 92.0;

/// D5-R84: `{hunk, start: min, end: max, side?}`. D3b uses it too.
pub fn span(hunk: &str, a: usize, b: usize, side: Option<Side>) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start: a.min(b) as u32,
        end: a.max(b) as u32,
        side,
    }
}

/// D5-R86 (async inside: `reveal_line` when the row isn't built).
pub fn reveal(s: &mut AppState, _b: &Bridge<AppState>, tx: &mut Tx, span: &LineSpan) {
    let start = span.start as usize;
    let built = index(s).row_rect(&span.hunk, start, span.side).is_some();
    // a virtualised diff builds a file and its lines only near the screen. D3b's `reveal_line` is
    // ready at once (the row is built by this handler's commit), so it isn't spawned.
    if !built && s.diff.reveal_line(&span.hunk, start).now_or_never().flatten().is_none() {
        return;
    }
    s.diff.scroll_row(tx, &span.hunk, start, span.side, Align::Center);
    s.diff.flash(span);
}

/// D5-R87.
pub fn reveal_anchor(s: &mut AppState, b: &Bridge<AppState>, tx: &mut Tx, a: &Anchor) {
    if let Some(lines) = lines_of(a) {
        reveal(s, b, tx, &lines);
    } else if !a.path.is_empty() {
        s.diff.scroll_to_file(tx, &a.path);
    }
}

/// D5-R81: the first changed line in view, else the first line in view.
pub(super) fn start_cursor(ix: &dyn RowIndex, win_h: f32) -> Option<Cursor> {
    let side = ix.is_split().then_some(Side::New);
    let visible: Vec<RowRef> = ix
        .rows(side)
        .into_iter()
        .filter(|r| {
            ix.row_rect(&r.hunk, r.index, r.side)
                .is_some_and(|[_, y, _, h]| y >= COVERED && y + h <= win_h)
        })
        .collect();
    let r = visible
        .iter()
        .find(|r| matches!(r.kind, LineKind::Add | LineKind::Del))
        .or(visible.first())?;
    Some(Cursor {
        hunk: r.hunk.clone(),
        head: r.index,
        anchor: r.index,
        side,
    })
}

/// D5-R82: one line up or down; `extend` keeps the pick's start and stays in the hunk.
pub(super) fn move_cursor(
    dv: &DiffViewState,
    ix: &dyn RowIndex,
    tx: &mut Tx,
    c: &Cursor,
    down: bool,
    extend: bool,
) -> Cursor {
    let list = ix.rows(c.side);
    let same = |a: &RowRef, b: &RowRef| (&a.hunk, a.index, a.side) == (&b.hunk, b.index, b.side);
    let at = ix
        .row(&c.hunk, c.head, c.side)
        .and_then(|row| list.iter().position(|r| same(r, &row)));
    let next = match at {
        Some(at) if down => list.get(at + 1),
        Some(at) => at.checked_sub(1).and_then(|i| list.get(i)),
        None => None,
    };
    let Some(next) = next.filter(|n| !extend || n.hunk == c.hunk) else {
        return c.clone();
    };
    dv.scroll_row(tx, &next.hunk, next.index, next.side, Align::Nearest);
    Cursor {
        hunk: next.hunk.clone(),
        head: next.index,
        anchor: if extend { c.anchor } else { next.index },
        side: c.side,
    }
}

/// D5-R83: the other side of a split row, where that side has a line; the pick becomes that one line.
pub(super) fn switch_side(ix: &dyn RowIndex, c: &Cursor) -> Cursor {
    let Some(side) = c.side else {
        return c.clone();
    };
    let other = if side == Side::Old { Side::New } else { Side::Old };
    match ix.split_partner(&c.hunk, c.head, side) {
        Some(index) => Cursor {
            hunk: c.hunk.clone(),
            head: index,
            anchor: index,
            side: Some(other),
        },
        None => c.clone(),
    }
}

/// The page's `RowIndex`.
pub(super) fn index(s: &AppState) -> Box<dyn RowIndex + '_> {
    page::diff_host(s).map_or(Box::new(NoRows), |h| Box::new(s.diff.index(h)))
}

/// A page with no diff rows.
struct NoRows;

impl RowIndex for NoRows {
    fn rows(&self, _: Option<Side>) -> Vec<RowRef> {
        Vec::new()
    }
    fn row(&self, _: &str, _: usize, _: Option<Side>) -> Option<RowRef> {
        None
    }
    fn row_rect(&self, _: &str, _: usize, _: Option<Side>) -> Option<Rect> {
        None
    }
    fn is_split(&self) -> bool {
        false
    }
    fn split_partner(&self, _: &str, _: usize, _: Side) -> Option<usize> {
        None
    }
    fn card_rect(&self, _: &str) -> Option<Rect> {
        None
    }
    fn card_rect_of(&self, _: &str) -> Option<Rect> {
        None
    }
    fn card_header_bottom(&self, _: &str) -> Option<f32> {
        None
    }
    fn selected_span(&self, _: Option<&String>) -> Option<(LineSpan, Rect)> {
        None
    }
}
