//! owner: D4-WP7a — 40 §7.5: GuideView row host
//! The guide's main column as one `virtual_rows` list in a scroll viewport (host items 1–3): the intro, each
//! section's lead row (narrow: its title bar and description), its files' FileDiff rows and, wide, a pad that keeps
//! the section as tall as its step column. `on_visible_rows` and the tracked rows' `on_layout_tx` (SP-ROWS R11)
//! give the top section, the top file, `reading` and `past` (item 4); the step title, the file header and the wide step
//! columns are overlays over the viewport (item 5). The pieces themselves are `view.rs`'s builders.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, GrowthSpec, Live, ScrollPos, ScrollSpec, Tx, col, el};
use sloppy_core::types::{DiffFile, Guide, GuideSection, Layout, ReviewThread, StepChip, Width, next_files_version};

use super::job::Action;
use super::view::{self, Ctx, GuideViewProps, Mark, Model, ROWS, SIZE_KEY, anchor, lead_key};
use crate::AppState;
use crate::ui::diff::model::{HEADER as ROW_HEADER, ROW};
use crate::ui::diff::select::{CopySource, PageFile, copy_hook};
use crate::ui::diff::{Cap, DiffHost, FileDiff, FileKey, FindSource, Rect, RowItem};
use crate::ui::shell::files_host::margin_wheel;
use crate::ui::shell::scroll_spy::{current_index, reveal_in_list, virtual_top};
use crate::ui::shell::sidebar::{char_px, column_cap, middle_column};
use crate::ui::shell::sticky::Pins;

mod nav;
pub(crate) use nav::{go_to, go_to_file, guide_actions, read_into};

/// `gg`, `G`, `⌃d`, `⌃u` on the guide's rows.
pub(crate) fn scroll_actions(s: &AppState) -> [crate::actions::Action; 4] {
    let r = &s.guide.rows;
    crate::actions::go::scroll(super::view::ROWS, Some((r.offset.clone(), r.extent.clone())))
}

const LIST: &str = "guide-list";
/// The list's side padding (the main column's `pad`).
const PAD: f32 = crate::ui::visual::space::EDGE;
/// D3b-R32: a floating FileDiff's canvas band on top of its header row.
const BAND: f32 = 16.0;
/// Narrow: the step title bar, which puts the file header's sticky line at 184 = 136 + 48 (D3b-R30 `in_section`).
const STEP_H: f32 = 48.0;
/// Below the viewport's top: the scroll-spy line (`HEADER + 72`) and the `past` line (`HEADER + 92`).
const READ_LINE: f32 = 28.0;
const PAST_LINE: f32 = 48.0;
/// D3b-R31 from the viewport's top: `in_section` 200 − 136, `floating` 172 − 136.
const JUMP_NARROW: f32 = 64.0;
const JUMP_WIDE: f32 = 36.0;
/// Wide: the step column's track (at least) and the gap in front of the diffs.
const STEP_COL: f32 = 448.0;
const COL_GAP: f32 = 64.0;

/// `AppState.guide.rows`: the GuideView's one virtual list (rows, estimates, content width, top file/section,
/// reading, past), built by D4-WP7a, read by `view.rs`.
pub struct GuideRows {
    /// The view's memo of the row list: a view can't write state, so it keeps the list here.
    memo: RefCell<Option<Rc<Built>>>,
    /// The list the handlers last adopted from `memo`.
    built: Rc<Built>,
    /// the list's visible rows (`on_visible_rows`)
    visible: Range<usize>,
    /// window rects of the tracked rows that reported since the visible range last moved
    rects: HashMap<String, Rect>,
    /// the other rows' index and drawn rect (NaN until drawn), by key, which Rune writes with no handler per row
    drawn: RefCell<HashMap<String, (usize, Live<Rect>)>>,
    /// the viewport's window top and height
    view: [f32; 2],
    /// the viewport's scroll offset, and `[max vertical offset, height]`
    offset: Live<[f32; 2]>,
    extent: Live<[f32; 2]>,
    /// wide: each step column's measured height, by section id
    col_h: HashMap<String, f32>,
    /// wide and sideways: the intro's measured height, drawn over the grid (its row only holds its place)
    intro_h: f32,
    /// wide: the sections whose step column is drawn (their rows meet the visible ones)
    cols: Vec<usize>,
    top_section: Option<usize>,
    /// narrow: the section whose title bar is drawn over the top (its lead row has scrolled above it)
    stuck: Option<usize>,
    /// D3b-R30: the group whose header is drawn over the rows; the last whose header row passed the line (it and
    /// its neighbours get header copies)
    top_file: Option<usize>,
    above: Option<usize>,
    pins: Pins,
    /// the section last jumped to, current at the page's end even when it can't reach the top (D1-R125)
    jumped: Option<String>,
    /// `reading` changed: its sidebar row is revealed from the next commit's marker (handlers here have no Tx)
    reveal: Option<String>,
    reveals: u64,
}

impl Default for GuideRows {
    fn default() -> Self {
        GuideRows {
            memo: RefCell::new(None),
            built: Rc::default(),
            visible: 0..0,
            rects: HashMap::new(),
            drawn: RefCell::default(),
            view: [0.0, 0.0],
            offset: Live::new([0.0, 0.0]),
            extent: Live::new([0.0, 0.0]),
            col_h: HashMap::new(),
            intro_h: 0.0,
            cols: Vec::new(),
            top_section: None,
            stuck: None,
            top_file: None,
            above: None,
            pins: Pins::default(),
            jumped: None,
            reveal: None,
            reveals: 0,
        }
    }
}

/// 40 §7.5 host item 2.
enum GuideRow {
    Intro,
    Spacer(f32),
    Lead(usize),
    Description(usize),
    /// one of group `group`'s `FileDiff::rows()`
    Diff {
        group: usize,
        item: RowItem,
    },
    ColumnPad(usize),
}

/// One step's hunks in one file, as its FileDiff shows them.
struct Group {
    section: usize,
    /// in the payload
    index: usize,
    ids: Vec<String>,
    /// `<section.id>-<file.id>`: the FileDiff key
    anchor: FileKey,
    reviewed: bool,
    also: Vec<StepChip>,
    on: Rc<Mark>,
    off: Rc<Mark>,
    rows: Range<usize>,
}

/// One build of the row list, for one guide, payload, layout, width class, `DiffViewState.version` and geometry.
#[derive(Default)]
struct Built {
    hash: u64,
    /// the guide key
    key: String,
    guide: Option<Guide>,
    /// in reading order
    sections: Vec<GuideSection>,
    files: Arc<Vec<DiffFile>>,
    files_version: u64,
    layout: Layout,
    wide: bool,
    asking: bool,
    review: Option<Arc<[ReviewThread]>>,
    rows: Vec<GuideRow>,
    keys: Vec<String>,
    section_of: Vec<Option<usize>>,
    /// per section: its lead row, description row (narrow), last row
    leads: Vec<usize>,
    descs: Vec<Option<usize>>,
    ends: Vec<usize>,
    /// wide, per section: Σ estimates of its rows but the pad
    pad_base: Vec<f32>,
    groups: Vec<Group>,
    anchors: Vec<FileKey>,
    /// D3b-R55: what find searches, reading order
    sources: Vec<FindSource>,
    /// D3b-WP4: `DiffViewState.page`, and the list's copy sources (D3b-R38, R73), reading order
    page: Vec<PageFile>,
    copies: Vec<CopySource>,
    /// D3b-R24: the list's `min_w`, once per build, never from the mounted rows
    content_width: f32,
    /// `GuideRows.intro_h` at this build
    intro_h: f32,
    /// `(margin_left, width)` inside the list's padding: the page column (narrow) or the two-column grid (wide)
    grid: (f32, f32),
    /// wide: the step column's track
    left: f32,
    /// the FileDiffs' column, viewport coords (`DiffHost::column`)
    column: (f32, f32),
}

/// `(grid, left track)`: narrow, D1's page column; wide, the old two-col grid (40 §7.5): centred under its cap,
/// the diffs' track capped (unified 960, split 1920) and the step column taking the rest, at least 448.
fn geometry(s: &AppState, layout: Layout, wide: bool) -> ((f32, f32), f32) {
    if !wide {
        let (m, w) = middle_column(column_cap(layout, s.page.width, false));
        return ((m, w.max(0.0)), 0.0);
    }
    let full = s.page.width == Width::Full;
    let (_, avail) = middle_column(Cap::Full);
    let (cap, track) = match layout {
        Layout::Unified => (1664.0, 960.0),
        Layout::Split => (2624.0, 1920.0),
    };
    let w = if full { avail } else { avail.min(cap) }.max(0.0);
    let right = if full {
        w - STEP_COL - COL_GAP
    } else {
        (w - STEP_COL - COL_GAP).min(track)
    };
    (((avail - w) / 2.0, w), w - COL_GAP - right.max(0.0))
}

impl Built {
    fn new(s: &AppState, c: &Ctx, p: &GuideViewProps, files_version: u64, hash: u64) -> Built {
        let m = c.m;
        let ((gm, gw), left) = geometry(s, p.layout, c.wide);
        let gap = if c.wide { left + COL_GAP } else { 0.0 };
        let mut b = Built {
            hash,
            key: m.key.clone(),
            guide: Some(m.guide.clone()),
            sections: m.sections.clone(),
            files: p.files.clone(),
            files_version,
            layout: p.layout,
            wide: c.wide,
            asking: p.threads.is_some(),
            review: (!p.review.is_empty()).then(|| Arc::from(p.review)),
            grid: (gm, gw),
            left,
            column: (PAD + gm + gap, gw - gap),
            intro_h: s.guide.rows.intro_h,
            ..Built::default()
        };
        b.push(GuideRow::Intro, "intro".into(), None);
        let ch = char_px();
        let mut widest: f32 = 0.0;
        for (si, sec) in m.sections.iter().enumerate() {
            let gap_px = if c.wide { 96.0 } else { 64.0 };
            b.push(GuideRow::Spacer(gap_px), format!("gap-{}", sec.id), None);
            b.leads.push(b.rows.len());
            b.push(GuideRow::Lead(si), lead_key(&sec.id), Some(si));
            b.descs.push((!c.wide).then_some(b.rows.len()));
            if !c.wide {
                b.push(GuideRow::Description(si), format!("desc-{}", sec.id), Some(si));
            }
            let mut est = 0.0;
            for g in m.groups(sec) {
                let gi = b.groups.len();
                let one = std::slice::from_ref(&g);
                b.groups.push(Group {
                    section: si,
                    index: p.files.iter().position(|f| std::ptr::eq(f, g.file)).unwrap_or_default(),
                    ids: g.ids.clone(),
                    anchor: anchor(&sec.id, &g.file.id),
                    reviewed: m.is_file_reviewed(sec, &g),
                    // FileDiff's chips reveal their target by key: the file's header row in that step
                    also: m
                        .also(sec, g.file)
                        .into_iter()
                        .map(|mut chip| {
                            chip.target = header_key(&chip.target);
                            chip
                        })
                        .collect(),
                    on: Rc::new(m.mark(sec, one, true)),
                    off: Rc::new(m.mark(sec, one, false)),
                    rows: 0..0,
                });
                let fd = b.file_diff(gi);
                let start = b.rows.len();
                for item in fd.rows(s) {
                    est += fd.estimate(s, &item);
                    let key = fd.row_key(&item);
                    b.push(GuideRow::Diff { group: gi, item }, key, Some(si));
                }
                b.groups[gi].rows = start..b.rows.len();
                b.anchors.push(b.groups[gi].anchor.clone());
                b.sources.push(fd.find_source());
                b.page.push(fd.page_file());
                b.copies.push(fd.copy_source(s));
                widest = widest.max(fd.content_width(s, ch));
            }
            if c.wide {
                b.push(GuideRow::ColumnPad(si), format!("pad-{}", sec.id), Some(si));
            }
            b.pad_base.push(est);
            b.ends.push(b.rows.len() - 1);
        }
        b.push(GuideRow::Spacer(160.0), "end".into(), None);
        b.content_width = gw.max(widest + gap);
        b
    }

    fn push(&mut self, row: GuideRow, key: String, section: Option<usize>) {
        self.rows.push(row);
        self.keys.push(key);
        self.section_of.push(section);
    }

    /// Group `gi`'s FileDiff with the 40 §7.5 props.
    /// A hunk is wider than the grid: the viewport scrolls sideways, over the diffs' column only.
    fn sideways(&self) -> bool {
        self.content_width > self.grid.1
    }

    /// Wide and sideways, the viewport is the diffs' track, right of the step column: the intro, which spans the
    /// grid, is drawn over the viewport then (`sticky::Pins`, riding its row), where it was as narrow as a diff.
    fn intro_over(&self) -> bool {
        self.wide && self.sideways()
    }

    fn file_diff(&self, gi: usize) -> FileDiff<AppState> {
        let g = &self.groups[gi];
        let sec = &self.sections[g.section];
        let (on, off) = (g.on.clone(), g.off.clone());
        let mut f = FileDiff::new(
            self.files.clone(),
            g.index,
            self.files_version,
            (|s: &AppState| &s.diff, |s: &mut AppState| &mut s.diff),
        )
        .only(g.ids.clone())
        .also(g.also.clone())
        .reviewed(
            g.reviewed,
            Rc::new(move |s: &mut AppState, yes| view::apply(s, if yes { &on } else { &off })),
        )
        .notes(sec.notes.clone())
        .anchor(g.anchor.clone())
        .in_section(!self.wide)
        .floating(true)
        .layout(self.layout)
        .virtualize(true)
        .section(sec.id.clone())
        .remember(format!("{}:{}", self.key, sec.id))
        .column(self.column.1)
        .rows_in(LIST);
        // GAP(D4-WP7a-2): no `href`: a FileDiff can't reach D1's router to open the files view
        if self.asking {
            f = f.threads((|s: &AppState| &s.threads, |s: &mut AppState| &mut s.threads));
        }
        if let Some(review) = &self.review {
            f = f.review(review.clone());
        }
        f
    }

    /// An edge of row `i` from the last layout: −∞ before the visible rows, +∞ after them, NaN not reported.
    fn edge(&self, r: &GuideRows, i: usize, bottom: bool) -> f32 {
        virtual_top(i, r.visible.clone(), || {
            r.rect_of(&self.keys[i])
                .map_or(f32::NAN, |x| if bottom { x[1] + x[3] } else { x[1] })
        })
    }

    fn lead_tops(&self, r: &GuideRows) -> Vec<f32> {
        self.leads.iter().map(|&i| self.edge(r, i, false)).collect()
    }
}

fn header_key(file: &str) -> String {
    format!("{file}/{:?}", RowItem::Header)
}

/// The view's row list, built again only when something it depends on changed.
fn built(s: &AppState, c: &Ctx, p: &GuideViewProps) -> Rc<Built> {
    let geo = geometry(s, p.layout, c.wide);
    let mut h = DefaultHasher::new();
    (
        c.m.guide,
        Arc::as_ptr(&p.files) as usize,
        p.layout,
        c.wide,
        s.diff.version,
        [geo.0.0, geo.0.1, geo.1].map(f32::to_bits),
        p.threads.is_some(),
        (p.review.as_ptr() as usize, p.review.len()),
        &c.m.reviewed,
        s.guide.rows.intro_h.to_bits(),
    )
        .hash(&mut h);
    let hash = h.finish();
    let memo = &s.guide.rows.memo;
    let old = memo.borrow().clone();
    if let Some(b) = old.as_ref().filter(|b| b.hash == hash) {
        return b.clone();
    }
    // a fresh payload gets a fresh files version (02 §3.1): the page's own number isn't in the props
    let files_version = old
        .as_ref()
        .filter(|b| Arc::ptr_eq(&b.files, &p.files))
        .map_or_else(next_files_version, |b| b.files_version);
    let b = Rc::new(Built::new(s, c, p, files_version, hash));
    *memo.borrow_mut() = Some(b.clone());
    b
}

/// Handlers adopt the view's latest list. True when that changed something the view reads.
fn adopt(s: &mut AppState) -> bool {
    let r = &mut s.guide.rows;
    let latest = r.memo.borrow().clone();
    let Some(b) = latest.filter(|b| !Rc::ptr_eq(b, &r.built)) else {
        return false;
    };
    let old = std::mem::replace(&mut r.built, b.clone());
    if old.key != b.key {
        // another guide: nothing tracked for the last one holds
        *r = GuideRows {
            memo: RefCell::new(Some(b.clone())),
            built: b.clone(),
            visible: r.visible.clone(),
            // the view already added the new list's rows
            drawn: std::mem::take(&mut r.drawn),
            view: r.view,
            offset: r.offset.clone(),
            extent: r.extent.clone(),
            pins: std::mem::take(&mut r.pins),
            ..GuideRows::default()
        };
        s.guide.view.track(&b.key);
    }
    // rows the new list doesn't have at that index anymore
    let drawn = s.guide.rows.drawn.get_mut();
    drawn.retain(|k, (i, _)| b.keys.get(*i) == Some(k));
    s.diff.set_page(b.page.clone());
    if (&old.key, old.files_version, old.layout, old.wide) != (&b.key, b.files_version, b.layout, b.wide) {
        // D3b-R55: the page's list of FileDiffs changed (set_sources bumps sources_version)
        s.diff.find.set_sources(b.sources.clone());
    }
    true
}

/// Host item 4: the top section and file, `reading`, `past` and the step columns' places, from the rows' last
/// window rects. True when the view must run again.
fn recompute(s: &mut AppState) -> bool {
    let adopted = adopt(s);
    let r = &s.guide.rows;
    let b = r.built.clone();
    if b.rows.is_empty() {
        return adopted;
    }
    let [top, height] = r.view;
    let edge = |i: usize, bottom: bool| b.edge(r, i, bottom);

    let first = r.visible.clone().find(|&i| edge(i, true) > top);
    let top_section = first.and_then(|i| b.section_of[i]);
    let leads = b.lead_tops(r);
    let stuck = top_section.filter(|&si| !b.wide && leads[si] < top);

    // D3b-R30: the bar's sticky line (narrow 184, under the step bar; wide 152); a header row's bar is below its band
    let line = top + if b.wide { BAND } else { STEP_H };
    let heads: Vec<f32> = b.groups.iter().map(|g| edge(g.rows.start, false)).collect();
    // held while its card's end is below the viewport's top (pushed up by it on the way out, `sticky::Pins`)
    let above = heads.iter().rposition(|&t| t + BAND < line);
    let end = |f: usize| edge(b.groups[f].rows.end - 1, true);
    let top_file = above.filter(|&f| b.groups[f].rows.len() > 1 && (end(f) > top || end(f).is_nan()));

    // D1-R124 over the lead rows, with D1-R125's at-end rule
    let [max, _] = r.extent.get();
    let at_end = r.offset.get()[1] >= max - 2.0;
    let jumped = r
        .jumped
        .as_ref()
        .and_then(|j| b.sections.iter().position(|x| &x.id == j))
        .map_or(-1, |i| i as i32);
    let i = current_index(&leads, top + READ_LINE, at_end.then_some((top + height, jumped)));
    let reading = usize::try_from(i).ok().map(|i| b.sections[i].id.clone());

    // narrow: a description fully above 184, or before the visible rows
    let mut past = HashSet::new();
    for (si, d) in b.descs.iter().enumerate() {
        let Some(d) = *d else { continue };
        let id = &b.sections[si].id;
        let bottom = edge(d, true);
        if (bottom.is_nan() && s.guide.view.past.contains(id)) || bottom < top + PAST_LINE {
            past.insert(id.clone());
        }
    }

    // wide: each column whose section meets the visible rows (`sticky::Pins` holds it like `position: sticky;
    // align-self: start`)
    let cols: Vec<usize> = (0..b.sections.len())
        .filter(|&si| b.wide && b.leads[si] < r.visible.end && b.ends[si] >= r.visible.start)
        .collect();

    let st = &mut s.guide.view;
    let changed_view = reading != st.reading || past != st.past;
    if reading != st.reading
        && let Some(id) = &reading
    {
        s.guide.rows.reveal = Some(id.clone());
        s.guide.rows.reveals += 1;
    }
    let st = &mut s.guide.view;
    if st.described.as_ref().is_some_and(|d| !past.contains(d)) {
        st.described = None;
    }
    st.reading = reading;
    st.past = past;

    let r = &mut s.guide.rows;
    let changed =
        (top_section, stuck, top_file, above, &cols) != (r.top_section, r.stuck, r.top_file, r.above, &r.cols);
    (r.top_section, r.stuck, r.top_file, r.above, r.cols) = (top_section, stuck, top_file, above, cols);
    adopted || changed || changed_view
}

/// A tracked row's `on_layout_tx` (a row that places something): its rect, then recompute.
fn report(s: &mut AppState, key: &str, rect: Rect, tx: &mut Tx) {
    let rects = &mut s.guide.rows.rects;
    match rects.get_mut(key) {
        Some(at) => *at = rect,
        None => {
            rects.insert(key.to_owned(), rect);
        }
    }
    if !recompute(s) {
        tx.live_only();
    }
}

/// The `Live` an untracked row's drawn rect goes into; the same one each time the row mounts.
fn drawn_live(s: &AppState, key: &str, i: usize) -> Live<Rect> {
    let mut drawn = s.guide.rows.drawn.borrow_mut();
    let at = drawn
        .entry(key.to_owned())
        .or_insert_with(|| (i, Live::new([f32::NAN; 4])));
    at.0 = i;
    at.1.clone()
}

/// The Model and Ctx a row built at layout time needs (the view's own borrow its props).
fn with_ctx(s: &AppState, b: &Built, f: impl FnOnce(&Ctx) -> El) -> El {
    let Some(guide) = &b.guide else { return el() };
    let m = Model::new(guide, &b.files, s.guide.view.prefs());
    let st = &s.guide.view;
    f(&Ctx {
        m: &m,
        layout: b.layout,
        wide: b.wide,
        full: s.page.width == Width::Full,
        reading: st.reading.as_deref(),
        past: &st.past,
        described: st.described.as_deref(),
        threads: b.asking.then_some(&s.threads),
    })
}

fn build_row(s: &AppState, cx: &mut Cx<AppState>, b: &Built, regenerate: &Action, i: usize) -> El {
    let key = b.keys[i].clone();
    // the rows held by `sticky_left(0)` are as wide as the viewport, as FileDiff's header is: `w_full` of a list
    // that scrolls sideways is the scrolled width, and their right ends (a step's chip, Mark reviewed) went past it
    let shown = if b.sideways() { b.column.1 } else { b.grid.1 };
    let (row, tracked) = match &b.rows[i] {
        GuideRow::Intro if b.intro_over() => (el().w(1.0).h(b.intro_h), false),
        GuideRow::Intro => (
            with_ctx(s, b, |c| {
                col().w(shown).sticky_left(0.0).child(view::intro(c, regenerate))
            }),
            false,
        ),
        GuideRow::Spacer(h) => (el().w(1.0).h(*h), false),
        GuideRow::Lead(_) if b.wide => (el().w(1.0).h(0.0), true),
        GuideRow::Lead(si) => (
            with_ctx(s, b, |c| {
                let sec = &c.m.sections[*si];
                view::step_bar(c, sec, c.m.is_reviewed(sec), false)
                    .w(shown)
                    .sticky_left(0.0)
            }),
            true,
        ),
        GuideRow::Description(si) => (
            col()
                .w(shown)
                .sticky_left(0.0)
                .pt(4.0)
                .pl(43.0)
                .pr(4.0)
                .child(view::description(&b.sections[*si])),
            true,
        ),
        GuideRow::Diff { group, item } => {
            let g = &b.groups[*group];
            let row = b.file_diff(*group).build_row(s, cx, item);
            // sideways, the viewport is the diff track already
            let row = match b.wide && !b.sideways() {
                true => col().w_full().pl(b.left + COL_GAP).child(row),
                false => row,
            };
            (row, *item == RowItem::Header || i + 1 == g.rows.end)
        }
        // ponytail: estimate-based until the rows are measured
        GuideRow::ColumnPad(si) => {
            let h = s.guide.rows.col_h.get(&b.sections[*si].id).copied().unwrap_or(0.0);
            (el().w(1.0).h((h - b.pad_base[*si]).max(0.0)), true)
        }
    };
    // tracked rows too: the header copies follow the header and last rows' drawn rects
    let row = row.drawn_rect_into(&drawn_live(s, &key, i));
    if !tracked {
        return row;
    }
    row.on_layout_tx(move |s: &mut AppState, r, tx| report(s, &key, r, tx))
}

/// GuideView's main column (host items 1–5): the `guide-rows` viewport over the one list, and the overlays.
pub(crate) fn main(s: &AppState, cx: &mut Cx<AppState>, c: &Ctx, p: &GuideViewProps) -> El {
    let b = built(s, c, p);
    let r = &s.guide.rows;
    let (gm, gw) = b.grid;

    // `build_row` takes a `Cx`; list rows use it for D7's views (gaps/D3b-WP3.md 9) and the offer (`rows_cx`)
    let row_cx = Rc::new(RefCell::new(s.diff.rows_cx(cx)));
    let (keys, rows, regenerate) = (b.clone(), b.clone(), p.on_regenerate.clone());
    let p_regenerate = p.on_regenerate.clone();
    // sideways only when wider than the grid: so a scroll's row mounts skip the view (gaps/PERF-scroll.md). Then
    // the viewport is the diffs' column (wide, the grid less the step column's track), so it clips the rows to the
    // cards and `sticky_left(0)` is the cards' left. The intro, which spans the grid, spans that column then.
    let sideways = b.sideways();
    let (cx0, cw) = b.column;
    let list = col()
        .key(LIST)
        .ml(if sideways { 0.0 } else { PAD + gm })
        .mr(if sideways { 0.0 } else { PAD })
        .w(if sideways { cw } else { gw })
        .min_w(if sideways {
            b.content_width - (gw - cw)
        } else {
            b.content_width
        })
        .pt(8.0)
        .selection_group(true)
        .selection_copy(copy_hook(b.copies.clone()))
        .growth(GrowthSpec::default())
        // ponytail: one estimate for every row (Rune takes no per-row estimate); rows measure as they mount
        .virtual_rows(
            b.rows.len(),
            ROW,
            move |_, i| Cow::Owned(keys.keys[i].clone()),
            move |s: &AppState, i| build_row(s, &mut row_cx.borrow_mut(), &rows, &regenerate, i),
        )
        .virtual_rows_version(b.hash)
        .on_visible_rows(|s: &mut AppState, range: Range<usize>| {
            adopt(s);
            let r = &mut s.guide.rows;
            let shown: HashSet<&str> = r
                .built
                .keys
                .get(range.clone())
                .unwrap_or_default()
                .iter()
                .map(String::as_str)
                .collect();
            r.rects.retain(|k, _| shown.contains(k.as_str()));
            r.pins.mounted.set([range.start as f32, range.end as f32]);
            r.visible = range;
            recompute(s)
        });
    // Copies over the rows, placed each scroll frame (`sticky::Pins`). D3b-R30: the top group's header and its
    // neighbours', the band above the line (under the step bar when narrow).
    let line = if b.wide { 0.0 } else { STEP_H - BAND };
    let lo = r.above.map_or(0, |a| a.saturating_sub(1));
    let (mut pins, mut copies) = (Vec::new(), Vec::new());
    let pin = |head: usize, end: usize, line| {
        let (h, e) = (&b.keys[head], &b.keys[end]);
        r.pins
            .pin(h, (head, drawn_live(s, h, head)), (end, drawn_live(s, e, end)), line)
    };
    for (f, g) in b
        .groups
        .iter()
        .enumerate()
        .skip(lo)
        .take(4)
        .filter(|(_, g)| g.rows.len() > 1)
    {
        let p = pin(g.rows.start, g.rows.end - 1, line);
        let header = b.file_diff(f).header(s, cx, true);
        let header = match r.top_file == Some(f) {
            true => header,
            false => header.key(format!("pin/{}", b.keys[g.rows.start])),
        };
        copies.push(p.el(header.instant_changes(), b.column.0));
        pins.push(p);
    }
    if b.intro_over() {
        let p = pin(0, 0, 0.0).follow();
        let intro = col()
            .key("intro-over")
            .w(gw)
            .child(view::intro(c, &p_regenerate))
            .on_layout_tx(|s: &mut AppState, rect, tx: &mut Tx| {
                let h = &mut s.guide.rows.intro_h;
                if (*h - rect[3]).abs() > 0.5 {
                    // its row changes
                    *h = rect[3];
                    return;
                }
                tx.live_only();
            });
        copies.push(p.el(intro, PAD + gm));
        pins.push(p);
    }
    // wide: each visible section's step column in the grid's left track, mid-viewport while its section scrolls
    for &si in &r.cols {
        let Some(sec) = c.m.sections.get(si) else { continue };
        let p = pin(b.leads[si], b.ends[si], 16.0).follow().centred(r.view[1]);
        let id = sec.id.clone();
        let column = view::step_column(c, sec, c.m.is_reviewed(sec))
            .w(b.left)
            .max_h((r.view[1] - 32.0).max(0.0))
            .scroll(ScrollSpec { stick_bottom: false })
            .on_layout_tx(move |s: &mut AppState, rect, tx: &mut Tx| {
                let h = s.guide.rows.col_h.entry(id.clone()).or_default();
                if (*h - rect[3]).abs() > 0.5 {
                    // its pad row changes
                    *h = rect[3];
                    recompute(s);
                    return;
                }
                tx.live_only();
            });
        copies.push(p.el(column, PAD + gm));
        pins.push(p);
    }
    // narrow: a section's title bar once its lead row has scrolled away, over the file header, until its last row
    if !b.wide {
        for si in (r.top_section.map_or(0, |t| t.saturating_sub(1))..b.sections.len()).take(3) {
            let Some(sec) = c.m.sections.get(si) else { continue };
            let key = match r.stuck == Some(si) {
                true => "step-overlay".to_owned(),
                false => format!("pin/{}", b.keys[b.leads[si]]),
            };
            let bar = view::step_bar(c, sec, c.m.is_reviewed(sec), true);
            let p = pin(b.leads[si], b.ends[si], 0.0);
            // raised: drawn over the file header copies, whose canvas band runs under its foot (26.png)
            copies.push(p.el(bar.key(key).w(gw).instant_changes().raise(), PAD + gm));
            pins.push(p);
        }
    }
    let place = r.pins.placer(pins, r.view[0]);
    let (offset, extent) = (r.offset.clone(), r.extent.clone());
    let viewport = col()
        .key(ROWS)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false });
    let viewport = match sideways {
        true => viewport.ml(cx0).w(cw).scroll_xy(),
        false => viewport.w_full(),
    };
    let viewport = viewport
        // D3b-R33's one margin: the sticky header's bottom less the viewport's top
        .scroll_margin(BAND + ROW_HEADER + if b.wide { 0.0 } else { STEP_H })
        .on_scroll_offset(move |at: ScrollPos| {
            place(at.offset[1] - offset.get()[1]);
            offset.set(at.offset);
            extent.set([at.max[1], at.viewport[1]]);
        })
        .on_layout_tx(|s: &mut AppState, rect, tx: &mut Tx| {
            let r = &mut s.guide.rows;
            if r.view != [rect[1], rect[3]] {
                r.view = [rect[1], rect[3]];
                if recompute(s) {
                    return;
                }
            }
            tx.live_only();
        })
        .child(list);
    let sticky = crate::ui::shell::sticky::layer("guide-sticky", copies);
    let mut out = col()
        .key("guide-host")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(viewport)
        .child(sticky);
    if sideways {
        out = out.on_wheel(margin_wheel(ROWS, &r.offset, &r.extent, b.content_width - gw));
    }
    if let Some(id) = r.reveal.clone() {
        out = out.child(
            el().key(format!("guide-reveal/{}", r.reveals))
                .absolute(0.0, 0.0)
                .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| {
                    s.guide.rows.reveal = None;
                    let list = crate::ui::shell::sidebar::content_key(SIZE_KEY);
                    reveal_in_list(&list, &format!("guide/step/{id}"), 0.0, tx);
                }),
        );
    }
    out
}
