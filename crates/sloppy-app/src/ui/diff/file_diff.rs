//! owner: D3b-WP3 — 31 R4–R11, R17–R34, R50–R52: FileDiff
//! The container around `rows.rs`: the header (R6), open state and keep-header (R4, R5), whole-file loading
//! (R17–R20), the pinned card frame (R24 A, R32), D7's review slots (R51), and the page-level `DiffViewState`
//! entry points (scroll, reveal, flash, poll). Hosts own the virtual list, `on_visible_rows` and the overlay
//! slot (31 §12.12, 10 §6.15): they key rows with `row_key` and call `DiffViewState::poll` every frame.
#![allow(clippy::type_complexity)] // the 31 §3 `Rc<dyn Fn(&mut S, ..)>` callback shapes (gaps/D3b-WP0.md 4)

use std::any::Any;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rune::{Cx, El, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::{
    DiffFile, FileStatus, GuideNote, Hunk, Layout, LineKind, LineSpan, ReviewThread, Side, StepChip, lines_of,
};
use sloppy_diff::path::display_path;
use sloppy_diff::{SplitRow, split_rows};

use super::find::FindSource;
use super::model::{self, RowItem};
use super::rows::{Chats, Find, Hooks, Rows};
use super::select::{Align, PageFile, RowRef, is_open, locate, on_side};
use super::view_state::{DiffViewState, FileKey, FileViewState, Lens, RowAddr, WholeLoad};
use crate::AppState;
use crate::ui::chats::Threads;
use crate::ui::chats::rows::span;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{
    Depth, Icon, Look, Radius, Size, Variant, alpha, button, change_bar, icon, motion, path_text, path_text_split,
    status_badge, step_chip, t, ty,
};

mod body;
mod header;

mod state;

/// How often `poll` wakes while a whole-file read or a flash (R34) runs.
const FRAME: Duration = Duration::from_millis(16);
/// Page header 92 + view bar 44: where the hosts' viewports start (R31 targets are from the window top).
const VIEWPORT_TOP: f32 = 136.0;
/// R32: the floating card's canvas band above its header.
const BAND: f32 = 16.0;
/// R23: the Narrow cap, the column when the host gives none.
const COLUMN: f32 = 960.0;

// GAP(D3b-WP3-2): FileDiff has no Bridge, so a whole-file read (R19) lands in this mailbox and
// `DiffViewState::poll` copies it into `FileViewState.whole`. Keyed by (files_version, file.id): a files
// version names one payload, so windows showing it share the read. `None` = still reading.
static LOADS: Mutex<Vec<(u64, String, Option<WholeLoad>)>> = Mutex::new(Vec::new());
// ponytail: past 32 reads the oldest finished one is dropped; toggling that file again reads it again
const KEEP_LOADS: usize = 32;

fn loads() -> MutexGuard<'static, Vec<(u64, String, Option<WholeLoad>)>> {
    LOADS.lock().unwrap_or_else(|e| e.into_inner())
}

fn copy(w: &WholeLoad) -> WholeLoad {
    WholeLoad {
        file_version: w.file_version,
        gaps: w.gaps.clone(),
        error: w.error.clone(),
    }
}

/// What a whole-file read needs (R19): `source` plus the file it reads for.
struct Source {
    repo: String,
    rev: String,
    files: Arc<Vec<DiffFile>>,
    index: usize,
    version: u64,
}

/// R19: fills `f.whole` from a finished read of this file version, or starts one for `poll` to deliver.
fn request(f: &mut FileViewState, src: &Source) {
    if f.whole.as_ref().is_some_and(|w| w.file_version == src.version) {
        return;
    }
    let id = src.files[src.index].id.clone();
    let mut all = loads();
    match all.iter().find(|l| l.0 == src.version && l.1 == id) {
        Some((_, _, Some(w))) => f.whole = Some(copy(w)),
        Some((_, _, None)) => {}
        None => {
            if all.len() >= KEEP_LOADS
                && let Some(old) = all.iter().position(|l| l.2.is_some())
            {
                all.remove(old);
            }
            all.push((src.version, id, None));
            let (repo, rev, files, index, version) = (
                src.repo.clone(),
                src.rev.clone(),
                src.files.clone(),
                src.index,
                src.version,
            );
            sloppy_core::spawn(async move {
                let file = &files[index];
                let w = match sloppy_diff::get_whole_file(&repo, &rev, &file.new_path).await {
                    Ok(whole) => WholeLoad {
                        file_version: version,
                        gaps: sloppy_diff::gaps_of(&file.hunks, &whole),
                        error: None,
                    },
                    Err(e) => WholeLoad {
                        file_version: version,
                        gaps: None,
                        error: Some(e.to_string()),
                    },
                };
                if let Some(slot) = loads().iter_mut().find(|l| l.0 == version && l.1 == file.id) {
                    slot.2 = Some(w);
                }
            });
        }
    }
}

/// D7's views take `&AppState` (GAP(D3b-WP3-5)): they show only when this FileDiff lives in the app state.
fn as_app<S: 'static>(s: &S) -> Option<&AppState> {
    (s as &dyn Any).downcast_ref()
}

pub(super) fn row_key(file: &str, item: &RowItem) -> String {
    format!("{file}/{item:?}")
}

/// Opens or closes a file by hand: the override holds until its identity changes (R4).
fn set_open(st: &mut DiffViewState, key: &str, open: bool, identity: u64) {
    let f = st.files.entry(key.to_owned()).or_default();
    (f.open, f.open_for) = (Some(open), Some(identity));
    st.version += 1;
}

/// R5: the header stays where it shows. Stuck, the file folds to its header row, which comes back to the top.
fn keep_header(tx: &mut Tx, header: &str, overlay: bool) {
    tx.instant();
    if overlay {
        tx.scroll_into_view(header);
    } else {
        tx.keep_on_screen(header);
    }
}

/// R20: the line row to hold when the whole file folds back while stuck: the row under the header, or after a
/// gap the first row of the hunk that follows (the last row past them all). `heads` are each hunk's first row.
fn fold_anchor(picked: &str, heads: &[String], last: &str) -> Option<String> {
    if RowAddr::from_code_key(picked).is_some() {
        return Some(picked.to_owned());
    }
    let (_, gap) = picked.rsplit_once("/gapcode/")?;
    match gap.split('/').next()? {
        "after" => Some(last.to_owned()),
        h => heads.get(h.parse::<usize>().ok()?).cloned(),
    }
}

/// One file's diff, as a card (`build`) or as rows in a host's virtual list (`rows` / `build_row`).
/// Props are set by the builder methods; the row renderer (rows.rs) reads them.
pub struct FileDiff<S> {
    pub(super) files: Arc<Vec<DiffFile>>,
    pub(super) index: usize,
    pub(super) files_version: u64,
    pub(super) state: Lens<S, DiffViewState>,
    pub(super) only: Option<Vec<String>>,
    pub(super) also: Vec<StepChip>,
    pub(super) reviewed: Option<(bool, Rc<dyn Fn(&mut S, bool)>)>,
    pub(super) notes: Vec<GuideNote>,
    pub(super) anchor: Option<String>,
    pub(super) href: Option<String>,
    pub(super) sticky: bool,
    pub(super) in_section: bool,
    pub(super) floating: bool,
    pub(super) expanded: bool,
    pub(super) layout: Layout,
    pub(super) virtualize: bool,
    pub(super) threads: Option<Lens<S, Threads>>,
    pub(super) section: Option<String>,
    pub(super) remember: Option<String>,
    pub(super) review: Option<Arc<[ReviewThread]>>,
    /// (repo, rev)
    pub(super) source: Option<(String, String)>,
    pub(super) rows_in: Option<&'static str>,
    column: f32,
}

impl<S: 'static> FileDiff<S> {
    /// Contracts §3.1 file identity: the host's `DiffPayload.files` + index + `files_version` (caches key on (files_version, file.id)).
    pub fn new(files: Arc<Vec<DiffFile>>, index: usize, files_version: u64, state: Lens<S, DiffViewState>) -> Self {
        Self {
            files,
            index,
            files_version,
            state,
            only: None,
            also: Vec::new(),
            reviewed: None,
            notes: Vec::new(),
            anchor: None,
            href: None,
            sticky: true,
            in_section: false,
            floating: false,
            expanded: false,
            layout: Layout::Unified,
            virtualize: false,
            threads: None,
            section: None,
            remember: None,
            review: None,
            source: None,
            rows_in: None,
            column: COLUMN,
        }
    }
    /// guide sections, map
    pub fn only(mut self, hunk_ids: Vec<String>) -> Self {
        self.only = Some(hunk_ids);
        self
    }
    /// contracts StepChip (D2 step_chip props)
    pub fn also(mut self, steps: Vec<StepChip>) -> Self {
        self.also = steps;
        self
    }
    /// checkbox shows only when set
    pub fn reviewed(mut self, reviewed: bool, on: Rc<dyn Fn(&mut S, bool)>) -> Self {
        self.reviewed = Some((reviewed, on));
        self
    }
    pub fn notes(mut self, notes: Vec<GuideNote>) -> Self {
        self.notes = notes;
        self
    }
    /// default file.id
    pub fn anchor(mut self, id: String) -> Self {
        self.anchor = Some(id);
        self
    }
    /// in-app link (D1 router), "View file"
    pub fn href(mut self, target: String) -> Self {
        self.href = Some(target);
        self
    }
    /// default true
    pub fn sticky(mut self, on: bool) -> Self {
        self.sticky = on;
        self
    }
    /// default false
    pub fn in_section(mut self, on: bool) -> Self {
        self.in_section = on;
        self
    }
    /// default false
    pub fn floating(mut self, on: bool) -> Self {
        self.floating = on;
        self
    }
    /// default false
    pub fn expanded(mut self, on: bool) -> Self {
        self.expanded = on;
        self
    }
    /// default Unified
    pub fn layout(mut self, l: Layout) -> Self {
        self.layout = l;
        self
    }
    /// default false
    pub fn virtualize(mut self, on: bool) -> Self {
        self.virtualize = on;
        self
    }
    /// D5; chat features off when absent
    pub fn threads(mut self, t: Lens<S, Threads>) -> Self {
        self.threads = Some(t);
        self
    }
    /// guide section id, chat context
    pub fn section(mut self, id: String) -> Self {
        self.section = Some(id);
        self
    }
    /// fold persistence scope
    pub fn remember(mut self, scope: String) -> Self {
        self.remember = Some(scope);
        self
    }
    /// D7
    pub fn review(mut self, threads: Arc<[ReviewThread]>) -> Self {
        self.review = Some(threads);
        self
    }
    /// enables whole-file
    pub fn source(mut self, repo: String, rev: String) -> Self {
        self.source = Some((repo, rev));
        self
    }
    /// The key of the host's row list: a gutter drag (R37) finds the row under the pointer inside it, past the
    /// full-window layers drawn over the page (`chat-layer`). Unset: anywhere in the window.
    pub fn rows_in(mut self, list: &'static str) -> Self {
        self.rows_in = Some(list);
        self
    }
    /// GAP(D3b-WP3-4): the page column width (D1-R133, `DiffHost::column().1`) R24 pins the chrome to; 960 unset.
    pub fn column(mut self, width: f32) -> Self {
        self.column = width;
        self
    }

    /// `anchor ?? file.id`: the key of this file in `DiffViewState.files`.
    pub(super) fn key(&self) -> FileKey {
        self.anchor.clone().unwrap_or_else(|| self.files[self.index].id.clone())
    }

    /// The host's virtual-row key for one of this file's rows (D3b-R27 `"{file_key}/{item}"`); `build_row` keys
    /// its El the same, and `scroll_row` / `scroll_to_file` reveal rows by it.
    pub fn row_key(&self, item: &RowItem) -> String {
        row_key(&self.key(), item)
    }

    fn file(&self) -> &DiffFile {
        &self.files[self.index]
    }

    fn shown(&self) -> Vec<&Hunk> {
        model::shown_hunks(self.file(), self.only.as_deref())
    }

    fn is_reviewed(&self) -> bool {
        self.reviewed.as_ref().is_some_and(|r| r.0)
    }

    /// This FileDiff as its page lists it (`DiffViewState::set_page`, GAP(D3b-WP3-1)): hosts hand the page's
    /// list in page order whenever it changes (where they bump `find.sources_version`, and on layout changes).
    pub fn page_file(&self) -> PageFile {
        let jump = if self.in_section {
            200.0
        } else if self.floating {
            172.0
        } else {
            156.0
        };
        PageFile {
            key: self.key(),
            files: self.files.clone(),
            index: self.index,
            files_version: self.files_version,
            only: self.only.clone(),
            layout: self.layout,
            jump,
            column: self.column,
            section: self.section.clone(),
            reviewed: self.is_reviewed(),
            remember: self.remember.clone(),
            expanded: self.expanded,
        }
    }

    /// R4: the override while its identity holds, else `!reviewed && (stored ?? starts_open)`.
    fn is_open(&self, s: &S) -> bool {
        is_open((self.state.0)(s), &self.page_file())
    }

    /// R17.
    fn can_whole(&self) -> bool {
        let f = self.file();
        self.source.is_some()
            && self.only.is_none()
            && !f.binary
            && !f.hunks.is_empty()
            && f.status != FileStatus::Added
    }

    /// R19 `whole_here`: the load for this file version while the toggle is on.
    fn whole<'a>(&self, s: &'a S) -> Option<&'a WholeLoad> {
        let f = (self.state.0)(s).files.get(&self.key())?;
        f.whole
            .as_ref()
            .filter(|w| f.show_whole && self.can_whole() && w.file_version == self.files_version)
    }

    /// D7's placement of the review threads over the shown hunks (R51).
    fn placed(&self, hunks: &[&Hunk]) -> sloppy_gh::Placed {
        let Some(review) = self.review.as_ref().filter(|r| !r.is_empty()) else {
            return Default::default();
        };
        let shown: Vec<Hunk> = hunks.iter().map(|h| (*h).clone()).collect();
        sloppy_gh::place_threads(self.file(), &shown, review, self.layout)
    }

    /// Flattened rows for a host's single virtual list (files page, guide).
    pub fn rows(&self, s: &S) -> Vec<RowItem> {
        let hunks = self.shown();
        let unplaced = self.only.is_none() && !self.placed(&hunks).unplaced.is_empty();
        model::flatten(
            self.file(),
            &hunks,
            self.layout,
            self.is_open(s),
            self.whole(s),
            &self.notes,
            unplaced,
            self.floating,
        )
    }
    /// px before measured
    pub fn estimate(&self, s: &S, item: &RowItem) -> f32 {
        let band = if *item == RowItem::Header && self.floating {
            BAND
        } else {
            0.0
        };
        band + model::item_estimate(item, self.whole(s).is_some_and(|w| w.gaps.is_some()))
    }
    pub fn build_row(&self, s: &S, cx: &mut Cx<S>, item: &RowItem) -> El {
        let body = self.body(s, cx, std::slice::from_ref(item)).pop().unwrap_or_else(el);
        self.place(s, cx, item, body)
    }
    /// Everything in one El, for small non-virtual hosts (map side panel, theme page).
    pub fn build(&self, s: &S, cx: &mut Cx<S>) -> El {
        let items = self.rows(s);
        let bodies = self.body(s, cx, &items);
        let mut card = col().key(self.key()).w(self.column);
        for (item, body) in items.iter().zip(bodies) {
            card = card.child(self.place(s, cx, item, body));
        }
        if self.floating {
            card
        } else {
            depth(card, Depth::Card).clip_rounded(t().radius(Radius::Xxl))
        }
    }
    /// R22 widths: the largest unified hunk or gap width in this file (column width in split, and when lines wrap).
    pub fn content_width(&self, s: &S, ch: f32) -> f32 {
        if self.layout == Layout::Split || (self.state.0)(s).wrap {
            return self.column;
        }
        let loads = loads();
        let gaps = loads
            .iter()
            .find(|l| l.0 == self.files_version && l.1 == self.file().id)
            .and_then(|l| l.2.as_ref()?.gaps.as_ref());
        model::content_width(&self.shown(), gaps, ch)
    }
    /// The R30 sticky inset for this file: 136 | 152 | 184.
    pub fn sticky_inset(&self) -> f32 {
        if self.in_section {
            184.0
        } else if self.floating {
            152.0
        } else {
            136.0
        }
    }
    /// Its find source (hunks after `only`), in page order as the host lists it.
    pub fn find_source(&self) -> FindSource {
        FindSource {
            file: self.key(),
            files: self.files.clone(),
            index: self.index,
            only: self.only.clone(),
        }
    }

    /// R20: the code key of each shown hunk's first line row, and of the last hunk's last row.
    fn fold_rows(&self) -> (Vec<String>, String) {
        let key = self.key();
        let cell = |hunk: &Hunk, last: bool| {
            let (index, side) = match self.layout {
                Layout::Unified => (if last { hunk.lines.len().saturating_sub(1) } else { 0 }, None),
                Layout::Split => {
                    let rows = split_rows(hunk);
                    let r = if last { rows.last() } else { rows.first() };
                    let new = r.and_then(|r| r.right).map(|i| (i, Some(Side::New)));
                    new.or_else(|| r.and_then(|r| r.left).map(|i| (i, Some(Side::Old))))
                        .unwrap_or((0, None))
                }
            };
            RowAddr {
                file: key.clone(),
                hunk: hunk.id.clone(),
                index,
                side,
            }
            .code_key()
        };
        let hunks = self.shown();
        let heads = hunks.iter().map(|h| cell(h, false)).collect();
        (heads, hunks.last().map(|h| cell(h, true)).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::fold_anchor;

    #[test]
    fn fold_anchor_holds_rows_and_skips_gaps() {
        let heads = ["f/code/h1/0".to_owned(), "f/code/h2/0/new".to_owned()];
        assert_eq!(fold_anchor("f/code/h1/3", &heads, "L").as_deref(), Some("f/code/h1/3"));
        assert_eq!(
            fold_anchor("f/gapcode/1/4/old", &heads, "L").as_deref(),
            Some("f/code/h2/0/new")
        );
        assert_eq!(fold_anchor("f/gapcode/after/0", &heads, "L").as_deref(), Some("L"));
        assert_eq!(fold_anchor("f/gapcode/9/0", &heads, "L"), None);
        assert_eq!(fold_anchor("f/Header", &heads, "L"), None);
    }
}
