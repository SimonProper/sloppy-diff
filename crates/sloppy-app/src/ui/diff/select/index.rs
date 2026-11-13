//! owner: D3b-WP4 — 31 R35–R45: `DiffViewState::index`'s `RowIndex` over a host's mounted rows

use sloppy_core::types::{Layout, LineSpan, Side};
use sloppy_diff::split_rows;

use super::{DiffHost, Found, PageFile, Rect, RowIndex, RowRef, is_open, locate};
use crate::ui::diff::file_diff::row_key;
use crate::ui::diff::model::RowItem;
use crate::ui::diff::view_state::{DiffViewState, FileKey};

/// `DiffViewState::index`'s `RowIndex`.
pub(super) struct Index<'a> {
    pub(super) state: &'a DiffViewState,
    pub(super) host: &'a dyn DiffHost,
}

impl Index<'_> {
    /// A cell's rect: its row's, halved in split (the cells are equal columns, R13).
    fn cell_rect(&self, f: &Found) -> Option<Rect> {
        let [x, y, w, h] = self.host.rect(&f.row_key())?;
        Some(match f.side {
            None => [x, y, w, h],
            Some(Side::Old) => [x, y, w / 2.0, h],
            Some(Side::New) => [x + w / 2.0, y, w / 2.0, h],
        })
    }

    /// The union of a file's mounted row rects, `column` wide (its card, R24).
    // ponytail: one host lookup per row; fine for the jumps and offers that ask, a cached span if it shows up
    fn card(&self, p: &PageFile) -> Option<Rect> {
        let hunks = p.shown();
        let mut items = vec![RowItem::Header];
        for (h, hunk) in hunks.iter().enumerate() {
            let n = match p.layout {
                Layout::Unified => hunk.lines.len(),
                Layout::Split => split_rows(hunk).len(),
            };
            items.push(RowItem::HunkTop { hunk: h });
            items.extend((0..n).map(|row| RowItem::Line { hunk: h, row }));
        }
        items.extend([RowItem::Unplaced, RowItem::End]);
        let rects = items.iter().filter_map(|i| self.host.rect(&row_key(&p.key, i)));
        let (x, top, bottom) = rects.fold(None, |acc: Option<(f32, f32, f32)>, [x, y, _, h]| {
            Some(acc.map_or((x, y, y + h), |(ax, t, b)| (ax.min(x), t.min(y), b.max(y + h))))
        })?;
        Some([x, top, p.column, bottom - top])
    }

    fn by_path(&self, path: &str) -> Option<&PageFile> {
        self.state.page.iter().find(|p| p.file().new_path == path)
    }
}

impl RowIndex for Index<'_> {
    fn rows(&self, side: Option<Side>) -> Vec<RowRef> {
        let st = self.state;
        let mut out = Vec::new();
        for p in st.page.iter().filter(|p| is_open(st, p)) {
            for hunk in p.shown() {
                let cells: Vec<(usize, Option<Side>)> = match p.layout {
                    Layout::Unified => (0..hunk.lines.len()).map(|i| (i, None)).collect(),
                    Layout::Split => split_rows(hunk)
                        .iter()
                        .flat_map(|r| {
                            [
                                r.left.map(|i| (i, Some(Side::Old))),
                                r.right.map(|i| (i, Some(Side::New))),
                            ]
                        })
                        .flatten()
                        .collect(),
                };
                out.extend(
                    cells
                        .into_iter()
                        .filter(|c| side.is_none() || c.1 == side)
                        .map(|(i, s)| RowRef {
                            hunk: hunk.id.clone(),
                            index: i,
                            side: s,
                            kind: hunk.lines[i].kind,
                            file: p.key.clone(),
                        }),
                );
            }
        }
        out
    }
    fn row(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<RowRef> {
        let f = locate(self.state, hunk, index, side, Side::Old, true)?;
        Some(RowRef {
            hunk: hunk.to_owned(),
            index,
            side: f.side,
            kind: f.kind,
            file: f.page.key.clone(),
        })
    }
    fn row_rect(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<Rect> {
        self.cell_rect(&locate(self.state, hunk, index, side, Side::Old, true)?)
    }
    fn is_split(&self) -> bool {
        let st = self.state;
        st.page
            .iter()
            .any(|p| p.layout == Layout::Split && !p.shown().is_empty() && is_open(st, p))
    }
    fn split_partner(&self, hunk: &str, index: usize, side: Side) -> Option<usize> {
        let st = self.state;
        let p = st
            .page
            .iter()
            .filter(|p| is_open(st, p))
            .find(|p| p.shown().iter().any(|h| h.id == hunk))?;
        if p.layout != Layout::Split {
            return None;
        }
        let rows = split_rows(p.shown().into_iter().find(|h| h.id == hunk)?);
        let r = rows.iter().find(|r| match side {
            Side::Old => r.left == Some(index),
            Side::New => r.right == Some(index),
        })?;
        match side {
            Side::Old => r.right,
            Side::New => r.left,
        }
    }
    fn card_rect(&self, path: &str) -> Option<Rect> {
        self.card(self.by_path(path)?)
    }
    fn card_rect_of(&self, hunk: &str) -> Option<Rect> {
        let st = self.state;
        let p = st
            .page
            .iter()
            .filter(|p| is_open(st, p))
            .find(|p| p.shown().iter().any(|h| h.id == hunk))?;
        self.card(p)
    }
    fn card_header_bottom(&self, path: &str) -> Option<f32> {
        let p = self.by_path(path)?;
        // stuck: the host's overlay (keyed "sticky", R30) shows the file whose rows run under it
        let card = self.card(p);
        if let (Some(s), Some(c)) = (self.host.rect("sticky"), card) {
            let line = s[1] + s[3];
            if c[1] < line && c[1] + c[3] > line {
                return Some(line);
            }
        }
        let h = self.host.rect(&row_key(&p.key, &RowItem::Header))?;
        Some(h[1] + h[3])
    }
    fn selected_span(&self, within: Option<&FileKey>) -> Option<(LineSpan, Rect)> {
        // the offer stands for the selection: it is set exactly while a selection in line rows is up (R39, R45)
        let st = self.state;
        st.page
            .iter()
            .filter(|p| within.is_none_or(|w| *w == p.key))
            .find_map(|p| {
                let offer = st.files.get(&p.key)?.offer.as_ref()?;
                let s = &offer.span;
                let rect = |i: u32| self.row_rect(&s.hunk, i as usize, s.side);
                let rect = match (rect(s.start), rect(s.end)) {
                    (Some(a), Some(b)) => [a[0], a[1], a[2].max(b[2]), b[1] + b[3] - a[1]],
                    (a, b) => a.or(b).unwrap_or_default(),
                };
                Some((s.clone(), rect))
            })
    }
}
