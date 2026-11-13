//! owner: D4-WP7b — 40 §7.5: GuideView chrome
//! The sidebar, rail, intro card, step title bar, step column, badges, review buttons, file rows, the
//! reviewed and step-file prefs, j/k/Esc and the description popover. The main column, its rows and what is
//! tracked from their tops are D4-WP7a's (`view_rows.rs`), built from the pieces here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Arc;
use std::time::Duration;

use rune::{Cx, El, LoopSpec, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_core::json::now_ms;
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{
    DiffFile, Guide, GuideSection, KINDS, Layout, LineStats, ReviewThread, SectionKind, StepChip, Width, columns_of,
    line_stats, order_sections, time_ago,
};
use sloppy_diff::path::{display_path, split_path};

use super::job::Action;
use super::view_rows::{go_to, go_to_file, read_into};
use crate::AppState;
use crate::ui::chat::{MarkdownOpts, markdown, model_markdown};
use crate::ui::chats::Threads;
use crate::ui::shell::sidebar::rail_tip;
use crate::ui::shell::{SidebarProps, diff_width, sidebar_layout};
use crate::ui::visual::icons::icon_sw;
use crate::ui::visual::primitives::button::hover_border;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{
    Depth, Icon, Look, Radius, Size, Variant, alpha, button, icon, status_badge, step_chip, t, ty,
};

mod sidebar;
mod steps;

use self::sidebar::*;
pub(crate) use self::steps::*;

pub struct GuideViewProps<'a> {
    /// prepared (`prepare_guide`)
    pub guide: &'a Guide,
    pub files: Arc<Vec<DiffFile>>,
    /// default `HEADER + 44 = 136`
    pub sticky_top: f32,
    pub panel_top: f32,
    pub toolbar: Option<El>,
    pub layout: Layout,
    pub virtualize: bool,
    pub threads: Option<&'a Threads>,
    pub review: &'a [ReviewThread],
    pub on_regenerate: Action,
    /// the docked chat panel
    pub panel: Option<El>,
    /// two-way: the page's stored panel width
    pub panel_width: fn(&mut AppState) -> &mut Option<f32>,
    pub on_panel_close: Action,
}

/// SidebarLayout's default `size_key`; GuideView passes none, as the old one did.
pub(crate) const SIZE_KEY: &str = "sidebar-width";
/// The main column's scroll viewport (40 §7.5 host item 1).
pub(crate) const ROWS: &str = "guide-rows";

const NUM_11: TextStyle = TextStyle::new(11.0, 500.0).features(ty::TNUM).lh(16.5);
const NUM_10: TextStyle = TextStyle::new(10.0, 500.0).features(ty::TNUM).lh(15.0);
const MONO_10: TextStyle = TextStyle::new(10.5, 400.0).mono().features(ty::TNUM).lh(15.75);
const MONO_11: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(17.25);
const MEDIUM_12: TextStyle = TextStyle::new(12.0, 500.0).lh(18.0);

/// `AppState.guide.view`, keyed per range (02 §4.4): reviewed marks, step files, open description (40 §7.5).
/// The marks and step files live in prefs only, read on every build, so nothing here goes stale.
#[derive(Default)]
pub struct GuideViewState {
    /// None = the global `prefs()`
    prefs: Option<&'static Prefs>,
    /// the guide key the scroll tracking below belongs to
    key: String,
    /// steps whose description has scrolled up under their bar
    pub past: HashSet<String>,
    /// the step being read (D1-R124 over the lead rows' tops)
    pub reading: Option<String>,
    /// the step whose description is open over its diffs
    pub described: Option<String>,
    /// opened by hovering, so the click that usually follows keeps it open
    by_hover: bool,
}

impl GuideViewState {
    pub fn with_prefs(prefs: &'static Prefs) -> GuideViewState {
        GuideViewState {
            prefs: Some(prefs),
            ..GuideViewState::default()
        }
    }

    pub(crate) fn prefs(&self) -> &'static Prefs {
        self.prefs.unwrap_or_else(sloppy_core::prefs::prefs)
    }

    /// Forgets what was tracked for another guide.
    pub(crate) fn track(&mut self, key: &str) {
        if self.key != key {
            *self = GuideViewState {
                prefs: self.prefs,
                key: key.to_owned(),
                ..GuideViewState::default()
            };
        }
    }
}

/// One step's hunks in one file, in the step's order (40 §7.5 `groups`).
pub struct Group<'a> {
    pub file: &'a DiffFile,
    pub ids: Vec<String>,
}

/// What 40 §7.5 derives from the guide, the files and the two prefs.
pub struct Model<'a> {
    pub guide: &'a Guide,
    /// `order_sections(guide.sections)`
    pub sections: Vec<GuideSection>,
    /// `"<repo>:<start>..<stop>:<createdAt>"`
    pub key: String,
    hunk_file: HashMap<&'a str, &'a DiffFile>,
    pub(crate) reviewed: Vec<String>,
    lists: BTreeMap<String, bool>,
}

fn reviewed_key(guide_key: &str) -> String {
    format!("sloppy-diff:reviewed:{guide_key}")
}

fn lists_key(guide_key: &str) -> String {
    format!("sloppy-diff:step-files:{guide_key}")
}

/// The section's lead row (host item 2), its scroll target.
pub fn lead_key(id: &str) -> String {
    format!("step-{id}")
}

/// A file in a step: the FileDiff anchor, scrolled to from file rows and step chips.
pub fn anchor(section: &str, file: &str) -> String {
    format!("{section}-{file}")
}

impl<'a> Model<'a> {
    pub fn new(guide: &'a Guide, files: &'a [DiffFile], prefs: &Prefs) -> Model<'a> {
        let key = format!("{}:{}..{}:{}", guide.repo, guide.start, guide.stop, guide.created_at);
        Model {
            guide,
            sections: order_sections(&guide.sections),
            hunk_file: files
                .iter()
                .flat_map(|f| f.hunks.iter().map(move |h| (h.id.as_str(), f)))
                .collect(),
            reviewed: prefs.get(&reviewed_key(&key)).unwrap_or_default(),
            lists: prefs.get(&lists_key(&key)).unwrap_or_default(),
            key,
        }
    }

    /// 1-based position in reading order.
    pub fn number(&self, id: &str) -> usize {
        self.sections.iter().position(|s| s.id == id).map_or(0, |i| i + 1)
    }

    /// Files in first-mention order; unknown ids are skipped.
    pub fn groups(&self, s: &GuideSection) -> Vec<Group<'a>> {
        let mut out: Vec<Group<'a>> = Vec::new();
        for id in &s.hunks {
            let Some(&file) = self.hunk_file.get(id.as_str()) else {
                continue;
            };
            match out.iter_mut().find(|g| g.file.id == file.id) {
                Some(g) => g.ids.push(id.clone()),
                None => out.push(Group {
                    file,
                    ids: vec![id.clone()],
                }),
            }
        }
        out
    }

    /// The other steps `file` is read in, to jump to it there.
    pub fn also(&self, s: &GuideSection, file: &DiffFile) -> Vec<StepChip> {
        // ponytail: groups() per section per file row, O(sections²); a file_steps map if guides grow large
        self.sections
            .iter()
            .filter(|o| o.id != s.id && self.groups(o).iter().any(|g| g.file.id == file.id))
            .map(|o| StepChip {
                n: self.number(&o.id) as u32,
                title: o.title.clone(),
                target: anchor(&o.id, &file.id),
                done: self.is_reviewed(o),
            })
            .collect()
    }

    pub fn counts(&self, s: &GuideSection) -> LineStats {
        let mut c = LineStats::default();
        for id in &s.hunks {
            if let Some(h) = self
                .hunk_file
                .get(id.as_str())
                .and_then(|f| f.hunks.iter().find(|h| &h.id == id))
            {
                let one = line_stats(std::slice::from_ref(h));
                c.additions += one.additions;
                c.deletions += one.deletions;
            }
        }
        c
    }

    /// A whole step's mark, from before files were reviewed one by one.
    fn step_mark(s: &GuideSection) -> String {
        format!("{} {}", s.id, s.hunks.join(" "))
    }

    /// A file is reviewed in a step with the hunks it had there then.
    fn file_mark(s: &GuideSection, g: &Group) -> String {
        format!("{}/{} {}", s.id, g.file.id, g.ids.join(" "))
    }

    pub fn is_file_reviewed(&self, s: &GuideSection, g: &Group) -> bool {
        self.reviewed.contains(&Self::file_mark(s, g)) || self.reviewed.contains(&Self::step_mark(s))
    }

    /// A step is reviewed once all of its files are.
    pub fn is_reviewed(&self, s: &GuideSection) -> bool {
        let all = self.groups(s);
        self.reviewed.contains(&Self::step_mark(s))
            || (!all.is_empty() && all.iter().all(|g| self.is_file_reviewed(s, g)))
    }

    /// Each step's files in the sidebar, open until it's reviewed unless the reader said otherwise.
    pub fn listed(&self, s: &GuideSection) -> bool {
        self.lists.get(&s.id).copied().unwrap_or_else(|| !self.is_reviewed(s))
    }

    /// `round(progress · n)`: the reviewed steps.
    pub fn done(&self) -> usize {
        self.sections.iter().filter(|s| self.is_reviewed(s)).count()
    }

    /// The `set_reviewed(s, groups, on)` to run on press.
    pub(crate) fn mark(&self, s: &GuideSection, groups: &[Group], on: bool) -> Mark {
        Mark {
            key: reviewed_key(&self.key),
            step: Self::step_mark(s),
            all: self.groups(s).iter().map(|g| Self::file_mark(s, g)).collect(),
            marks: groups.iter().map(|g| Self::file_mark(s, g)).collect(),
            on,
        }
    }
}

/// A `set_reviewed` with everything it needs, so a handler doesn't hold the model.
pub(crate) struct Mark {
    key: String,
    step: String,
    all: Vec<String>,
    marks: Vec<String>,
    on: bool,
}

/// 40 §7.5 `set_reviewed` over the stored marks: a whole step's mark is spread over its files first, so
/// one can be taken back; then `marks` go, and come back at the end when `on`.
pub fn set_marks(reviewed: &mut Vec<String>, step: &str, all: &[String], marks: &[String], on: bool) {
    if reviewed.iter().any(|r| r == step) {
        reviewed.retain(|r| r != step);
        reviewed.extend(all.iter().cloned());
    }
    reviewed.retain(|r| !marks.contains(r));
    if on {
        reviewed.extend(marks.iter().cloned());
    }
}

pub(crate) fn apply(s: &mut AppState, m: &Mark) {
    let prefs = s.guide.view.prefs();
    let mut reviewed: Vec<String> = prefs.get(&m.key).unwrap_or_default();
    set_marks(&mut reviewed, &m.step, &m.all, &m.marks, m.on);
    prefs.set(&m.key, &reviewed);
}

/// Marks all of a step's files, or none. Read partway down, the files above fold and the page would land
/// further on, so it goes back to the step's top instead.
fn toggle_reviewed(m: Mark, id: String) -> impl Fn(&mut AppState, &mut Tx) {
    move |s, tx| {
        let into = read_into(s, &id);
        apply(s, &m);
        if into {
            go_to(s, tx, &id, false);
        }
    }
}

/// A pointer-down outside the open description's card closes it (D1's pointer routing, GAP(D4-WP7b-3)).
/// True when one was open.
pub fn close_description(s: &mut AppState) -> bool {
    s.guide.view.described.take().is_some()
}

/// What every builder below reads.
pub(crate) struct Ctx<'a> {
    pub(crate) m: &'a Model<'a>,
    pub(crate) layout: Layout,
    pub(crate) wide: bool,
    /// D1's "full width" view setting
    pub(crate) full: bool,
    pub(crate) reading: Option<&'a str>,
    pub(crate) past: &'a HashSet<String>,
    pub(crate) described: Option<&'a str>,
    pub(crate) threads: Option<&'a Threads>,
}

impl Ctx<'_> {
    /// The page column's cap: two-col when wide, else narrow when unified (D1/D2 `.page-column`).
    fn cap(&self) -> f32 {
        match (self.wide, self.layout) {
            _ if self.full => 1.0e6,
            (true, Layout::Unified) => 1664.0,
            (true, Layout::Split) => 2624.0,
            (false, Layout::Unified) => 960.0,
            (false, Layout::Split) => 1920.0,
        }
    }
}

/// The sidebar, rail, intro card, steps and their files; a D3b FileDiff host (40 §7.5).
pub fn guide_view(s: &AppState, cx: &mut Cx<AppState>, p: GuideViewProps) -> El {
    let m = Model::new(p.guide, &p.files, s.guide.view.prefs());
    let st = &s.guide.view;
    let fresh = st.key == m.key;
    let chars = columns_of(&p.files) as u32;
    let main_width = rune::memo::layout_size(&format!("sidebar/{SIZE_KEY}/middle")).map_or(0.0, |r| r[0]);
    let c = Ctx {
        m: &m,
        layout: p.layout,
        // the window decides, not the guide: the FULL diff column (diff_width's cap) beside the 512 step column
        wide: main_width - 16.0 >= diff_width(p.layout, u32::MAX, char_px()) + 512.0,
        full: s.page.width == Width::Full,
        reading: st.reading.as_deref().filter(|_| fresh),
        past: &st.past,
        described: st.described.as_deref().filter(|_| fresh),
        threads: p.threads,
    };

    let mut props = SidebarProps::new(p.layout, super::view_rows::main(s, cx, &c, &p));
    props.sticky_top = p.sticky_top;
    props.panel_top = p.panel_top;
    props.toolbar = p.toolbar;
    props.chars = chars;
    props.aside = Some(aside(&c));
    props.aside_scrolls = true;
    props.rail = Some(rail(&c));
    props.panel = p.panel;
    // GAP(D4-WP7b-4): the lens can't be read through `&AppState`; the page binds it to this field
    props.panel_width = s.page.panel_width;
    props.bind_panel_width = Some(p.panel_width);
    props.on_panel_close = Some(p.on_panel_close);
    let out = sidebar_layout(s, props);
    s.actions.attach(super::view_rows::guide_actions());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_spread_from_a_step_and_come_back_last() {
        let all = ["s1/f0 a b".to_owned(), "s1/f1 c".to_owned()];
        let mut r = vec!["x".to_owned(), "s1 a b c".to_owned()];
        set_marks(&mut r, "s1 a b c", &all, &all[1..], false);
        assert_eq!(r, ["x", "s1/f0 a b"]);
        set_marks(&mut r, "s1 a b c", &all, &all[1..], true);
        assert_eq!(r, ["x", "s1/f0 a b", "s1/f1 c"]);
        set_marks(&mut r, "s1 a b c", &all, &all, false);
        assert_eq!(r, ["x"]);
    }
}
