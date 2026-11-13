//! owner: D3b-WP6 — 31 R53–R59: occurrences, FindState (04 §10 G4)

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use rune::{TextEdit, Tx};
use sloppy_core::types::DiffFile;

use super::model;
use super::select::Align;
use super::view_state::{DiffViewState, FileKey};

/// The in-app find store (`DiffViewState.find`).
#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub query: String,
    pub matches: Vec<Match>,
    pub at: Option<usize>,
    /// The host bumps it whenever its list of FileDiffs changes (R55).
    pub sources_version: u64,
    /// Unused: the field's focus is its edit's `focused` (Rune focuses a field whose edit says so).
    pub focus_field: bool,
    /// GAP(D3b-WP6-1): the page's FileDiffs in page order, handed over by `set_sources`.
    sources: Vec<FindSource>,
    /// the field's model; `query` follows its text
    pub(super) edit: TextEdit,
}

/// One FileDiff's searchable content, in page order (`FileDiff::find_source`).
#[derive(Clone)]
pub struct FindSource {
    pub file: FileKey,
    pub files: Arc<Vec<DiffFile>>,
    pub index: usize,
    /// hunk ids after `only`
    pub only: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub file: FileKey,
    pub hunk: String,
    pub index: usize,
    pub nth: usize,
}

impl FindState {
    /// GAP(D3b-WP6-1): the host hands its FileDiffs' `find_source()` in page order whenever that list changes
    /// (new files, a layout or view switch); this bumps `sources_version` (R55). It searches again without
    /// scrolling, so nothing moves under the reader when the files reload.
    pub fn set_sources(&mut self, sources: Vec<FindSource>) {
        self.sources = sources;
        self.sources_version += 1;
        self.search();
        self.at = (!self.matches.is_empty()).then_some(0);
    }

    /// R55 steps 1–2.
    fn search(&mut self) {
        self.matches = match self.open && !self.query.is_empty() {
            true => search(&self.sources, &self.query),
            false => Vec::new(),
        };
        self.at = None;
    }
}

/// Where `query` is in `text`, as byte offsets (R53): caseless unless the query has capitals, never
/// overlapping. Chars compare by the first char of their lowercase, so offsets stay in `text`.
pub fn occurrences(text: &str, query: &str) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let fold = query == query.to_lowercase();
    let low = |c: char| if fold { c.to_lowercase().next().unwrap_or(c) } else { c };
    let q: Vec<char> = query.chars().map(low).collect();
    let cs: Vec<(usize, char)> = text.char_indices().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + q.len() <= cs.len() {
        if q.iter().enumerate().all(|(k, c)| low(cs[i + k].1) == *c) {
            out.push(cs[i].0);
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// R54: one match per occurrence, by source (page order), shown hunk, then line. Gap lines aren't searched.
pub fn search(sources: &[FindSource], query: &str) -> Vec<Match> {
    let mut out = Vec::new();
    for src in sources {
        for hunk in model::shown_hunks(&src.files[src.index], src.only.as_deref()) {
            for (index, line) in hunk.lines.iter().enumerate() {
                out.extend((0..occurrences(&line.text, query).len()).map(|nth| Match {
                    file: src.file.clone(),
                    hunk: hunk.id.clone(),
                    index,
                    nth,
                }));
            }
        }
    }
    out
}

/// R55: the query or `open` changed: search again and go to the first match.
pub(super) fn refresh(st: &mut DiffViewState, tx: &mut Tx) {
    st.find.search();
    // ponytail: R55 starts at the first match in a file reaching below the window top; with no file rects
    // here (find_key gets no DiffHost) it starts at the page's first match. D3b-WP4's card rects fix it.
    go(st, 0, tx);
}

/// R56 `go(i)`: the current match; its line is revealed and scrolled to the vertical centre.
pub(super) fn go(st: &mut DiffViewState, i: usize, tx: &mut Tx) {
    st.find.at = (!st.find.matches.is_empty()).then_some(i);
    let Some(m) = st.find.at.and_then(|i| st.find.matches.get(i)).cloned() else {
        return;
    };
    if let Some(row) = now(st.reveal_line(&m.hunk, m.index)) {
        st.scroll_row(tx, &row.hunk, row.index, row.side, Align::Center);
    }
}

/// R56 `step(by)`, wrapping; with no current match it counts from −1.
pub fn step(st: &mut DiffViewState, by: isize, tx: &mut Tx) {
    let len = st.find.matches.len() as isize;
    if len == 0 {
        return;
    }
    let at = st.find.at.map_or(-1, |a| a as isize);
    go(st, (at + by + len).rem_euclid(len) as usize, tx);
}

/// R56 close: the query is kept.
pub(super) fn close(st: &mut DiffViewState) {
    st.find.open = false;
    st.find.search();
}

/// `reveal_line` is async but never awaits (file_diff.rs), so a handler runs it to completion here.
fn now<T>(f: impl Future<Output = Option<T>>) -> Option<T> {
    match pin!(f).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => None,
    }
}
