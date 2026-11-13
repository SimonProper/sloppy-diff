//! owner: D3b-WP4 — 31 R35–R45, R73: selection layer, RowIndex
//! The page list (`DiffViewState.page`, which hosts write), the `RowIndex` D5 and D7 read rows through, gutter drag
//! picking (R37), the text-selection offer (R38–R45), and copies out of diff code (R16 tab restore, R73).
//! FileDiff hangs the gutter and code hooks built here on its rows (`FileDiff::hooks`).
#![allow(clippy::type_complexity)] // the 31 §3 `Rc<dyn Fn(&mut S, ..)>` callback shapes (gaps/D3b-WP0.md 4)

use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, Drag, El, Key, KeyEvent, Phase, Picked, SelectionChange, TextSelection, TextStyle, Tx, row, text};
use sloppy_core::types::{DiffFile, DiffLine, Hunk, Layout, LineKind, LineSpan, Side};
use sloppy_diff::path::display_path;
use sloppy_diff::{Gaps, split_rows};

use super::file_diff::{FileDiff, row_key};
use super::model::{self, RowItem};
use super::rows::Hooks;
use super::view_state::{DiffViewState, FileKey, Lens, Offer, RowAddr};
use crate::ui::chats::Threads;
use crate::ui::chats::rows::span;
use crate::ui::chats::threads::Intent;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, t};

mod index;
use index::Index;

/// A window-coords rect `[x, y, w, h]`, as Rune's `window_layout` gives it (gaps/D3b-WP0.md 1).
pub type Rect = [f32; 4];

/// For D5 (ask/rows.ts, CommentComposer, editor paste) and D7 (pr/jump.ts).
/// This replaces every DOM query on data-* attributes. Names follow 50-chat.md §4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRef {
    pub hunk: String,
    pub index: usize,
    pub side: Option<Side>,
    pub kind: LineKind,
    pub file: FileKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Nearest,
    Center,
}

pub trait RowIndex {
    /// Line rows of open files in page order (gap rows excluded); with `side`, only that side's cells.
    /// Model order, so it does not stop at unmounted rows (old DOM: rendered rows only).
    fn rows(&self, side: Option<Side>) -> Vec<RowRef>;
    /// Old rowOf: the row on `side` if given and present, else any row of that line.
    fn row(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<RowRef>;
    /// Window coords, None when not mounted.
    fn row_rect(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<Rect>;
    /// Any rendered row carries a side (old `document.querySelector('main [data-side]')`).
    fn is_split(&self) -> bool;
    /// The other cell's index in the same split row (old switchSide), None when that side is a filler or not split.
    fn split_partner(&self, hunk: &str, index: usize, side: Side) -> Option<usize>;
    /// The section rect of the file holding `path` (new_path), and of the file holding a row (old `row.closest('section')`).
    fn card_rect(&self, path: &str) -> Option<Rect>;
    fn card_rect_of(&self, hunk: &str) -> Option<Rect>;
    /// The bottom of that file's header as drawn now: the overlay copy while stuck (R30), else the in-list header row.
    fn card_header_bottom(&self, path: &str) -> Option<f32>;
    /// Old selectedSpan(main): the native text selection's end points as a span, plus its bounding rect (R40).
    /// `within`: limit it to one file (FileDiff's own use), None = anywhere in the diffs.
    fn selected_span(&self, within: Option<&FileKey>) -> Option<(LineSpan, Rect)>;
}

/// What a page that hosts FileDiffs gives them (D1 FilesHost, D4 guide host, small non-virtual hosts).
pub trait DiffHost {
    /// The page column from `page_column(avail, left, right, cap)` (D1-R133), viewport coords.
    /// FileDiff pins its chrome, the overlay header and the marker slot to it (R24, R30).
    fn column(&self) -> (/*margin_left*/ f32, /*width*/ f32);
    /// The FileDiffs on the page, in page order (find sources, `RowIndex::rows`).
    fn files(&self) -> &[FileKey];
    /// Mounted-row rects from the last commit, by row key (`row_rect`, `row_at`, card rects).
    fn rect(&self, row_key: &str) -> Option<Rect>;
}

/// The last copy made from diff code (R73).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffCopy {
    /// as copied
    pub text: String,
    /// the file's new_path
    pub path: String,
}

/// One FileDiff as its page lists it (GAP(D3b-WP3-1)): what the page-level entry points need (`RowIndex`,
/// `scroll_row`, `scroll_to_file`, `reveal_line`, `flash`, `poll`, `offer_key`) and what an R4 open override
/// is held under. Hosts build them with `FileDiff::page_file` and hand the page's list, in page order, to
/// `DiffViewState::set_page` whenever it changes (where they bump `find.sources_version`, and on layout changes).
#[derive(Clone)]
pub struct PageFile {
    pub key: FileKey,
    pub files: Arc<Vec<DiffFile>>,
    pub index: usize,
    pub files_version: u64,
    pub only: Option<Vec<String>>,
    pub layout: Layout,
    /// R31: where a jump puts the file's top, from the window top
    pub jump: f32,
    /// R24: the column width (card and split-cell rects)
    pub column: f32,
    /// the guide section id the chat context carries (R43)
    pub section: Option<String>,
    /// R4: the derived open state's inputs
    pub reviewed: bool,
    pub remember: Option<String>,
    pub expanded: bool,
}

impl PageFile {
    pub fn file(&self) -> &DiffFile {
        &self.files[self.index]
    }

    pub fn shown(&self) -> Vec<&Hunk> {
        model::shown_hunks(self.file(), self.only.as_deref())
    }

    /// R4: what clears a hand-made override when it changes.
    pub fn identity(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (
            self.files_version,
            &self.file().id,
            self.reviewed,
            &self.remember,
            self.expanded,
        )
            .hash(&mut h);
        h.finish()
    }
}

/// R4: the hand override while its identity holds, else `!reviewed && (stored ?? starts_open)`.
pub fn is_open(st: &DiffViewState, p: &PageFile) -> bool {
    let held = st.files.get(&p.key).filter(|f| f.open_for == Some(p.identity()));
    held.and_then(|f| f.open).unwrap_or_else(|| {
        let stored = p
            .remember
            .as_deref()
            .and_then(|scope| st.folds.stored_open(scope, display_path(p.file())));
        !p.reviewed && stored.unwrap_or_else(|| model::starts_open(p.file(), p.expanded))
    })
}

/// A split cell exists on `side` for this line.
pub(super) fn on_side(line: &DiffLine, side: Side) -> bool {
    match side {
        Side::Old => line.old.is_some(),
        Side::New => line.new.is_some(),
    }
}

/// A listed file's line: its file, shown-hunk index, line row and cell.
pub(super) struct Found<'a> {
    pub page: &'a PageFile,
    pub h: usize,
    pub row: usize,
    pub side: Option<Side>,
    pub kind: LineKind,
}

impl Found<'_> {
    pub fn row_key(&self) -> String {
        row_key(
            &self.page.key,
            &RowItem::Line {
                hunk: self.h,
                row: self.row,
            },
        )
    }
}

/// The first listed file (page order; open ones only with `open`) that shows `hunk`, and where line `index`
/// sits in it. In split the cell is `side` where the line has one, else `prefer`'s, else the other.
pub(super) fn locate<'a>(
    st: &'a DiffViewState,
    hunk: &str,
    index: usize,
    side: Option<Side>,
    prefer: Side,
    open: bool,
) -> Option<Found<'a>> {
    st.page.iter().filter(|p| !open || is_open(st, p)).find_map(|p| {
        let hunks = p.shown();
        let h = hunks.iter().position(|x| x.id == hunk)?;
        let line = hunks[h].lines.get(index)?;
        let other = if prefer == Side::Old { Side::New } else { Side::Old };
        let side = match p.layout {
            Layout::Unified => None,
            Layout::Split => [side, Some(prefer), Some(other)]
                .into_iter()
                .flatten()
                .find(|&s| on_side(line, s)),
        };
        let splits = if side.is_some() {
            split_rows(hunks[h])
        } else {
            Vec::new()
        };
        Some(Found {
            page: p,
            h,
            row: model::row_of(p.layout, hunks[h], &splits, index, side)?,
            side,
            kind: line.kind,
        })
    })
}

/// R41: the offer's `(top, left)` under `under` (`bottom`, `right`) inside the file's card (`box_left`, `box_right`).
pub fn offer_place(bottom: f32, right: f32, box_left: f32, box_right: f32, review: bool) -> (f32, f32) {
    let width = if review { 200.0 } else { 116.0 };
    (
        bottom + 4.0,
        (box_left + 8.0).max((right - 40.0).min(box_right - 24.0 - width)),
    )
}

/// R40 (rows.ts selectedSpan): the line span a text selection covers inside file `file`, whose shown hunks are
/// `hunks`. Both ends must be line-row code of that file, in one hunk and on one side. Ending at the very start
/// of a later row (a triple click) selects none of it: the end moves to the previous row on that side.
pub fn selection_span(sel: &TextSelection, file: &str, hunks: &[&Hunk]) -> Option<LineSpan> {
    let addr = |t: &rune::SelectedText| RowAddr::from_code_key(t.key()?).filter(|a| a.file == file);
    let (first, last) = (sel.texts().first()?, sel.texts().last()?);
    let (a, b) = (addr(first)?, addr(last)?);
    if a.hunk != b.hunk || a.side != b.side {
        return None;
    }
    let mut end = b.index;
    if b.index != a.index && last.range() == (0..0) {
        let lines = &hunks.iter().find(|h| h.id == a.hunk)?.lines;
        let has = |i: &usize| a.side.is_none_or(|s| lines.get(*i).is_some_and(|l| on_side(l, s)));
        end = (0..b.index).rev().find(has).unwrap_or(b.index);
    }
    Some(span(&a.hunk, a.index, end, a.side))
}

/// What a copy hook reads its lines from: one FileDiff's file and, while it shows the whole file, its gaps.
#[derive(Clone)]
pub struct CopySource {
    pub key: FileKey,
    pub files: Arc<Vec<DiffFile>>,
    pub index: usize,
    pub gaps: Option<Arc<Gaps>>,
}

impl CopySource {
    /// The source text of the code text keyed `key` (a line row's or a gap row's), and its file's new_path.
    fn line(&self, key: &str) -> Option<(&str, &str)> {
        let file = &self.files[self.index];
        if let Some(a) = RowAddr::from_code_key(key).filter(|a| a.file == self.key) {
            let hunk = file.hunks.iter().find(|h| h.id == a.hunk)?;
            return Some((&hunk.lines.get(a.index)?.text, &file.new_path));
        }
        // "{file}/gapcode/{before | after}/{n}[/{side}]" (rows.rs)
        let rest = key.strip_prefix(&self.key)?.strip_prefix("/gapcode/")?;
        let mut parts = rest.split('/');
        let (at, n) = (parts.next()?, parts.next()?.parse::<usize>().ok()?);
        let gaps = self.gaps.as_deref()?;
        let line = match at {
            "after" => gaps.after.get(n),
            h => gaps.before.get(h.parse::<usize>().ok()?)?.get(n),
        }?;
        Some((&line.text, &file.new_path))
    }
}

/// R16 / R73: what copying `sel` takes when it starts in diff code: each selected text's source, with the tabs
/// the row drew as spaces put back (a partly selected tab copies whole), joined by newlines; None otherwise.
pub fn copy_text(sel: &TextSelection, sources: &[CopySource]) -> Option<DiffCopy> {
    let line = |key: Option<&str>| key.and_then(|k| sources.iter().find_map(|s| s.line(k)));
    let texts: Vec<_> = sel.texts().iter().filter(|t| t.is_selected()).collect();
    let (_, path) = line(texts.first()?.key())?;
    let path = path.to_owned();
    let pieces: Vec<String> = texts
        .iter()
        .map(|t| match line(t.key()) {
            Some((src, _)) => untab(src, t.range()),
            None => t.text().to_owned(),
        })
        .collect();
    Some(DiffCopy {
        text: pieces.join("\n"),
        path,
    })
}

/// The part of `src` shown at bytes `range` of its tab-expanded text (R16).
fn untab(src: &str, range: std::ops::Range<usize>) -> String {
    let bounds: Vec<usize> = src.char_indices().map(|(b, _)| b).chain([src.len()]).collect();
    let pairs: Vec<(usize, usize)> = bounds.iter().map(|&b| (b, b)).collect();
    let (_, at) = model::expand_tabs(src, &pairs);
    // at[i].0 = where source boundary bounds[i] lands in the expanded text
    let start = bounds
        .iter()
        .zip(&at)
        .rev()
        .find(|(_, x)| x.0 <= range.start)
        .map_or(0, |(b, _)| *b);
    let end = bounds
        .iter()
        .zip(&at)
        .find(|(_, x)| x.0 >= range.end)
        .map_or(src.len(), |(b, _)| *b);
    src[start..end.max(start)].to_owned()
}

thread_local! {
    // ponytail: `selection_copy` hooks see no state, so a copy lands here and `DiffViewState::poll` (every
    // frame) moves it into `copy`: Some(record) or None (a copy our hook saw that wasn't diff code). One
    // per UI thread, i.e. per app; the clipboard is too.
    static COPIED: RefCell<Option<Option<DiffCopy>>> = const { RefCell::new(None) };
}

/// A `selection_copy` hook over `sources`: copies diff code with its tabs (R16) and records it (R73). Hosts
/// put one on their row list (`.selection_group(true).selection_copy(copy_hook(..))`), so a selection across
/// rows copies through it; each line's code text carries its own for a selection inside one line.
pub fn copy_hook(sources: Vec<CopySource>) -> impl Fn(&TextSelection) -> Option<String> + 'static {
    move |sel| {
        let copy = copy_text(sel, &sources);
        let text = copy.as_ref().map(|c| c.text.clone());
        COPIED.set(Some(copy));
        text
    }
}

/// The gutter key a drag picks rows by: `"{file}/gutter/{hunk}/{index}[/{side}]"`.
fn gutter_key(a: &RowAddr) -> String {
    a.code_key().replacen("/code/", "/gutter/", 1)
}

/// The line cell of `file` an `element_at` pick is in (R37 `row_at`): its code text or its gutter, or a number
/// inside the gutter. Picked paths are the ancestors' keys joined by `/`.
fn addr_at(p: &Picked, file: &str) -> Option<RowAddr> {
    let path = p
        .path()
        .replacen(&format!("{file}/gutter/"), &format!("{file}/code/"), 1);
    let at = path
        .rfind(&format!("{file}/code/"))
        .filter(|&i| i == 0 || path[..i].ends_with('/'))?;
    // drop the unkeyed `#n` segments under the cell
    let mut key = &path[at..];
    while let Some((head, _)) = key.rsplit_once('/').filter(|(_, t)| t.starts_with('#')) {
        key = head;
    }
    RowAddr::from_code_key(key).filter(|a| a.file == file)
}

/// R41: what an offer on `span` hangs off: its last line's gutter, and the key of that line's row.
fn offer_keys(p: &PageFile, span: &LineSpan) -> Option<(RowAddr, String)> {
    let anchor = RowAddr {
        file: p.key.clone(),
        hunk: span.hunk.clone(),
        index: span.end as usize,
        side: span.side,
    };
    let hunks = p.shown();
    let h = hunks.iter().position(|x| x.id == anchor.hunk)?;
    let splits = match p.layout {
        Layout::Split => split_rows(hunks[h]),
        Layout::Unified => Vec::new(),
    };
    let r = model::row_of(p.layout, hunks[h], &splits, anchor.index, anchor.side)?;
    Some((anchor, row_key(&p.key, &RowItem::Line { hunk: h, row: r })))
}

/// Clears every file's offer (R45: a press outside it). True when one was shown.
fn clear_offers(st: &mut DiffViewState) -> bool {
    st.files.values_mut().filter_map(|f| f.offer.take()).count() > 0
}

/// R43: takes `file`'s offer away, with the section the question goes out with.
fn take_offer(st: &mut DiffViewState, file: &str) -> Option<(LineSpan, Option<String>)> {
    let offer = st.files.get_mut(file)?.offer.take()?;
    let section = st.page.iter().find(|p| p.key == file).and_then(|p| p.section.clone());
    Some((offer.span, section))
}

/// R43: asks about an offer `take_offer` took. True when there was one.
fn accept(th: &mut Threads, offer: Option<(LineSpan, Option<String>)>, intent: Option<Intent>, fresh: bool) -> bool {
    let Some((span, section)) = offer else {
        return false;
    };
    if let Some(i) = intent {
        th.set_intent(i);
    }
    th.select(span, section, fresh);
    true
}

impl<S: 'static> FileDiff<S> {
    /// GAP(D3b-WP3-12): the selection layer's row hooks. `gutter`: drag picking (R37) and the offer's anchor
    /// (R41); `code`: the offer from a text selection (R39, R45) and copying (R16, R73).
    pub(super) fn select_hooks(&self, s: &S, cx: &mut Cx<S>, hooks: &mut Hooks) {
        let p = Rc::new(self.page_file());
        let lens = self.state;
        // gap rows carry no hook: the host's list-level `copy_hook` (with `copy_source`) covers them
        let copy: Rc<dyn Fn(&TextSelection) -> Option<String>> = Rc::new(copy_hook(vec![CopySource {
            key: p.key.clone(),
            files: p.files.clone(),
            index: p.index,
            gaps: None,
        }]));
        let Some(threads) = self.threads else {
            hooks.code = Some(Rc::new(move |c, _| {
                let copy = copy.clone();
                c.selectable(true).selection_copy(move |sel| copy(sel))
            }));
            return;
        };

        // R39 / R45: offer the selection once it stops dragging, drop the offer when it goes
        let pf = p.clone();
        let on_sel: Rc<dyn Fn(&mut S, &SelectionChange, &mut Tx)> = Rc::new(move |s, ch, tx| {
            let f = (lens.1)(s).files.entry(pf.key.clone()).or_default();
            if ch.dragging() || f.drag.is_some() {
                if f.offer.take().is_none() {
                    tx.live_only();
                }
                return;
            }
            // every row holding a piece hears the change: they all read the whole selection, so they agree
            let span = ch
                .selection()
                .or(tx.text_selection())
                .and_then(|sel| selection_span(sel, &pf.key, &pf.shown()));
            if f.offer.as_ref().map(|o| &o.span) == span.as_ref() {
                tx.live_only();
                return;
            }
            f.offer = span.map(|span| Offer {
                span,
                top: f32::NAN,
                left: f32::NAN,
            });
        });
        hooks.code = Some(Rc::new(move |c, _| {
            let (copy, on_sel) = (copy.clone(), on_sel.clone());
            c.selectable(true)
                .selection_copy(move |sel| copy(sel))
                .on_selection_change(move |s: &mut S, ch, tx| on_sel(s, ch, tx))
        }));

        // R41: the offer hangs off its last line's gutter, so it scrolls with the rows. Positions are read
        // through `cx`, so the view runs again once the gutter and the row have rects.
        let offer = (lens.0)(s)
            .files
            .get(&p.key)
            .and_then(|f| f.offer.as_ref())
            .and_then(|o| {
                let (anchor, row) = offer_keys(&p, &o.span)?;
                let g = cx.window_layout(&gutter_key(&anchor))?;
                // the card's left edge is its row's
                let row = cx.window_layout(&row)?;
                // a selection: under its line boxes; a drag (`left` set): under the last line, at the pointer.
                // A selection out of sight falls back to the line's bottom, as far right as the card goes.
                let boxes = if o.left.is_nan() {
                    cx.selection_rects()
                } else {
                    Vec::new()
                };
                let (bottom, right) = match boxes.is_empty() {
                    false => boxes.iter().fold((f32::MIN, f32::MIN), |(b, r), x| {
                        (b.max(x[1] + x[3]), r.max(x[0] + x[2]))
                    }),
                    true => (g[1] + g[3], g[0] + if o.left.is_nan() { p.column } else { o.left }),
                };
                let review = (threads.0)(s).review().is_some();
                let (top, left) = offer_place(bottom, right, row[0], row[0] + p.column, review);
                Some((anchor, left - g[0], top - g[1], review))
            });
        let file = p.key.clone();
        let place = move |addr: &RowAddr| {
            let (_, x, y, review) = offer.as_ref().filter(|o| o.0 == *addr)?;
            Some(offer_el(lens, threads, &file, *review).absolute(*x, *y))
        };

        // R37: gutter drag picking
        let within = self.rows_in;
        hooks.gutter = Some(Rc::new(move |g, addr| {
            let (a, p) = (addr.clone(), p.clone());
            let g = g
                .key(gutter_key(addr))
                .keeps_text_selection()
                .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag(s, lens, threads, &p, &a, within, d, tx));
            match place(addr) {
                Some(offer) => g.child(offer),
                None => g,
            }
        }));
    }

    /// For a host's list-level `copy_hook`: this file's lines, and its whole-file gaps while shown (R16, R73).
    pub fn copy_source(&self, s: &S) -> CopySource {
        let key = self.key();
        let gaps = (self.state.0)(s)
            .files
            .get(&key)
            .filter(|f| f.show_whole)
            .and_then(|f| f.whole.as_ref())
            .filter(|w| w.file_version == self.files_version)
            .and_then(|w| w.gaps.clone())
            .map(Arc::new);
        CopySource {
            key,
            files: self.files.clone(),
            index: self.index,
            gaps,
        }
    }
}

/// R37 on one gutter: press picks from here (shift extends the draft), move follows the row under the pointer,
/// release asks (or on a PR offers).
#[allow(clippy::too_many_arguments)]
fn drag<S: 'static>(
    s: &mut S,
    lens: Lens<S, DiffViewState>,
    threads: Lens<S, Threads>,
    p: &PageFile,
    a: &RowAddr,
    within: Option<&'static str>,
    d: &mut Drag,
    tx: &mut Tx,
) {
    let file = p.key.as_str();
    match d.phase {
        Phase::Down => {
            let draft = (threads.0)(s).draft.as_ref().and_then(|d| d.span.clone());
            let extend = draft
                .filter(|d| tx.mods().shift && d.hunk == a.hunk && d.side == a.side)
                .map(|d| if (a.index as u32) < d.start { d.end } else { d.start } as usize);
            let from = extend.unwrap_or(a.index);
            let st = (lens.1)(s);
            clear_offers(st);
            let f = st.files.entry(file.to_owned()).or_default();
            f.drag = Some(super::view_state::Drag {
                hunk: a.hunk.clone(),
                side: a.side,
                anchor: from,
            });
            f.dragged = Some(span(&a.hunk, from, a.index, a.side));
        }
        Phase::Move => {
            let [x, y] = d.window_point();
            let file = file.to_owned();
            let pick = move |s: &mut S, picked: Option<Picked>, tx: &mut Tx| {
                let row = picked.as_ref().and_then(|p| addr_at(p, &file));
                let f = (lens.1)(s).files.get_mut(&file);
                let next = f.as_ref().and_then(|f| {
                    let (drag, row) = (f.drag.as_ref()?, row?);
                    let fits = row.hunk == drag.hunk && drag.side.is_none_or(|s| row.side == Some(s));
                    fits.then(|| span(&drag.hunk, drag.anchor, row.index, drag.side))
                });
                match (f, next) {
                    (Some(f), Some(next)) if f.dragged.as_ref() != Some(&next) => f.dragged = Some(next),
                    _ => tx.live_only(),
                }
            };
            match within {
                Some(list) => tx.element_at_in(list, x, y, pick),
                None => tx.element_at(x, y, pick),
            }
        }
        Phase::Up => {
            let f = (lens.1)(s).files.entry(file.to_owned()).or_default();
            let (dragged, _) = (f.dragged.take(), f.drag.take());
            let Some(dragged) = dragged.filter(|_| !d.cancelled()) else {
                return;
            };
            let th = (threads.1)(s);
            if th.review().is_some() {
                // R41: under the last line picked, 40 px right of the pointer. That line's gutter is in this
                // one's column, so the pointer's x here is its x there.
                (lens.1)(s).files.entry(file.to_owned()).or_default().offer = Some(Offer {
                    span: dragged,
                    top: f32::NAN,
                    left: d.x + 40.0,
                });
            } else {
                th.select(dragged, p.section.clone(), false);
            }
        }
    }
}

/// R42: the offer's buttons. Raised, so they draw above the rows after their anchor and take the pointer first;
/// a press on them keeps the selection (old: `preventDefault` on pointerdown).
fn offer_el<S: 'static>(lens: Lens<S, DiffViewState>, threads: Lens<S, Threads>, file: &str, review: bool) -> El {
    let th = t();
    let intents: &[Intent] = if review {
        &[Intent::Ask, Intent::Comment]
    } else {
        &[Intent::Ask]
    };
    let mut out = row()
        .key(format!("{file}/offer"))
        .gap(4.0)
        .raise()
        .keeps_text_selection();
    for &intent in intents {
        let (label, kbd) = match intent {
            Intent::Ask => ("Ask AI", "a"),
            Intent::Comment => ("Comment", "c"),
        };
        let file = file.to_owned();
        let mut b = row()
            .key(format!("offer/{kbd}"))
            .role("button")
            .label(label)
            .h(26.0)
            .items_center()
            .gap(6.0)
            .radius(13.0)
            .border(1.0, th.line)
            .fill(th.surface)
            .pl(10.0)
            .pr(8.0)
            .child(text(label).font(TextStyle::new(12.0, 500.0)).color(th.fg))
            .child(text(kbd).font(TextStyle::new(10.5, 400.0).mono()).color(th.faint))
            .on_press_tx(move |s: &mut S, tx| {
                let offer = take_offer((lens.1)(s), &file);
                if accept((threads.1)(s), offer, review.then_some(intent), tx.mods().shift) {
                    tx.clear_text_selection();
                }
            });
        if intent == Intent::Ask {
            b = b.help("⇧ for a new chat");
        }
        out = out.child(depth(b, Depth::Float));
    }
    out
}

impl DiffViewState {
    pub fn index<'a>(&'a self, host: &'a dyn DiffHost) -> impl RowIndex + 'a {
        Index { state: self, host }
    }

    /// The `Cx` copy a host's `virtual_rows` build their rows with. Rows build at commit time, so the layout reads
    /// they make on a copy are dropped and never resolve: the reads an offer's placement needs (R41) are made
    /// here through the host view's own `cx` first, so the next view run's copy carries their rects, and moving
    /// them runs the view again.
    pub fn rows_cx<S>(&self, cx: &Cx<S>) -> Cx<S> {
        for (file, f) in &self.files {
            let Some(o) = &f.offer else { continue };
            let Some(p) = self.page.iter().find(|p| p.key == *file) else {
                continue;
            };
            if let Some((anchor, row)) = offer_keys(p, &o.span) {
                cx.window_layout(&gutter_key(&anchor));
                cx.window_layout(&row);
            }
            if o.left.is_nan() {
                cx.selection_rects();
            }
        }
        cx.retype()
    }

    /// GAP(D3b-WP3-1): the host's FileDiffs, in page order (`FileDiff::page_file`). Hand overrides whose file
    /// identity changed are dropped here (R4).
    pub fn set_page(&mut self, page: Vec<PageFile>) {
        for p in &page {
            let id = p.identity();
            if let Some(f) = self.files.get_mut(&p.key)
                && f.open_for.is_some_and(|o| o != id)
            {
                (f.open, f.open_for) = (None, None);
            }
        }
        self.page = page;
    }

    /// The old app's document pointerdown: a press outside the offer takes it away, for the router to call on
    /// the presses that land on no control (blank space, code text). The offer's own buttons take theirs.
    pub fn press_beside(&mut self) {
        clear_offers(self);
    }

    /// R44's keys on an open offer (`offer_actions`).
    /// No `Tx` here: R43's text selection clear waits for the next `poll`.
    pub fn offer_key(&mut self, threads: &mut Threads, ev: &KeyEvent) -> bool {
        let m = ev.mods;
        if m.cmd || m.ctrl || m.alt {
            return false;
        }
        let Some(file) = self
            .files
            .iter()
            .find(|(_, f)| f.offer.is_some())
            .map(|(k, _)| k.clone())
        else {
            return false;
        };
        let review = threads.review().is_some();
        let (intent, fresh) = match &ev.key {
            Key::Escape => return clear_offers(self),
            Key::Text(k) if k == "a" => (review.then_some(Intent::Ask), false),
            Key::Text(k) if k == "A" => (review.then_some(Intent::Ask), true),
            Key::Text(k) if k == "c" && review => (Some(Intent::Comment), false),
            _ => return false,
        };
        self.unselect = accept(threads, take_offer(self, &file), intent, fresh);
        self.unselect
    }

    /// The last copy made from diff code (R73): {text as copied, path = the file's new_path}.
    pub fn last_copy(&self) -> Option<&DiffCopy> {
        self.copy.as_ref()
    }

    /// Called by any non-diff copy path in the app (old: every `copy` event resets it).
    pub fn clear_last_copy(&mut self) {
        COPIED.set(None);
        self.copy = None;
    }

    /// `poll`'s part: a copy a hook saw since the last frame becomes `last_copy` (R73), and an offer taken by
    /// key clears the text selection (R43).
    pub(super) fn select_poll(&mut self, tx: &mut Tx) {
        if let Some(copy) = COPIED.take() {
            self.copy = copy;
        }
        if std::mem::take(&mut self.unselect) {
            tx.clear_text_selection();
        }
    }
}

/// R44: an open offer's keys, the page's before ChatsLayer's: a asks (⇧A in a new chat), c comments on a pull request,
/// Escape takes it away. In a field too, as before actions.
pub fn offer_actions() -> [crate::actions::Action; 4] {
    use crate::actions::Action;
    let offered = |s: &crate::AppState| s.diff.files.values().any(|f| f.offer.is_some());
    let on_key = |key: Key, shift: bool| {
        let ev = KeyEvent {
            key,
            mods: rune::Mods {
                shift,
                ..rune::Mods::default()
            },
        };
        move |s: &mut crate::AppState, _: &mut Tx| {
            let crate::AppState { diff, threads, .. } = s;
            diff.offer_key(threads, &ev);
        }
    };
    let action = |id: &str, label: &str, keys: &[&str], key: Key, shift: bool| {
        Action::new(id, label, on_key(key, shift))
            .keys(keys)
            .allow_in_inputs(true)
            .when(offered)
    };
    [
        action(
            "offer.ask",
            "Ask about these lines",
            &["a"],
            Key::Text("a".into()),
            false,
        ),
        action(
            "offer.chat-new",
            "Ask about these lines in a new chat",
            &["shift+a"],
            Key::Text("A".into()),
            true,
        ),
        action(
            "offer.comment",
            "Comment on these lines",
            &["c"],
            Key::Text("c".into()),
            false,
        )
        .when(move |s| offered(s) && s.threads.review().is_some()),
        action("offer.dismiss", "Take the offer away", &["escape"], Key::Escape, false),
    ]
}

#[cfg(test)]
mod tests {
    use super::untab;

    #[test]
    fn untab_maps_expanded_ranges_back() {
        // "\tx" draws as 8 spaces + x
        assert_eq!(untab("\tx", 8..9), "x");
        assert_eq!(untab("\tx", 0..9), "\tx");
        // a partly selected tab copies whole
        assert_eq!(untab("\tx", 3..9), "\tx");
        assert_eq!(untab("ab\tc", 0..9), "ab\tc");
        assert_eq!(untab("ab\tc", 1..2), "b");
        assert_eq!(untab("plain", 1..3), "la");
        assert_eq!(untab("é\tz", 0..2), "é");
    }
}
