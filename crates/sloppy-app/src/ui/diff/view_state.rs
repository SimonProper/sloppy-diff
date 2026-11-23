//! owner: D3b-WP1 — 31 §3, §5: DiffViewState (relocated from mod.rs, 04 §1 rule 3)

use std::collections::HashMap;
use std::time::Instant;

use sloppy_core::types::{Layout, LineSpan, Side};
use sloppy_diff::Gaps;

use super::find::FindState;
use super::folds::Folds;
use super::select::{DiffCopy, PageFile};

/// A component's view into the window state `S`: `(get, get_mut)` (31 §3).
pub type Lens<S, T> = (fn(&S) -> &T, fn(&mut S) -> &mut T);

/// FileDiff key: `anchor ?? file.id`.
pub type FileKey = String;

/// One per window. It holds per-file viewer state, folds, find and the flash timers.
#[derive(Default)]
pub struct DiffViewState {
    /// keyed by FileDiff key (anchor ?? file.id)
    pub files: HashMap<FileKey, FileViewState>,
    /// Bumps on any change that alters some file's row list or row heights (R74).
    /// The host memoises its concatenated rows on (its files version, layout, this).
    pub version: u64,
    /// Unified lines wrap at the column, as split ones always do, where they scroll sideways (the `wrap` pref).
    pub wrap: bool,
    pub folds: Folds,
    pub find: FindState,
    /// row → flash start (D5-triggered)
    pub flashes: HashMap<RowAddr, Instant>,
    /// R73: the last copy made from diff code (`last_copy` / `clear_last_copy`, select.rs)
    pub(super) copy: Option<DiffCopy>,
    /// GAP(D3b-WP3-1), additive (D3b-WP4): the host's FileDiffs in page order, via `set_page` (select.rs)
    pub page: Vec<PageFile>,
    /// R43: `offer_key` took an offer and has no `Tx`; `poll` clears the text selection (select.rs)
    pub(super) unselect: bool,
}

/// Internal row key (what the old DOM put in data-hunk / data-index / data-side). D5 sees `RowRef`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RowAddr {
    pub file: FileKey,
    pub hunk: String,
    pub index: usize,
    pub side: Option<Side>,
}

impl RowAddr {
    /// The key of a line row's code text (R40): `"{file}/code/{hunk}/{index}"`, split `…/{index}/{side}`.
    pub fn code_key(&self) -> String {
        let RowAddr { file, hunk, index, .. } = self;
        match self.side {
            Some(side) => format!("{file}/code/{hunk}/{index}/{}", super::model::side_str(side)),
            None => format!("{file}/code/{hunk}/{index}"),
        }
    }

    /// The inverse of `code_key`; None for any other key (gap rows, notes). Hunk ids hold no `/`.
    pub fn from_code_key(key: &str) -> Option<RowAddr> {
        let at = key.rfind("/code/")?;
        let mut parts = key[at + 6..].split('/');
        let hunk = parts.next().filter(|h| !h.is_empty())?.to_owned();
        let index = parts.next()?.parse().ok()?;
        let side = match parts.next() {
            None => None,
            Some("old") => Some(Side::Old),
            Some("new") => Some(Side::New),
            Some(_) => return None,
        };
        parts.next().is_none().then(|| RowAddr {
            file: key[..at].to_owned(),
            hunk,
            index,
            side,
        })
    }
}

/// Per-file viewer state (31 §5).
#[derive(Default)]
pub struct FileViewState {
    /// local override of the derived default, R4
    pub open: Option<bool>,
    /// GAP(D3b-WP3-1), additive (D3b-WP4): the file identity (`PageFile::identity`) `open` was set under
    pub open_for: Option<u64>,
    pub show_whole: bool,
    pub whole: Option<WholeLoad>,
    pub drag: Option<Drag>,
    pub dragged: Option<LineSpan>,
    /// page coords
    pub offer: Option<Offer>,
    /// virtualised file-level near/far (R26)
    pub near: bool,
    pub measured: Option<(f32, Layout)>,
    /// (hunk, row) forced built
    pub revealing: Option<(String, usize)>,
    // `hscroll` (R24 option B) is left out: option A is chosen (gaps/D3b-WP0.md 2).
    /// R49 peek timer: when the 300 ms `tx.wake_after` is due (Rune has no timer ids, gaps/D3b-WP0.md 3)
    pub peek_timer: Option<Instant>,
}

/// The whole-file load for one file version (R19).
pub struct WholeLoad {
    pub file_version: u64,
    pub gaps: Option<Gaps>,
    pub error: Option<String>,
}

/// A gutter drag in progress (R37).
pub struct Drag {
    pub hunk: String,
    pub side: Option<Side>,
    pub anchor: usize,
}

/// The selection offer popup (R41), page coords.
pub struct Offer {
    pub span: LineSpan,
    pub top: f32,
    pub left: f32,
}

impl DiffViewState {
    /// D5 calls this when `Threads.list`, `drafts` or `adding` change; bumps `version` (R74).
    pub fn threads_changed(&mut self) {
        self.version += 1;
    }
}
