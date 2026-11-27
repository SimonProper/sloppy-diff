//! owner: D1-WP9 — 10 §6.15 R131–R138: the files-page host
//! One `virtual_rows` list of every file's `FileDiff::rows` in a scroll viewport (R131, R132), the
//! overlay sticky header (placed per scroll frame by `sticky::Pins`) and the scroll spy from `on_visible_rows`
//! plus the header rows' `on_layout_tx` (R134, R135, SP-ROWS R11), jumps (R136) and D3b's `DiffHost` (R137).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, GrowthSpec, Live, ScrollPos, ScrollSpec, Tx, WheelEvent, col, el};
use sloppy_core::types::{CommitInfo, DiffFile, Layout, ReviewThread};

use super::pickers::commit_card::commit_card;
use super::scroll_spy::virtual_top;
use super::sidebar::char_px;
use super::sticky::Pins;
use crate::AppState;
use crate::ui::diff::model::ROW;
use crate::ui::diff::select::{CopySource, PageFile, copy_hook};
use crate::ui::diff::{DiffHost, FileDiff, FileKey, FindSource, Rect, RowItem};

/// The viewport's key (R132).
pub const VIEWPORT: &str = "files-viewport";
const LIST: &str = "files-rows";
/// Page header 92 + toolbar band 44: the viewport's window top (R134).
const VIEWPORT_TOP: f32 = 136.0;
/// The files page's sticky line, `FileDiff::sticky_inset` for `floating` (D3b-R30), window coords.
const STICKY: f32 = 152.0;
/// D3b-R32: the floating band at the top of each header row (SP-ROWS: it replaces the 16 px Spacer).
const BAND: f32 = 16.0;
/// R136 / D3b-R31 `floating`: where a jumped-to file's first row lands, window coords.
const JUMP: f32 = 172.0;
/// The list's side padding (R131), the 16 that `avail` leaves out (R133).
const PAD: f32 = crate::ui::visual::space::EDGE;
/// D3b-R33 wants the sticky header's bottom / 40 px; Rune takes one margin (gaps/D3b-WP3.md 7), so the top one:
/// the canvas band and the file header.
const MARGIN: f32 = 16.0 + crate::ui::diff::model::HEADER;

/// The files page's one virtual list (D1-R131..R138). Rebuilt when `files_version` or `layout` changes.
pub struct FilesHost {
    /// The view's memo of the row list (R131 `memo`): a view can't write state, so it keeps the list here.
    memo: RefCell<Option<Rc<Built>>>,
    /// The list the handlers last adopted from `memo` (`DiffHost::files` borrows from it).
    built: Rc<Built>,
    /// the list's visible row range (`on_visible_rows`)
    visible: Range<usize>,
    /// window top of each mounted header row, by file index (SP-ROWS R11)
    header_y: HashMap<usize, f32>,
    /// `DiffHost::rect`: each built row's index and drawn rect (NaN until drawn), by row key. Rune writes the
    /// rects (`drawn_rect_into`) with no handler, so a scroll runs none per row; the view adds rows as it builds them.
    rects: RefCell<HashMap<String, (usize, Live<Rect>)>>,
    /// D3b-R30 overlay owner
    top_file: Option<usize>,
    /// the last file whose header row has passed the sticky line: it and its neighbours get a header copy
    above: Option<usize>,
    pins: Pins,
    /// scroll offset of the viewport
    viewport: Live<[f32; 2]>,
    /// `[max vertical offset, viewport height]`, for the spy's at-end rule (R125)
    extent: Live<[f32; 2]>,
    /// `jump_later`'s file id
    pending: Option<String>,
    /// requests so far: each one's marker gets a fresh key
    jumps: u64,
}

impl Default for FilesHost {
    fn default() -> Self {
        FilesHost {
            memo: RefCell::new(None),
            built: Rc::new(Built::default()),
            visible: 0..0,
            header_y: HashMap::new(),
            rects: RefCell::default(),
            top_file: None,
            above: None,
            pins: Pins::default(),
            viewport: Live::new([0.0, 0.0]),
            extent: Live::new([0.0, 0.0]),
            pending: None,
            jumps: 0,
        }
    }
}

pub enum HostRow {
    CommitCard,
    Spacer,
    File { file: usize, item: RowItem },
    NoChanges,
}

/// What the page gives the host each build: the payload and R131's FileDiff props.
pub struct FilesProps {
    pub files: Arc<Vec<DiffFile>>,
    pub files_version: u64,
    /// the shown layout (D3b-R25 fallback applied)
    pub layout: Layout,
    /// R133 `(margin_left, width)` inside the viewport less its 8 + 8 padding:
    /// `middle_column(column_cap(layout, width, false))`
    pub column: (f32, f32),
    /// the single commit shown (the CommitCard row)
    pub commit: Option<CommitInfo>,
    /// the "No changes" block (§7.6) for a diff without files
    pub no_changes: Option<El>,
    /// `threads(asking)`
    pub asking: bool,
    /// `review(pr.threads)`
    pub review: Option<Arc<[ReviewThread]>>,
    /// `remember(data.repo)`
    pub repo: String,
    /// `source(data.repo, rev)` when there is a selection (`range.to`, "" for the working tree)
    pub rev: Option<String>,
}

/// One build of the row list, for one (files_version, layout, `DiffViewState.version`, column).
#[derive(Default)]
struct Built {
    hash: u64,
    files_version: u64,
    layout: Layout,
    rows: Vec<HostRow>,
    keys: Vec<String>,
    /// each file's row range in `rows`, page order; the header row first
    file_rows: Vec<Range<usize>>,
    /// file ids in page order: the FileDiff keys and the spy's ids
    files: Vec<FileKey>,
    /// D3b-R24, once per build, never from the mounted rows
    content_width: f32,
    column: (f32, f32),
    /// D3b-R55: what find searches, page order
    sources: Vec<FindSource>,
    /// D3b-WP4: `DiffViewState.page`, and the list's copy sources (D3b-R38, R73)
    page: Vec<PageFile>,
    copies: Vec<CopySource>,
}

fn file_diff(p: &FilesProps, index: usize) -> FileDiff<AppState> {
    let mut f = FileDiff::new(
        p.files.clone(),
        index,
        p.files_version,
        (|s: &AppState| &s.diff, |s: &mut AppState| &mut s.diff),
    )
    .layout(p.layout)
    .virtualize(true)
    .floating(true)
    .column(p.column.1)
    .remember(p.repo.clone())
    .rows_in(LIST);
    if p.asking {
        f = f.threads((|s: &AppState| &s.threads, |s: &mut AppState| &mut s.threads));
    }
    if let Some(review) = &p.review {
        f = f.review(review.clone());
    }
    if let Some(rev) = &p.rev {
        f = f.source(p.repo.clone(), rev.clone());
    }
    f
}

impl Built {
    fn new(s: &AppState, p: &FilesProps, hash: u64) -> Built {
        let mut b = Built {
            hash,
            files_version: p.files_version,
            layout: p.layout,
            content_width: p.column.1,
            column: p.column,
            ..Built::default()
        };
        if p.commit.is_some() {
            b.rows.push(HostRow::CommitCard);
            b.keys.push("commit-card".into());
        }
        let ch = char_px();
        for (index, file) in p.files.iter().enumerate() {
            let fd = file_diff(p, index);
            let start = b.rows.len();
            for item in fd.rows(s) {
                b.keys.push(fd.row_key(&item));
                b.rows.push(HostRow::File { file: index, item });
            }
            b.file_rows.push(start..b.rows.len());
            b.page.push(fd.page_file());
            b.copies.push(fd.copy_source(s));
            b.files.push(file.id.clone());
            b.sources.push(fd.find_source());
            b.content_width = b.content_width.max(fd.content_width(s, ch));
        }
        if p.files.is_empty() {
            b.rows.push(HostRow::NoChanges);
            b.keys.push("no-changes".into());
        }
        b
    }
}

/// The view's row list, built again only when something it depends on changed.
fn built(s: &AppState, p: &FilesProps) -> Rc<Built> {
    let mut h = DefaultHasher::new();
    (
        p.files_version,
        p.layout,
        s.diff.version,
        p.column.0.to_bits(),
        p.column.1.to_bits(),
        p.commit.is_some(),
        p.asking,
        p.review.as_ref().map(|r| (r.as_ptr() as usize, r.len())),
    )
        .hash(&mut h);
    let hash = h.finish();
    let memo = &s.page.files.memo;
    if let Some(b) = memo.borrow().as_ref().filter(|b| b.hash == hash) {
        return b.clone();
    }
    let b = Rc::new(Built::new(s, p, hash));
    *memo.borrow_mut() = Some(b.clone());
    b
}

/// Handlers adopt the view's latest list. True when that changed what the view reads (find sources, spy ids).
fn adopt(s: &mut AppState) -> bool {
    let h = &mut s.page.files;
    let Some(b) = h.memo.borrow().clone().filter(|b| !Rc::ptr_eq(b, &h.built)) else {
        return false;
    };
    let sources = (b.files_version, b.layout) != (h.built.files_version, h.built.layout);
    if b.files_version != h.built.files_version {
        h.header_y.clear();
        (h.top_file, h.above) = (None, None);
    }
    // rows the new list doesn't have at that index anymore
    h.rects.get_mut().retain(|k, (i, _)| b.keys.get(*i) == Some(k));
    h.built = b.clone();
    s.diff.set_page(b.page.clone());
    if sources {
        // R137 / D3b-R55: the page's list of FileDiffs changed (set_sources bumps sources_version)
        s.diff.find.set_sources(b.sources.clone());
    }
    if s.page.reading.ids() != b.files.as_slice() {
        s.page.reading.set_ids(b.files.clone());
    }
    true
}

/// R134: the top file (the R135 overlay owner) and the scroll spy (R125), from the header rows' window tops.
/// True when the view must run again.
fn recompute(s: &mut AppState) -> bool {
    let mut adopted = adopt(s);
    // the page clears the spy's ids off the Files view (D1-R125)
    if s.page.reading.ids().len() != s.page.files.built.files.len() {
        s.page.reading.set_ids(s.page.files.built.files.clone());
        adopted = true;
    }
    let h = &mut s.page.files;
    let b = h.built.clone();
    let tops: Vec<f32> = b
        .file_rows
        .iter()
        .enumerate()
        .map(|(f, r)| virtual_top(r.start, h.visible.clone(), || *h.header_y.get(&f).unwrap_or(&f32::NAN)))
        .collect();
    // The last file whose bar has passed the line owns it while it is open and its card's end is below the
    // viewport's top (pushed up by it on the way out, as `sticky::Pins` draws it).
    let above = tops.iter().rposition(|&t| t + BAND < STICKY);
    let end = |f: usize| {
        let i = b.file_rows[f].end - 1;
        let r = h.rects.borrow().get(&b.keys[i]).map_or([f32::NAN; 4], |(_, r)| r.get());
        virtual_top(i, h.visible.clone(), || r[1] + r[3])
    };
    let top = above.filter(|&f| b.file_rows[f].len() > 1 && (end(f) > VIEWPORT_TOP || end(f).is_nan()));
    let changed = (top, above) != (h.top_file, h.above);
    (h.top_file, h.above) = (top, above);
    let [max, height] = h.extent.get();
    let at_end = (h.viewport.get()[1] >= max - 2.0).then_some(VIEWPORT_TOP + height);
    let spy = s.page.reading.update(&tops, at_end, s.page.jumped.as_deref());
    adopted || changed || spy
}

/// A header row's `on_layout_tx`: its top for the overlay and the spy.
fn report(s: &mut AppState, file: usize, r: Rect, tx: &mut Tx) {
    s.page.files.header_y.insert(file, r[1]);
    if !recompute(s) {
        tx.live_only();
    }
}

/// The `Live` a row's drawn rect goes into, for `DiffHost::rect`; the same one each time the row mounts.
fn rect_live(s: &AppState, key: &str, i: usize) -> Live<Rect> {
    let mut rects = s.page.files.rects.borrow_mut();
    let (at, live) = rects
        .entry(key.to_owned())
        .or_insert_with(|| (i, Live::new([f32::NAN; 4])));
    *at = i;
    live.clone()
}

fn build_row(s: &AppState, cx: &mut Cx<AppState>, b: &Built, p: &FilesProps, i: usize) -> El {
    let width = b.column.1;
    let key = b.keys[i].clone();
    match &b.rows[i] {
        HostRow::CommitCard => {
            let card = p.commit.as_ref().map_or_else(el, commit_card);
            col().key(key).w(width).sticky_left(0.0).child(card)
        }
        HostRow::NoChanges => col()
            .key(key)
            .w(width)
            .sticky_left(0.0)
            .py(64.0)
            .items_center()
            .child(p.no_changes.clone().unwrap_or_else(el)),
        // never built: the 16 px gap is the header row's band (SP-ROWS R11)
        HostRow::Spacer => el().key(key).h(BAND),
        HostRow::File { file, item } => {
            let row = file_diff(p, *file)
                .build_row(s, cx, item)
                .drawn_rect_into(&rect_live(s, &key, i));
            if *item != RowItem::Header {
                return row;
            }
            let file = *file;
            row.on_layout_tx(move |s: &mut AppState, r, tx| report(s, file, r, tx))
        }
    }
}

/// The files view (§7.5, the middle column under the toolbar band): the `files-viewport` and the overlay header.
pub fn view(s: &AppState, cx: &mut Cx<AppState>, p: FilesProps) -> El {
    let b = built(s, &p);
    let (margin, width) = b.column;
    let host = &s.page.files;

    // R135 / D3b-R30: a header copy for the stuck file and its neighbours, over the viewport so it never moves
    // sideways; its band at viewport y 0, its bar on the line
    let lo = host.above.map_or(0, |a| a.saturating_sub(1));
    let (mut pins, mut copies) = (Vec::new(), Vec::new());
    for f in (lo..p.files.len().min(lo + 4)).filter(|&f| b.file_rows.get(f).is_some_and(|r| r.len() > 1)) {
        let r = &b.file_rows[f];
        let (head, end) = (&b.keys[r.start], &b.keys[r.end - 1]);
        let pin = host.pins.pin(
            head,
            (r.start, rect_live(s, head, r.start)),
            (r.end - 1, rect_live(s, end, r.end - 1)),
            0.0,
        );
        let mut header = file_diff(&p, f).header(s, cx, true);
        if host.top_file != Some(f) {
            header = header.key(format!("pin/{head}"));
        }
        copies.push(pin.el(header.instant_changes(), PAD + margin));
        pins.push(pin);
    }
    let place = host.pins.placer(pins, VIEWPORT_TOP);

    // `build_row` takes a `Cx`; list rows use it for D7's views (gaps/D3b-WP3.md 9) and the offer (`rows_cx`)
    let row_cx = Rc::new(RefCell::new(s.diff.rows_cx(cx)));
    let (keys, rows, p) = (b.clone(), b.clone(), Rc::new(p));
    // R132's sideways scroll only when a hunk is wider than the column (unified, long lines): Rune remounts
    // `virtual_rows` during a scroll without running the view only in a vertical-only viewport (PERF-scroll).
    // Then the viewport is the column, so it clips the rows to the card and `sticky_left(0)` is the card's left.
    let sideways = b.content_width > width;
    let list = col()
        .key(LIST)
        .ml(if sideways { 0.0 } else { PAD + margin })
        .mr(if sideways { 0.0 } else { PAD })
        .w(width)
        .min_w(b.content_width)
        .pt(8.0)
        .pb(96.0)
        .selection_group(true)
        .selection_copy(copy_hook(b.copies.clone()))
        .growth(GrowthSpec::default())
        // ponytail: one estimate for every row (Rune takes no per-row estimate); rows measure as they mount
        .virtual_rows(
            b.rows.len(),
            ROW,
            move |_, i| Cow::Owned(keys.keys[i].clone()),
            move |s: &AppState, i| build_row(s, &mut row_cx.borrow_mut(), &rows, &p, i),
        )
        .virtual_rows_version(b.hash)
        .on_visible_rows(|s: &mut AppState, r: Range<usize>| {
            adopt(s);
            s.page.files.pins.mounted.set([r.start as f32, r.end as f32]);
            s.page.files.visible = r;
            recompute(s)
        });
    let (offset, extent) = (host.viewport.clone(), host.extent.clone());
    let viewport = col()
        .key(VIEWPORT)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false });
    let viewport = match sideways {
        true => viewport.ml(PAD + margin).w(width).scroll_xy(),
        false => viewport.w_full(),
    };
    let viewport = viewport
        .scroll_margin(MARGIN)
        .on_scroll_offset(move |at: ScrollPos| {
            place(at.offset[1] - offset.get()[1]);
            offset.set(at.offset);
            extent.set([at.max[1], at.viewport[1]]);
        })
        .child(list);
    let mut out = col()
        .key("files-host")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(viewport)
        .child(super::sticky::layer("files-sticky", copies));
    if sideways {
        out = out.on_wheel(margin_wheel(
            VIEWPORT,
            &host.viewport,
            &host.extent,
            b.content_width - width,
        ));
    }
    // `jump_later`: a fresh marker's first layout brings the Tx
    if let Some(id) = host.pending.clone() {
        out = out.child(
            el().key(format!("files-jump/{}", host.jumps))
                .on_layout_tx(move |s: &mut AppState, _, tx| {
                    s.page.files.pending = None;
                    jump(s, tx, &id);
                }),
        );
    }
    out
}

/// The wheel over a host's margins while its viewport is the column (it scrolls sideways): Rune scrolls only the
/// viewport under the pointer, so this moves `viewport` by the same delta. `offset` and `extent` are what its
/// `on_scroll_offset` keeps; `max_x` is how far it scrolls sideways. Only Live values change: no view runs.
pub(crate) fn margin_wheel(
    viewport: &'static str,
    offset: &Live<[f32; 2]>,
    extent: &Live<[f32; 2]>,
    max_x: f32,
) -> impl Fn(&mut AppState, WheelEvent, &mut Tx) -> bool + 'static {
    let (offset, extent) = (offset.clone(), extent.clone());
    // (the offset last seen, where we asked it to go): deltas that come before the viewport moves add up
    let aim = std::cell::Cell::new(([f32::NAN; 2], [0.0; 2]));
    move |_, e, tx| {
        let (seen, asked) = aim.get();
        let now = offset.get();
        let from = if now == seen { asked } else { now };
        let to = [
            (from[0] - e.dx).clamp(0.0, max_x.max(0.0)),
            (from[1] - e.dy).clamp(0.0, extent.get()[0].max(0.0)),
        ];
        aim.set((now, to));
        tx.scroll_to_instant(viewport, to[0], to[1]);
        tx.live_only();
        true
    }
}

/// R136: scrolls file `id`'s first row to 172 px from the window top (mounting it first) and records the jump.
/// The horizontal offset is kept.
pub fn jump(s: &mut AppState, tx: &mut Tx, id: &str) {
    adopt(s);
    let b = s.page.files.built.clone();
    let Some(f) = b.files.iter().position(|k| k == id) else {
        return;
    };
    let key = b.keys[b.file_rows[f].start].clone();
    tx.scroll_into_view_in(VIEWPORT, key.clone());
    tx.scroll_key_to(key, JUMP - VIEWPORT_TOP);
    s.page.jumped = Some(id.to_owned());
    // at the content's end the scroll may not move, and no header reports: the spy reads the jump now
    recompute(s);
}

/// The Files view's vim keys: `j` / `k` the next and previous hunk, and `gg`, `G`, `⌃d`, `⌃u` its viewport.
pub fn view_actions(s: &AppState) -> Vec<crate::actions::Action> {
    use crate::actions::{Action, go};
    let on_page = |s: &AppState| s.shell.pane == super::sidebar::Pane::Main;
    let h = &s.page.files;
    let mut out = vec![
        Action::new("diff.next-hunk", "Next hunk", |s, tx| step_hunk(s, tx, true))
            .keys(&["j"])
            .when(on_page),
        Action::new("diff.previous-hunk", "Previous hunk", |s, tx| step_hunk(s, tx, false))
            .keys(&["k"])
            .when(on_page),
    ];
    out.extend(go::scroll(VIEWPORT, Some((h.viewport.clone(), h.extent.clone()))));
    out
}

/// The next (or previous) hunk's top to where a jump puts a file's: the first below that line, or the last
/// above it. Past the last one nothing moves, as in vim.
fn step_hunk(s: &mut AppState, tx: &mut Tx, down: bool) {
    adopt(s);
    let h = &s.page.files;
    let b = h.built.clone();
    let rects = h.rects.borrow();
    let top = |i: usize| {
        let drawn = || rects.get(&b.keys[i]).map_or(f32::NAN, |(_, r)| r.get()[1]);
        virtual_top(i, h.visible.clone(), drawn)
    };
    let hunks: Vec<usize> = (0..b.rows.len())
        .filter(|&i| {
            matches!(
                b.rows[i],
                HostRow::File {
                    item: RowItem::HunkTop { .. },
                    ..
                }
            )
        })
        .collect();
    let to = match down {
        true => hunks.iter().find(|&&i| top(i) > JUMP + 2.0),
        false => hunks.iter().rfind(|&&i| top(i) < JUMP - 2.0),
    };
    if let Some(&i) = to {
        let key = b.keys[i].clone();
        tx.scroll_into_view_in(VIEWPORT, key.clone());
        tx.scroll_key_to(key, JUMP - VIEWPORT_TOP);
    }
}

/// `jump` for callers without a `Tx` (FileList's `on_pick`): it runs on the next commit.
pub fn jump_later(s: &mut AppState, id: &str) {
    let h = &mut s.page.files;
    h.pending = Some(id.to_owned());
    h.jumps += 1;
    s.page.jumped = Some(id.to_owned());
}

/// The viewport's vertical offset, for `switch_view` (D1-R66).
pub fn scroll_y(s: &AppState) -> f32 {
    s.page.files.viewport.get()[1]
}

/// The page's files host (`page::diff_host` on the Files view).
pub fn host(s: &AppState) -> &FilesHost {
    &s.page.files
}

/// The file being read (R125 `reading.current`).
pub fn current_file(s: &AppState) -> Option<&str> {
    s.page.reading.current()
}

impl FilesHost {
    pub fn rows(&self) -> &[HostRow] {
        &self.built.rows
    }
    /// D3b-R30: the file whose overlay header shows.
    pub fn top_file(&self) -> Option<usize> {
        self.top_file
    }
    /// D3b-R24: the list's `min_w`.
    pub fn content_width(&self) -> f32 {
        self.built.content_width
    }
}

impl DiffHost for FilesHost {
    /// viewport coords: the list's padding plus the column's margin (D3b-WP0 ruling)
    fn column(&self) -> (f32, f32) {
        (PAD + self.built.column.0, self.built.column.1)
    }
    fn files(&self) -> &[FileKey] {
        &self.built.files
    }
    /// a visible row's drawn rect
    fn rect(&self, row_key: &str) -> Option<Rect> {
        let rects = self.rects.borrow();
        let (i, live) = rects.get(row_key)?;
        let r = live.get();
        (self.visible.contains(i) && !r[0].is_nan()).then_some(r)
    }
}
