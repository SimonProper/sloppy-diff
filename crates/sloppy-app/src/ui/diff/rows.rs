//! owner: D3b-WP2 — 31 R12–R16, R46–R49, R69–R72: the row renderer
//! Line rows (unified + split), whole-file gap rows, split fillers, hunk tops, notes, messages, and the
//! gutter / marker-slot drawings. FileDiff (WP3) builds one `Rows` per file per view run (R28) and asks it
//! for each body `RowItem`; the header, `Unplaced`, `End` and the card frame are WP3's.
//!
//! SP-ROWS: the marker slot is `absolute(col_w − 15, 0)` + `sticky_left(col_w − 15)` (R7), novel pills are
//! `Span::bg(color, 0)` (4 pt radius, R8), filler stripes are a clipped `Shape` canvas (R9). Rows are
//! rebuilt on every re-window, so everything here is straight-line building with no per-row lookups
//! beyond the caller's maps.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{
    Color, Cursor, El, Live, LoopSpec, Shape, Span, TextHighlight, TextStyle, canvas, col, el, rich, row, text,
};
use sloppy_core::types::{DiffLine, GuideNote, Hunk, Layout, LineKind, LineSpan, Side, in_span, tinted};
use sloppy_diff::{Gaps, SplitRow};

use super::find::{self, Match};
use super::model::{Mark, Msg, RowItem, Status, side_str};
use super::view_state::{FileKey, Lens, RowAddr};
use crate::ui::chats::Threads;
use crate::ui::chats::threads::Peek;
use crate::ui::visual::motion::flash_overlay;
use crate::ui::visual::{Icon, Theme, alpha, icon, mix_oklab, t, ty};

/// R21 / §7 geometry.
pub const ROW_H: f32 = 20.0;
pub const GUTTER: f32 = 96.0;
pub const NUM_W: f32 = 48.0;
pub const SLOT: f32 = 14.0;
/// R10: 28 px hunk top.
pub const HUNK_TOP_H: f32 = 28.0;

const NUM: TextStyle = TextStyle::new(11.0, 400.0).features(ty::TNUM).lh(ROW_H);
const HUNK_FONT: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(HUNK_TOP_H);
const NOTE_FONT: TextStyle = TextStyle::new(12.5, 400.0).lh(12.5 * 1.625);
const NO_NL: TextStyle = TextStyle::new(10.0, 400.0).lh(ROW_H);
const DRAFT_FONT: TextStyle = TextStyle::new(9.0, 600.0).lh(14.0);

/// Decorators the other layers hang on rows they don't build (all optional).
#[derive(Default, Clone)]
#[allow(clippy::type_complexity)]
pub struct Hooks {
    /// WP4: the gutter drag handlers (R37) on a line cell's gutter.
    pub gutter: Option<Rc<dyn Fn(El, &RowAddr) -> El>>,
    /// WP4: `selection_copy` (R16 tab restore, R73) on a line cell's code text.
    pub code: Option<Rc<dyn Fn(El, &RowAddr) -> El>>,
    /// D7 `review_mark` for a mark key (R46 format): the gutter drawing and whether its count bubble
    /// sits on this line (R52 moves the draft button right of it).
    pub review: Option<Rc<dyn Fn(&str) -> Option<(El, bool)>>>,
}

/// The chats layer's inputs (present iff FileDiff has `threads`): the R47/R48 maps and the R35 picks.
pub struct Chats<'a, S> {
    pub threads: &'a Threads,
    pub lens: Lens<S, Threads>,
    /// `model::marks` by mark key
    pub marks: &'a HashMap<String, Mark>,
    /// `model::draft_marks`: mark key → index in `threads.drafts`
    pub drafts: &'a HashMap<String, usize>,
    /// R35 `picked`: dragged ?? offer.span ?? cursor span ?? draft span
    pub picked: Option<&'a LineSpan>,
    /// `lines_of(a.anchor)` for `a ∈ threads.adding()`
    pub adding: &'a [LineSpan],
}

/// R57: the find bar's state while it highlights (`open && !query.is_empty()`).
pub struct Find<'a> {
    pub query: &'a str,
    pub current: Option<&'a Match>,
}

/// One file's row renderer.
pub struct Rows<'a, S> {
    pub file: &'a FileKey,
    /// the shown hunks (after `only`)
    pub hunks: &'a [&'a Hunk],
    /// `split_rows` per shown hunk in split; ignored in unified
    pub splits: &'a [Vec<SplitRow>],
    pub layout: Layout,
    /// the page column width (R23); pins the chrome and the marker slot (R24)
    pub col_w: f32,
    /// unified code wraps at the column (split always does, R13)
    pub wrap: bool,
    /// `whole_here` (R19): hunk tops are 0 px markers
    pub whole: bool,
    pub gaps: Option<&'a Gaps>,
    pub notes: &'a [GuideNote],
    pub ask: Option<Chats<'a, S>>,
    pub find: Option<Find<'a>>,
    /// `DiffViewState.flashes` (R34)
    pub flashes: &'a HashMap<RowAddr, Instant>,
    pub now: Instant,
    pub hooks: Hooks,
}

/// R14 / R35: one line cell's interaction state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct St {
    pub picked: bool,
    pub added: bool,
    pub cursor: bool,
    /// nothing is picked in this file (the old `.unpicked`): hover styles apply
    pub unpicked: bool,
}

/// R69: what a line cell is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub row: Color,
    pub gutter: Color,
    /// overlay while the gutter is hovered (unpicked only)
    pub gutter_hover: Option<Color>,
    pub number: Color,
    /// `(colour, dashed)`: the 3 px change bar
    pub bar: Option<(Color, bool)>,
    /// the 1 px `fg` line on the gutter's left edge
    pub cursor_line: bool,
    /// code opacity (.5 reformatted)
    pub code_opacity: f32,
}

/// `color-mix` of a translucent wash over an opaque base.
fn over(top: Color, base: Color) -> Color {
    mix_oklab(top.alpha(1.0), top.a * 100.0, base)
}

/// R69: the colour states of a line cell.
pub fn paint(th: &Theme, line: &DiffLine, st: St) -> Paint {
    let kind = line.kind;
    let (gut, num, bar, tint) = match kind {
        LineKind::Ctx => (th.surface, th.faint, None, th.surface),
        LineKind::Add if line.reformatted => (th.add_quiet, th.add_number, None, th.surface),
        LineKind::Del if line.reformatted => (th.del_quiet, th.del_number, None, th.surface),
        LineKind::Add => (th.add_gutter, th.add_number, Some((th.add, false)), th.add_bg),
        LineKind::Del => (th.del_gutter, th.del_number, Some((th.del, true)), th.del_bg),
    };
    let plain = kind == LineKind::Ctx;
    let base = if plain { th.surface } else { gut };
    // gutter mix(fg N%, base): (plain %, add/del %)
    let gutter_mix = |p: f32, c: f32| mix_oklab(th.fg, if plain { p } else { c }, base);
    let (gutter, number) = if st.cursor {
        (gutter_mix(16.0, 14.0), th.fg)
    } else if st.picked || st.added {
        (gutter_mix(10.0, 8.0), th.fg)
    } else {
        (gut, num)
    };
    let mut row = if tinted(line) { tint } else { th.surface };
    let mut gutter = gutter;
    if st.picked {
        row = over(th.ink_wash, row);
        gutter = over(th.ink_wash, gutter);
    }
    let hover = st.unpicked && !st.picked && !st.cursor;
    Paint {
        row,
        gutter,
        gutter_hover: hover.then(|| alpha(th.fg, 4.0)),
        number,
        bar,
        cursor_line: st.cursor,
        code_opacity: if line.reformatted { 0.5 } else { 1.0 },
    }
}

/// R71: the marker line's colour by status (live is `ink-mark-seen` under a moving highlight).
pub fn mark_color(th: &Theme, s: Status) -> Color {
    match s {
        Status::Unread => th.ink_mark,
        Status::Seen | Status::Live => th.ink_mark_seen,
        Status::Error => alpha(th.del, 60.0),
    }
}

/// R46 mark key: `"{hunk}:{i}"`, split `"{hunk}:{i}:{side}"`.
pub fn mark_key(hunk: &str, i: usize, side: Option<Side>) -> String {
    match side {
        Some(s) => format!("{hunk}:{i}:{}", side_str(s)),
        None => format!("{hunk}:{i}"),
    }
}

/// R53 occurrences as byte ranges: `find::occurrences` starts, each spanning the query's char count.
fn occurrences(text: &str, query: &str) -> Vec<Range<usize>> {
    let n = query.chars().count();
    find::occurrences(text, query)
        .into_iter()
        .map(|b| b..b + text[b..].char_indices().nth(n).map_or(text.len() - b, |(e, _)| e))
        .collect()
}

/// What a code text draws: the tab-expanded text (R16), the `rich` spans (tokens + novel overlay, R15)
/// and the paint-only highlights (find, R57), all on the expanded offsets.
pub struct Code {
    pub text: String,
    pub spans: Vec<Span>,
    pub highlights: Vec<(Range<usize>, Color)>,
}

/// R15 / R16 / R57. `novel`: paint `line.spans` (hunk lines; gap lines have none). `found`: find
/// ranges with "is current".
pub fn code(th: &Theme, line: &DiffLine, novel: bool, found: &[(Range<usize>, bool)]) -> Code {
    let mut ranges: Vec<(usize, usize)> = line.tokens.iter().map(|t| (t.start as usize, t.end as usize)).collect();
    let spans = line.spans.as_deref().filter(|_| novel).unwrap_or(&[]);
    ranges.extend(spans.iter().map(|&(a, b)| (a as usize, b as usize)));
    ranges.extend(found.iter().map(|(r, _)| (r.start, r.end)));
    let (shown, at) = super::model::expand_tabs(&line.text, &ranges);
    let (tok, rest) = at.split_at(line.tokens.len());
    let (nov, fnd) = rest.split_at(spans.len());
    let mut out: Vec<Span> = Vec::with_capacity(tok.len() + nov.len());
    for (tk, &(a, b)) in line.tokens.iter().zip(tok) {
        let st = th.token(tk.ty);
        let mut sp = Span::new(a, b);
        if let Some(c) = st.color {
            sp = sp.color(c);
        }
        if st.bold {
            sp = sp.bold();
        }
        if st.italic {
            sp = sp.italic();
        }
        if st.underline {
            sp = sp.underline(st.color.unwrap_or(th.fg));
        }
        // ponytail: Rune's Span has no strike; no syntax theme strikes code tokens today.
        out.push(sp);
    }
    let novel_bg = if line.kind == LineKind::Del {
        th.del_novel
    } else {
        th.add_novel
    };
    // zero-width spans draw nothing (R15) but still untint the row (`tinted`)
    out.extend(
        nov.iter()
            .filter(|(a, b)| a < b)
            .map(|&(a, b)| Span::new(a, b).bg(novel_bg, 0.0)),
    );
    let mut highlights: Vec<(Range<usize>, Color)> = Vec::with_capacity(fnd.len() * 2);
    for ((_, cur), &(a, b)) in found.iter().zip(fnd) {
        highlights.push((a..b, alpha(th.r#mod, 30.0)));
        if *cur {
            highlights.push((a..b, alpha(th.r#mod, 70.0)));
        }
    }
    Code {
        text: shown,
        spans: out,
        highlights,
    }
}

/// R70 / SP-ROWS R9: 45° stripes (`(x − y) mod 10 < 2.5` in `subtle` over `surface`) in a clipped
/// canvas; `h` may exceed the cell (a wrapped partner), the clip cuts it.
pub fn hatch(w: f32, h: f32, subtle: Color, surface: Color) -> El {
    let mut sh = Shape::new();
    let mut x = -(h / 10.0).ceil() * 10.0;
    while x < w {
        sh = sh.fill(vec![[x, 0.0], [x + 2.5, 0.0], [x + 2.5 + h, h], [x + h, h]], subtle);
        x += 10.0;
    }
    el().fill(surface)
        .clip_rounded(0.0)
        .child(canvas(sh).size(w + h, h).absolute(0.0, 0.0))
}

/// Tall enough for any wrapped row we draw marks next to; the cell's clip cuts the rest.
const TALL: f32 = 400.0;

/// R69: the 3 px bar overlapping the gutter's right edge; dashed (1 on, 1 off) for removals.
pub(crate) fn bar(gutter_w: f32, color: Color, dashed: bool) -> El {
    let b = el().w(3.0).h_full().absolute(gutter_w - 2.0, 0.0);
    if !dashed {
        return b.fill(color);
    }
    let mut sh = Shape::new();
    for i in 0..(TALL / 2.0) as usize {
        let y = i as f32 * 2.0;
        sh = sh.fill(vec![[0.0, y], [3.0, y], [3.0, y + 1.0], [0.0, y + 1.0]], color);
    }
    b.clip_rounded(0.0).child(canvas(sh).size(3.0, TALL).absolute(0.0, 0.0))
}

/// R71: the dotted line: a 2 px dot every 5 px, phase-locked to the list (rows are 20 px tall).
fn dots(color: Color) -> El {
    let mut sh = Shape::new();
    for i in 0..(TALL / 5.0) as usize {
        let y = i as f32 * 5.0;
        sh = sh.fill(vec![[0.0, y], [2.0, y], [2.0, y + 2.0], [0.0, y + 2.0]], color);
    }
    el().w(2.0)
        .h_full()
        .absolute(SLOT - 5.0 - 2.0, 0.0)
        .clip_rounded(0.0)
        .child(canvas(sh).size(2.0, TALL).absolute(0.0, 0.0))
}

pub(crate) fn number(n: Option<u32>, color: Color) -> El {
    row()
        .w(NUM_W)
        .h_full()
        .pr(8.0)
        .justify_end()
        .items_start()
        .child(text(n.map_or(String::new(), |n| n.to_string())).font(NUM).color(color))
}

/// A 1 px vertical rule.
fn rule(color: Color) -> El {
    el().w(1.0).h_full().fill(color)
}

impl<S: 'static> Rows<'_, S> {
    /// The El of a body row; None for the rows WP3 builds (`Header`, `Unplaced`, `End`).
    pub fn item(&self, item: &RowItem) -> Option<El> {
        Some(match item {
            RowItem::Message(m) => self.message(m),
            RowItem::Gap { before, n } => self.gap(*before, *n),
            RowItem::Note { hunk, n } => self.note(*hunk, *n),
            RowItem::HunkTop { hunk } => self.hunk_top(*hunk),
            RowItem::Line { hunk, row } => self.line(*hunk, *row),
            RowItem::Header | RowItem::Unplaced | RowItem::End => return None,
        })
    }

    /// Pinned, column-wide chrome (R24 A).
    fn chrome(&self) -> El {
        col().w(self.col_w).sticky_left(0.0)
    }

    /// R8 messages and the R19 whole-file banner.
    pub fn message(&self, m: &Msg) -> El {
        let th = t();
        let body = |s: &str| text(s).font(ty::UI).color(th.muted);
        match m {
            Msg::Binary => self
                .chrome()
                .px(16.0)
                .py(24.0)
                .items_center()
                .child(body("Binary file not shown")),
            Msg::NoChanges => self
                .chrome()
                .px(16.0)
                .py(24.0)
                .items_center()
                .child(body("No content changes")),
            Msg::WholeError(e) => self
                .chrome()
                .child(col().px(16.0).py(8.0).child(body(e)))
                .child(el().w_full().h(1.0).fill(th.line)),
        }
    }

    /// R10: the 28 px `@@` bar, or a 0 px marker while the whole file shows.
    pub fn hunk_top(&self, h: usize) -> El {
        if self.whole {
            return el().w(self.col_w).h(0.0);
        }
        let th = t();
        let hunk = self.hunks[h];
        let at = format!(
            "@@ -{},{} +{},{} @@",
            hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
        );
        let pl = if self.layout == Layout::Split { 68.0 } else { 116.0 };
        let mut bar = row()
            .w(self.col_w)
            .h(HUNK_TOP_H)
            .pl(pl)
            .items_center()
            .fill(th.subtle)
            .sticky_left(0.0)
            .child(text(at).font(HUNK_FONT).color(alpha(th.accent, 80.0)));
        let section = hunk.section.trim();
        if !section.is_empty() {
            bar = bar.child(
                text(section)
                    .font(HUNK_FONT)
                    .color(th.muted)
                    .pl(12.0)
                    .pr(24.0)
                    .shrink()
                    .min_w(0.0)
                    .truncate(),
            );
        }
        if h > 0 {
            bar = bar.child(rule_h(th.line, self.col_w));
        }
        bar
    }

    /// R11: a guide note.
    pub fn note(&self, h: usize, n: usize) -> El {
        let th = t();
        let hunk = self.hunks[h];
        let Some(note) = self.notes.iter().filter(|x| x.hunk == hunk.id).nth(n) else {
            return el();
        };
        let lead = self.gaps.and_then(|g| g.before.get(h)).is_some_and(|v| !v.is_empty());
        let mut box_ = row()
            .key(format!("{}/note/{}/{n}", self.file, hunk.id))
            .w(self.col_w)
            .px(16.0)
            .py(10.0)
            .gap(10.0)
            .items_start()
            .fill(over(alpha(th.accent, 6.0), th.surface))
            .sticky_left(0.0)
            .child(el().w(2.0).h_full().fill(th.accent).absolute(0.0, 0.0))
            .child(el().mt(2.0).child(icon(Icon::Info, 14.0, th.accent)))
            .child(
                text(&note.text)
                    .font(NOTE_FONT)
                    .color(th.fg)
                    .wrap()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            );
        if h > 0 || lead || n > 0 {
            box_ = box_.child(rule_h(th.line, self.col_w));
        }
        box_
    }

    /// R19: a whole-file context line (no tint, address, picking, slot or find).
    pub fn gap(&self, before: Option<usize>, n: usize) -> El {
        let th = t();
        let Some(line) = self.gaps.and_then(|g| match before {
            Some(h) => g.before.get(h).and_then(|v| v.get(n)),
            None => g.after.get(n),
        }) else {
            return el();
        };
        let at = before.map_or("after".to_owned(), |h| h.to_string());
        let key = |side: Option<Side>| match side {
            Some(s) => format!("{}/gapcode/{at}/{n}/{}", self.file, side_str(s)),
            None => format!("{}/gapcode/{at}/{n}", self.file),
        };
        let c = code(&th, line, false, &[]);
        let code_el = |side: Option<Side>, pr: f32| {
            let e = rich(c.text.clone(), c.spans.clone())
                .key(key(side))
                .font(ty::CODE)
                .color(th.fg)
                .pl(12.0)
                .pr(pr);
            if side.is_some() || self.wrap {
                e.wrap_anywhere().grow(1.0).shrink().min_w(0.0)
            } else {
                e
            }
        };
        let gutter = |w: f32, nums: Vec<Option<u32>>| {
            let mut g = row().w(w).fill(th.surface).items_start();
            for x in nums {
                g = g.child(number(x, th.faint));
            }
            g.child(rule(th.line).absolute(w - 1.0, 0.0))
        };
        match self.layout {
            Layout::Unified => row()
                .w_full()
                .fill(th.surface)
                .items_stretch()
                .child(gutter(GUTTER, vec![line.old, line.new]).sticky_left(0.0))
                .child(code_el(None, 32.0)),
            Layout::Split => {
                let cell = |side: Side, num| {
                    row()
                        .w_frac(0.5)
                        .items_stretch()
                        .child(gutter(NUM_W, vec![num]))
                        .child(code_el(Some(side), 16.0))
                };
                row()
                    .w_full()
                    .fill(th.surface)
                    .items_stretch()
                    .child(cell(Side::Old, line.old).child(rule(th.line)))
                    .child(cell(Side::New, line.new))
            }
        }
    }

    fn state(&self, hunk: &str, i: usize, line: &DiffLine, side: Option<Side>) -> St {
        let Some(a) = &self.ask else {
            return St {
                unpicked: true,
                ..St::default()
            };
        };
        let hit = |s: &LineSpan| s.hunk == hunk && in_span(s, i as u32, line, side);
        let picked = a.picked.is_some_and(hit);
        St {
            picked,
            added: !picked && a.adding.iter().any(hit),
            cursor: a.threads.cursor.as_ref().is_some_and(|c| {
                c.hunk == hunk && c.head == i && side.is_none_or(|s| c.side.unwrap_or(Side::New) == s)
            }),
            unpicked: a.picked.is_none(),
        }
    }

    /// R36: hover styles only while nothing is picked in this file.
    fn unpicked(&self) -> bool {
        self.ask.as_ref().is_none_or(|a| a.picked.is_none())
    }

    /// R12 / R13: a line row (unified line or split row).
    pub fn line(&self, h: usize, r: usize) -> El {
        let th = t();
        let hunk = self.hunks[h];
        match self.layout {
            Layout::Unified => {
                let Some(line) = hunk.lines.get(r) else { return el() };
                let cell = self.cell(&th, hunk, r, line, None);
                let mut out = row()
                    .w_full()
                    .fill(cell.paint.row)
                    .items_stretch()
                    .child(cell.gutter.sticky_left(0.0))
                    .child(match self.wrap {
                        true => cell.code.grow(1.0).shrink().min_w(0.0),
                        false => cell.code,
                    });
                if let Some(slot) = cell.slot {
                    // SP-ROWS R7: at the column's visible right edge (`sticky_left` is a no-op without sideways scroll)
                    let x = self.col_w - SLOT - 1.0;
                    out = out.child(slot.absolute(x, 0.0).sticky_left(x));
                }
                if self.unpicked() {
                    out = out.hover_group();
                }
                out
            }
            Layout::Split => {
                let Some(sr) = self.splits.get(h).and_then(|s| s.get(r)) else {
                    return el();
                };
                let half = self.col_w / 2.0;
                // the filler's stripes must cover a wrapped partner: estimate its wrapped height
                let tall = |i: Option<usize>| {
                    let chars = i.and_then(|i| hunk.lines.get(i)).map_or(0, |l| l.text.chars().count()) as f32;
                    let per = ((half - NUM_W - 28.0 - SLOT) / 7.6).max(1.0);
                    ((chars / per).ceil().max(1.0) * ROW_H).min(TALL)
                };
                let side = |i: Option<usize>, s: Side, other: Option<usize>| match i
                    .and_then(|i| hunk.lines.get(i).map(|l| (i, l)))
                {
                    Some((i, line)) => {
                        let c = self.cell(&th, hunk, i, line, Some(s));
                        let mut cell = row()
                            .w_frac(0.5)
                            .fill(c.paint.row)
                            .items_stretch()
                            .child(c.gutter)
                            .child(c.code.grow(1.0).shrink().min_w(0.0));
                        if let Some(slot) = c.slot {
                            cell = cell.child(slot);
                        }
                        if self.unpicked() {
                            cell = cell.hover_group();
                        }
                        cell
                    }
                    None => hatch(half, tall(other), th.subtle, th.surface)
                        .key("filler")
                        .w_frac(0.5),
                };
                row()
                    .w_full()
                    .items_stretch()
                    .child(side(sr.left, Side::Old, sr.right).child(rule(th.line).absolute(half - 1.0, 0.0)))
                    .child(side(sr.right, Side::New, sr.left))
            }
        }
    }

    /// One line cell: gutter, code and (with threads) the marker slot.
    fn cell(&self, th: &Theme, hunk: &Hunk, i: usize, line: &DiffLine, side: Option<Side>) -> Cell {
        let st = self.state(&hunk.id, i, line, side);
        let mut p = paint(th, line, st);
        let addr = RowAddr {
            file: self.file.clone(),
            hunk: hunk.id.clone(),
            index: i,
            side,
        };
        let flash = self
            .flashes
            .get(&addr)
            .or_else(|| {
                side.and(self.flashes.get(&RowAddr {
                    side: None,
                    ..addr.clone()
                }))
            })
            .and_then(|at| flash_overlay(*at, self.now));
        if let Some(f) = flash {
            p.row = over(f, p.row);
            p.gutter = over(f, p.gutter);
        }
        let key = mark_key(&hunk.id, i, side);

        // gutter (R12/R13, R69, R72)
        let gw = if side.is_some() { NUM_W } else { GUTTER };
        let nums = match side {
            None => vec![line.old, line.new],
            Some(Side::Old) => vec![line.old],
            Some(Side::New) => vec![line.new],
        };
        let mut g = row().w(gw).fill(p.gutter).items_start();
        if let Some(c) = p.gutter_hover {
            g = g.hover(c);
        }
        for n in nums {
            let mut num = number(n, p.number);
            if p.gutter_hover.is_some() && line.kind == LineKind::Ctx {
                num = num.group_color(th.muted);
            }
            g = g.child(num);
        }
        g = g.child(rule(th.line).absolute(gw - 1.0, 0.0));
        if let Some((c, dashed)) = p.bar {
            g = g.child(bar(gw, c, dashed));
        }
        if p.cursor_line {
            g = g.child(rule(th.fg).absolute(0.0, 0.0));
        }
        let review = self.hooks.review.as_ref().and_then(|f| f(&key));
        let bubble = review.as_ref().is_some_and(|r| r.1);
        if let Some((e, _)) = review {
            g = g.child(e.absolute(0.0, 0.0));
        }
        if let Some(a) = &self.ask {
            g = g
                .help("Drag to pick lines to ask AI about, shift-click to extend")
                .cursor(Cursor::Pointer);
            if let Some(&d) = a.drafts.get(&key) {
                g = g.child(
                    self.draft(th, a, d, p.gutter)
                        .absolute(if bubble { 24.0 } else { 4.0 }, 3.0),
                );
            }
        }
        if let Some(f) = &self.hooks.gutter {
            g = f(g, &addr);
        }

        // code (R15, R16, R57)
        let found: Vec<(Range<usize>, bool)> = self
            .find
            .as_ref()
            .map(|f| {
                occurrences(&line.text, f.query)
                    .into_iter()
                    .enumerate()
                    .map(|(nth, r)| {
                        let cur = f
                            .current
                            .is_some_and(|m| m.file == *self.file && m.hunk == hunk.id && m.index == i && m.nth == nth);
                        (r, cur)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let c = code(th, line, true, &found);
        let mut code_el = rich(c.text, c.spans)
            .key(addr.code_key())
            .font(ty::CODE)
            .color(th.fg)
            .opacity(p.code_opacity)
            .pl(12.0)
            .pr(if side.is_some() { 16.0 } else { 32.0 })
            .text_highlights(
                c.highlights
                    .into_iter()
                    .map(|(r, col)| TextHighlight::new(r, col).pad(1.0)),
            );
        if side.is_some() || self.wrap {
            // R13: split code wraps at any character, and unified code when asked to
            code_el = code_el.wrap_anywhere().shrink().min_w(0.0);
        }
        if let Some(f) = &self.hooks.code {
            code_el = f(code_el, &addr);
        }
        if line.reformatted {
            code_el = code_el.help("Reformatted, nothing in this line is new");
        }
        let code_el = if line.no_newline {
            row().items_start().grow(1.0).min_w(0.0).child(code_el.shrink()).child(
                text("no newline")
                    .font(NO_NL)
                    .color(th.faint)
                    .ml(8.0)
                    .selectable(false)
                    .help("No newline at end of file"),
            )
        } else {
            code_el
        };

        // marker slot (R71), threads only
        let slot = self.ask.as_ref().map(|a| self.slot(th, a, &key, st, p.gutter));
        Cell {
            paint: p,
            gutter: g,
            code: code_el,
            slot,
        }
    }

    /// R71: the 14 px marker slot: the question line, the dotted pick line, the dot.
    fn slot(&self, th: &Theme, a: &Chats<'_, S>, key: &str, st: St, _gutter: Color) -> El {
        let mut s = el().key("mk").w(SLOT).h_full();
        match a.marks.get(key) {
            Some(m) => {
                let (top, bottom) = (if m.first { 3.0 } else { 0.0 }, if m.last { 3.0 } else { 0.0 });
                let mut line = el().w(2.0).h_full().fill(mark_color(th, m.status)).corners([
                    if m.first { 1.0 } else { 0.0 },
                    if m.first { 1.0 } else { 0.0 },
                    if m.last { 1.0 } else { 0.0 },
                    if m.last { 1.0 } else { 0.0 },
                ]);
                if m.status == Status::Live {
                    // a 40 px-period ink highlight moving down 40 px per 1.1 s
                    let clear = th.ink.alpha(0.0);
                    line = line.clip_rounded(0.0).child(
                        el().w(2.0)
                            .h(80.0)
                            .absolute(0.0, 0.0)
                            .linear_gradient(
                                std::f32::consts::PI,
                                [(0.0, clear), (0.25, th.ink), (0.5, clear), (0.75, th.ink), (1.0, clear)],
                            )
                            .looping(LoopSpec::slide(1.1, [0.0, -40.0], [0.0, 0.0]).easing(rune::Easing::LINEAR)),
                    );
                }
                // inset 3 px on the first / last line: the slot's padding shortens the full-height line
                s = s.child(
                    col()
                        .w(2.0)
                        .h_full()
                        .absolute(SLOT - 5.0 - 2.0, 0.0)
                        .pt(top)
                        .pb(bottom)
                        .child(line),
                );
                if let Some(id) = &m.dot {
                    s = s.child(self.dot(th, a, id, m.status));
                }
            }
            None if st.picked => s = s.child(dots(th.ink_soft)),
            None if st.unpicked => s = s.child(dots(th.ink_soft).group_opacity(0.0, 0.5)),
            None => {}
        }
        s
    }

    /// R71 dot + R49 interactions: 300 ms hover → `threads.peek`, leave → None, click → `open_lens`.
    fn dot(&self, th: &Theme, a: &Chats<'_, S>, id: &str, status: Status) -> El {
        let key = format!("{}/dot/{id}", self.file);
        let label = a
            .threads
            .list
            .iter()
            .find(|t| t.id == id)
            .map_or(String::new(), |t| t.anchor.label.clone());
        let (fill, ring) = match status {
            Status::Unread | Status::Live => (th.ink, None),
            Status::Seen => (th.surface, Some(th.ink_mark)),
            Status::Error => (th.del, None),
        };
        let mut inner = el().size(8.0, 8.0).radius(4.0).fill(fill);
        if let Some(c) = ring {
            inner = inner.border(2.0, c);
        }
        let mut disc = el()
            .size(12.0, 12.0)
            .radius(6.0)
            .fill(th.surface)
            .items_center()
            .justify_center()
            .child(inner);
        if status == Status::Live {
            // ponytail: the ring's 2 → 5 px grow is an opacity pulse of a 5 px ink-soft halo
            disc = disc.child(
                el().size(18.0, 18.0)
                    .radius(9.0)
                    .border(5.0, alpha(th.ink_soft, 50.0))
                    .absolute(-3.0, -3.0)
                    .looping(LoopSpec::opacity(1.2, 0.0, 0.0, 1.0)),
            );
        }
        // the rect `peek` anchors to: where the frame drew the dot, stuck slot included (SP-POP), which Rune
        // writes without a commit; a layout read here would run the view on every frame of a scroll
        let at = Live::new([f32::NAN; 4]);
        let lens = a.lens;
        let (open_id, peek_id) = (id.to_owned(), id.to_owned());
        el().key(key)
            .size(16.0, 16.0)
            .absolute(SLOT + 2.0 - 16.0, 2.0)
            .items_center()
            .justify_center()
            .role("button")
            .label(format!("Open the question about {label}"))
            .cursor(Cursor::Pointer)
            .child(disc)
            .drawn_rect_into(&at)
            .on_press(move |s: &mut S| (lens.1)(s).open_lens(&open_id))
            .hover_delays(Duration::from_millis(300), Duration::ZERO)
            .on_hover_change(move |s: &mut S, on: bool, _tx| {
                let th = (lens.1)(s);
                let [x, y, ..] = at.get();
                th.peek = match on {
                    true if !x.is_nan() => Some(Peek {
                        id: peek_id.clone(),
                        x,
                        y,
                    }),
                    true => return, // not drawn yet: nothing to anchor to
                    false => None,
                };
            })
    }

    /// R52 / R72: the "Draft" button of an unsent draft on its last line.
    fn draft(&self, th: &Theme, a: &Chats<'_, S>, d: usize, gutter: Color) -> El {
        let first = a
            .threads
            .drafts
            .get(d)
            .map_or("", |x| x.text.trim().lines().next().unwrap_or(""))
            .to_owned();
        let lens = a.lens;
        el().h(14.0)
            .px(3.0)
            .items_center()
            .corners([5.0, 5.0, 5.0, 1.5])
            .fill(gutter)
            .border(1.0, alpha(th.fg, 30.0))
            .press_scale(0.94)
            .role("button")
            .label(format!("Your comment, not sent: {first}"))
            .help(format!("Not sent: {first}"))
            .child(text("Draft").font(DRAFT_FONT).color(th.muted).group_color(th.fg))
            .hover_group()
            .on_press(move |s: &mut S| {
                let t = (lens.1)(s);
                if let Some(draft) = t.drafts.get(d).cloned() {
                    t.reopen(&draft);
                }
            })
    }
}

struct Cell {
    paint: Paint,
    gutter: El,
    code: El,
    slot: Option<El>,
}

/// A 1 px horizontal rule across `w` at the top of its parent.
fn rule_h(color: Color, w: f32) -> El {
    el().w(w).h(1.0).fill(color).absolute(0.0, 0.0)
}

#[cfg(test)]
mod tests;
