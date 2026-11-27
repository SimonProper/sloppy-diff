//! owner: D1-WP8 — 10 §6.8–6.9 R59–R93, §7.1, §7.3–7.4, §7.10: the page orchestrator

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use futures::StreamExt;
use futures::channel::oneshot;
use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{
    Anchor, BranchKind, BranchSelection, ChangeMode, Commit, CommitInfo, DiffFile, DiffMode, DiffPayload, Lane, Layout,
    LineSpan, PageData, PrSummary, PrView, PullRequest, ResolvedRange, SessionSummary, Tab, Width, WorktreeStatus,
    find_hunk, modes, same_sha,
};

use super::files_host::{self, FilesHost, FilesProps};
use super::places::{Glyph, Place, linked_pr, loudest, signal, worktree_of_pr};
use super::router::{Nav, invalidate_all};
use super::scroll_spy::ScrollSpy;
use super::sidebar::{close_sidebar, column_cap, middle_column, rail_tip};
use super::slow::Slow;
use super::{
    CommitListProps, Orientation, PANEL_DEFAULT, RefPickerProps, RefTab, RepoListProps, ResizeProps, SidebarProps,
    commit_list, ref_picker, repo_list, resize_handle, sidebar_layout, stored_size,
};
use crate::AppState;
use crate::actions;
use crate::bridge::LiveQuery;
use crate::nav::{DiffRequest, Location, PageLoadEvent, Route};
use crate::ui::agents::{SessionViewProps, session_view};
use crate::ui::chat::{ChatHeader, Expand, chat_header};
use crate::ui::chats::threads::sync as sync_threads;
use crate::ui::chats::{ChatsLensOpts, SessionRow, ThreadsConfig, added_lines, chats_layer, chats_lens};
use crate::ui::diff::select::offer_actions;
use crate::ui::diff::{Cap, DiffHost, changes_toolbar, diff_skeleton, file_list, find_actions, find_bar, page_column};
use crate::ui::guide::{
    Action, DialogInitial, GuideDialogProps, GuideTab, GuideViewProps, OnRange, SavedGuidesProps, agent_picker,
    guide_dialog, guide_running, guide_view, open_if_still, saved_guides,
};
use crate::ui::pr::comment_menu::confirm_dialog;
use crate::ui::pr::{ListSel, PrListProps, pr_list, pr_overview, pr_skeleton, review_card, review_nav};
use crate::ui::visual::primitives::button::{action_button, disabled};
use crate::ui::visual::space;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{
    Icon, Look, Opt, PopoverStack, Segmented, Size, Spinner, Variant, button, icon, segmented, spinner, status_badge,
    t, ty,
};

mod bodies;
mod effects;
mod mode_bar;
mod nav;
mod toolbar;

use self::{bodies::*, mode_bar::*, toolbar::*};
pub(crate) use self::{effects::*, nav::*};

/// The diff the page shows, with the mode it was loaded in.
pub struct ShownDiff {
    pub payload: DiffPayload,
    pub mode: DiffMode,
}

/// `no_diff(None)` built by hand: `DiffPayload::no_diff` is C-WP4's and may not exist yet at startup.
impl Default for ShownDiff {
    fn default() -> Self {
        ShownDiff {
            payload: DiffPayload {
                selection: None,
                lane: None,
                files: Arc::new(Vec::new()),
                files_version: 0,
                changes: None,
                guide: None,
                scope: None,
                threads: Vec::new(),
                prs: None,
                error: None,
                timing: String::new(),
            },
            mode: DiffMode::Worktree,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum View {
    Overview,
    Guide,
    #[default]
    Files,
}

/// D1-R85.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideDialogMode {
    Pick,
    OnScreen,
}

/// D1-R66 step 2: what runs once the switched-to view has committed.
pub enum AfterSwitch {
    /// restore this vertical scroll offset
    Restore(f32),
    Then(Box<dyn FnOnce(&mut AppState, &mut Tx)>),
}

/// The old +page.svelte locals (`AppState.page`, 10 §5).
pub struct PageState {
    pub(crate) diff: ShownDiff,
    pub(crate) ready: bool,
    pub(crate) pending: bool,
    pub(crate) held: View,
    /// the current load_page stream; replacing it drops (cancels) the old one
    pub(crate) load: LiveQuery<PageLoadEvent>,
    /// what `load` is loading (equality ignores force)
    pub(crate) request: Option<DiffRequest>,
    /// replaces `awaitedAt`
    pub(crate) loaded_at: Option<Location>,
    pub(crate) scrolled: HashMap<View, f32>,
    pub(crate) after_switch: Option<(View, AfterSwitch)>,
    pub(crate) last_sessions: HashMap<String, String>,
    pub(crate) in_session: bool,
    pub(crate) checking_out: bool,
    /// (href, error)
    pub(crate) checkout_failure: Option<(String, String)>,
    pub(crate) seen_prs: Option<(String, Vec<PrSummary>)>,
    pub(crate) dialog: Option<GuideDialogMode>,
    pub(crate) asked_running: String,
    pub(crate) layout: Layout,
    pub(crate) width: Width,
    pub(crate) pr_view: PrView,
    pub(crate) side_view: PrView,
    pub(crate) split_anyway: bool,
    pub(crate) commits_height: Option<f32>,
    pub(crate) panel_width: Option<f32>,
    pub(crate) loading: Slow,
    pub(crate) reading: ScrollSpy,
    /// old location.hash
    pub(crate) jumped: Option<String>,
    /// D1-R87: bumped per applied diff payload
    pub(crate) threads_version: u64,
    /// D1-R60a: resolved on the next Diff event or when `load` is replaced
    pub(crate) reload_waiters: Vec<oneshot::Sender<()>>,
    /// the files-page row host (D1-R131..R138, D1-WP9)
    pub(crate) files: FilesHost,
    /// D1-R59: the client prefs are read by the first sync (a `Default` does no IO)
    pub(crate) prefs_read: bool,
    /// the `threads_version` last given to `threads.configure` (D1-R87)
    pub(crate) configured: Option<u64>,
    /// `threads.open` as the last sync saw it (D1-R71: opening a thread leaves the session)
    pub(crate) was_open: bool,
    /// D1-R77: the neighbours last prefetched
    pub(crate) prefetched: (Option<String>, Option<String>),
    /// a hunk jump from a callback without a `Tx` run by the next sync
    pub(crate) jump: Option<String>,
    /// ChangesToolbar's popover (its `open` lens)
    pub(crate) toolbar_open: bool,
    /// a file of the repo open in the diff's place, and its finder (⌘P)
    pub(crate) browse: super::browse::Browse,
}

impl Default for PageState {
    fn default() -> Self {
        PageState {
            diff: ShownDiff::default(),
            ready: false,
            pending: false,
            held: View::default(),
            load: LiveQuery::default(),
            request: None,
            loaded_at: None,
            scrolled: HashMap::new(),
            after_switch: None,
            last_sessions: HashMap::new(),
            // D1-R71
            in_session: true,
            checking_out: false,
            checkout_failure: None,
            seen_prs: None,
            dialog: None,
            asked_running: String::new(),
            layout: Layout::default(),
            width: Width::default(),
            pr_view: PrView::default(),
            side_view: PrView::All,
            split_anyway: false,
            commits_height: None,
            panel_width: None,
            loading: Slow::default(),
            reading: ScrollSpy::with_line(SPY_LINE),
            jumped: None,
            threads_version: 0,
            reload_waiters: Vec::new(),
            files: FilesHost::default(),
            prefs_read: false,
            configured: None,
            was_open: false,
            prefetched: (None, None),
            jump: None,
            toolbar_open: false,
            browse: Default::default(),
        }
    }
}

/// The page's scroll-spy line (10 §6.14: HEADER + 88).
const SPY_LINE: f32 = sloppy_core::types::HEADER + 88.0;
/// The header: strip + mode bar (D1-R93 `panel_top`).
const PANEL_TOP: f32 = sloppy_core::types::HEADER;
/// D1-R88: below this, a split diff beside the docked panel falls back to unified (a small-screen knob).
const SPLIT_BESIDE_PANEL: f32 = 1200.0;
/// The full-width bodies' scroll viewport (the band sticks inside it).
const BODY: &str = "page-body";
/// The files view's viewport (D1-R132; D1-WP9 owns its content).
const SIDEBAR_KEY: &str = keys::SIDEBAR_WIDTH;
const PR_SIDEBAR_KEY: &str = keys::PR_SIDEBAR_WIDTH;

// ---------------------------------------------------------------------------------------------
// Derived values (the old `$derived` block)

/// What the page derives from the state each frame (D1-R64..R92).
pub(crate) struct Derived<'a> {
    pub s: &'a AppState,
    pub data: &'a PageData,
    pub diff: &'a DiffPayload,
    /// `data.mode`
    pub mode: DiffMode,
    /// `diff.mode`: the mode the shown diff was loaded in
    pub diff_mode: DiffMode,
    pub range: Option<&'a ResolvedRange>,
    pub branch_sel: Option<&'a BranchSelection>,
    pub commit: Option<&'a CommitInfo>,
    pub lane: Option<&'a Lane>,
    pub pr: Option<&'a PullRequest>,
    pub main: &'a str,
    pub url_view: View,
    pub view: View,
    pub default_view: View,
    pub picking_pr: bool,
    pub headed: Option<u64>,
    pub loading_list: bool,
    pub keep_pr_list: bool,
    pub opening_pr: bool,
    pub has_view_nav: bool,
    pub sticky_top: f32,
    /// `scope && selection` (D1-R87)
    pub asking: bool,
    pub docked: bool,
    pub dock: f32,
}

/// None until the first `Page` has landed.
/// The page shows diffs (the Diff view, or a guide): what finds in them and asks about their lines has a place.
pub(crate) fn shows_diffs(s: &AppState) -> bool {
    derive(s).is_some_and(|d| d.view == View::Files || (d.view == View::Guide && d.diff.guide.is_some()))
}

pub(crate) fn derive(s: &AppState) -> Option<Derived<'_>> {
    let data = s.shell.page_data()?;
    let page = &s.page;
    let diff = &page.diff.payload;
    let sel = diff.selection.as_ref();
    let mode = data.mode;
    let default_view = if mode == DiffMode::Pr {
        View::Overview
    } else {
        View::Files
    };
    let url_view = url_view(s.shell.location(), mode);
    let view = if page.pending { page.held } else { url_view };
    let navigating = s.shell.navigating_to().is_some();
    let at = s.shell.navigating_to().unwrap_or(s.shell.location());
    let picking_pr = mode == DiffMode::Pr && data.inputs.pr.is_empty();
    // Number(pr): 0, NaN and missing give None
    let headed = at
        .get("pr")
        .and_then(|p| p.trim().parse::<u64>().ok())
        .filter(|n| *n > 0);
    let loading_list = at.get("pr") == Some("") && if picking_pr { page.pending } else { navigating };
    let pr = sel.and_then(|s| s.pr.as_ref());
    let keep_pr_list = view == View::Overview && pr.is_some() && headed.is_some();
    let opening_pr = headed.is_some() && page.diff.mode == DiffMode::Pr && pr.is_none() && (navigating || page.pending);
    let has_view_nav = page.ready && !picking_pr && !loading_list && diff.error.is_none();
    let asking = diff.scope.is_some() && sel.is_some();
    // the panel holds the worktree's terminals while they're shown (⌘J), else the conversations
    let docked = s.agents.terminal || (asking && s.threads.panel && !s.threads.expanded);
    Some(Derived {
        s,
        data,
        diff,
        mode,
        diff_mode: page.diff.mode,
        range: sel.and_then(|s| s.range.as_ref()),
        branch_sel: sel.and_then(|s| s.branch.as_ref()),
        commit: sel.and_then(|s| s.commit.as_ref()),
        lane: diff.lane.as_ref(),
        pr,
        main: data.main.as_deref().unwrap_or(&data.repo),
        url_view,
        view,
        default_view,
        picking_pr,
        headed,
        loading_list,
        keep_pr_list,
        opening_pr,
        has_view_nav,
        sticky_top: if has_view_nav { 136.0 } else { 92.0 },
        asking,
        docked,
        dock: if docked {
            page.panel_width.unwrap_or(PANEL_DEFAULT)
        } else {
            0.0
        },
    })
}

/// D1-R64 `url_view`.
pub(crate) fn url_view(loc: &Location, mode: DiffMode) -> View {
    let pr = mode == DiffMode::Pr;
    match loc.param("view") {
        "guide" => View::Guide,
        // `explainer` is out of the port (U1) and `map` was dropped; old stored hrefs still carry them
        "files" | "explainer" | "map" => View::Files,
        "overview" if pr => View::Overview,
        _ if pr => View::Overview,
        _ => View::Files,
    }
}

fn view_name(v: View) -> &'static str {
    match v {
        View::Overview => "overview",
        View::Guide => "guide",
        View::Files => "files",
    }
}

/// D1-R65.
pub(crate) fn tabs(mode: DiffMode, range: bool) -> Vec<(View, &'static str)> {
    let mut t = Vec::new();
    if mode == DiffMode::Pr {
        t.push((View::Overview, "Overview"));
    }
    t.push((View::Files, "Diff"));
    if range {
        t.push((View::Guide, "Guide"));
    }
    t
}

/// D1-R88.
pub(crate) fn shown_layout(layout: Layout, dock: f32, split_anyway: bool, window_w: f32) -> Layout {
    if layout == Layout::Split && dock > 0.0 && !split_anyway && window_w - dock < SPLIT_BESIDE_PANEL {
        Layout::Unified
    } else {
        layout
    }
}

/// D1-R75, R76: where the shown commit sits on its lane, and its neighbours.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Steps {
    pub at: Option<usize>,
    /// (index, total) on the lane's own commits
    pub position: Option<(usize, usize)>,
    pub older: Option<String>,
    pub newer: Option<String>,
}

pub(crate) fn steps(lane: Option<&Lane>, commit: Option<&CommitInfo>, commits: &[Commit]) -> Steps {
    let sequence: Vec<&Commit> = lane.map_or_else(Vec::new, |l| l.earlier.iter().rev().chain(&l.commits).collect());
    let at = commit.and_then(|c| sequence.iter().position(|x| same_sha(&x.sha, &c.sha)));
    let position = lane
        .zip(at)
        .and_then(|(l, at)| at.checked_sub(l.earlier.len()).map(|own| (own + 1, l.commits.len())));
    let older = match at {
        Some(at) if at > 0 => Some(sequence[at - 1].sha.clone()),
        _ => commit.and_then(|c| c.parents.first().cloned()),
    };
    let newer = commit.and_then(|c| {
        let child = |x: &&Commit| x.parents.first().is_some_and(|p| same_sha(p, &c.sha));
        match (at, lane) {
            (Some(at), _) => sequence.get(at + 1).copied(),
            // past the lane's listed commits: only back onto that lane
            (None, Some(_)) => sequence.iter().copied().find(child),
            (None, None) => commits.iter().find(child),
        }
        .map(|x| x.sha.clone())
    });
    Steps {
        at,
        position,
        older,
        newer,
    }
}

/// D1-R81 `suggested_branch()`.
pub(crate) fn suggested_branch(data: &PageData) -> String {
    let base = data.default_base.as_deref();
    let set = data.branch.as_deref().filter(|b| !b.is_empty());
    set.filter(|b| *b != "HEAD" && Some(*b) != base)
        .or_else(|| {
            data.branches
                .iter()
                .find(|b| b.kind == BranchKind::Local && Some(b.name.as_str()) != base)
                .map(|b| b.name.as_str())
        })
        .or(set)
        .unwrap_or("HEAD")
        .to_string()
}

/// D1-R79: the sidebar's commit list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SideCommits {
    pub name: String,
    pub commits: Vec<Commit>,
    pub first: Option<String>,
    pub last: Option<String>,
    pub whole: bool,
}

/// D1-R69.
pub(crate) fn place(data: &PageData) -> Place {
    let pr = &data.inputs.pr;
    let number = pr
        .starts_with(|c: char| ('1'..='9').contains(&c))
        .then(|| pr.parse::<u64>().ok())
        .flatten();
    match number {
        _ if data.mode != DiffMode::Pr => Place::Tree {
            path: data.repo.clone(),
        },
        Some(number) => Place::Pr {
            number,
            root: data.repo.clone(),
        },
        None => Place::Prs,
    }
}

/// D1-R74: a shown PR missing from the list goes first.
pub(crate) fn pr_choices(pr: Option<&PullRequest>, prs: Option<&[PrSummary]>) -> Vec<PrSummary> {
    let prs = prs.unwrap_or(&[]);
    match pr {
        Some(pr) if !prs.iter().any(|p| p.number == pr.number) => {
            let shown = PrSummary {
                number: pr.number,
                title: pr.title.clone(),
                author: pr.author.clone(),
                head_ref_name: pr.head_ref_name.clone(),
                base_ref_name: pr.base_ref_name.clone(),
                is_draft: pr.is_draft,
                updated_at: String::new(),
                review_decision: None,
                mine: false,
                requested: false,
                reviewed: None,
                stack: None,
            };
            std::iter::once(shown).chain(prs.iter().cloned()).collect()
        }
        _ => prs.to_vec(),
    }
}

/// D1-R93: which body shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Body {
    PrList,
    PrSkeleton,
    Skeleton,
    Nothing,
    Error,
    PrPicker,
    Guide,
    GuideRunning,
    NoGuide,
    NoChanges,
    Layout,
}

/// D1-R68 `trees`, the strip's `follow_worktrees(main, false)`: None until it answers.
fn trees(s: &AppState) -> Option<&[WorktreeStatus]> {
    s.shell.strip.trees.q.current.as_ref().map(|w| w.worktrees.as_slice())
}

/// D1-R68 `prs`, the strip's `get_pull_requests(main)`: None until it answers, Some(None) without gh, sign-in
/// or a GitHub remote.
fn prs(s: &AppState) -> Option<Option<&[PrSummary]>> {
    s.shell.strip.prs.current.as_ref().map(|p| p.as_deref())
}

/// The page's D3b virtual host for the view on screen (D5-WP4's `rows::index` builds `dv.index(host)` on it):
/// the files host on the Files view, the guide's on the Guide view, else None.
// The guide host joins when D4-WP7a lands.
pub(crate) fn diff_host(s: &AppState) -> Option<&dyn DiffHost> {
    let d = derive(s)?;
    match d.view {
        View::Files => Some(files_host::host(s) as &dyn DiffHost),
        // D4-WP7a gap 4: the guide's row host while a guide shows
        View::Guide if d.diff.guide.is_some() => Some(&s.guide.rows as &dyn DiffHost),
        _ => None,
    }
}

impl<'a> Derived<'a> {
    fn files(&self) -> &'a [DiffFile] {
        &self.diff.files
    }

    fn steps(&self) -> Steps {
        steps(self.lane, self.commit, &self.data.commits)
    }

    /// D1-R79.
    pub fn sidebar(&self) -> Option<SideCommits> {
        if let Some(b) = self.branch_sel {
            return Some(SideCommits {
                name: b.info.name.clone(),
                commits: b.info.commits.clone(),
                first: b.first.clone(),
                last: b.last.clone(),
                whole: true,
            });
        }
        let (lane, commit) = (self.lane?, self.commit?);
        let sha = lane
            .commits
            .iter()
            .find(|c| same_sha(&c.sha, &commit.sha))
            .map(|c| c.sha.clone());
        Some(SideCommits {
            name: lane.name.clone(),
            commits: lane.commits.clone(),
            first: sha.clone(),
            last: sha,
            whole: lane.base.is_some(),
        })
    }

    /// D1-R85 `guiding_here`.
    fn guiding_here(&self) -> bool {
        self.range
            .is_some_and(|r| self.s.guide.job.covers(&self.data.repo, &r.from, &r.to))
    }

    pub fn body(&self) -> Body {
        let page = &self.s.page;
        let job = &self.s.guide.job;
        let no_error = self.diff.error.is_none();
        if self.loading_list || (self.picking_pr && !self.opening_pr && (page.pending || no_error)) {
            Body::PrList
        } else if self.opening_pr {
            Body::PrSkeleton
        } else if page.loading.current() && (!page.ready || !self.keep_pr_list) {
            Body::Skeleton
        } else if !page.ready || (page.pending && tab_of(self.diff_mode) != tab_of(self.mode)) {
            // a diff held from another tab (Branch → Agents → Uncommitted) isn't shown under the new one
            Body::Nothing
        } else if !no_error {
            Body::Error
        } else if self.diff_mode == DiffMode::Pr && self.pr.is_none() {
            Body::PrPicker
        } else if self.view == View::Guide && self.diff.guide.is_some() {
            Body::Guide
        } else if self.view == View::Guide && self.guiding_here() && (job.running || job.done) {
            Body::GuideRunning
        } else if self.view == View::Guide {
            Body::NoGuide
        } else if self.diff.files.is_empty() && self.sidebar().is_none() {
            Body::NoChanges
        } else {
            Body::Layout
        }
    }

    pub(crate) fn place(&self) -> Place {
        place(self.data)
    }

    fn tree(&self) -> Option<&'a WorktreeStatus> {
        trees(self.s)?.iter().find(|t| t.tree.path == self.data.repo)
    }

    /// D1-R70.
    fn own_pr(&self) -> Option<u64> {
        let linked = self
            .tree()
            .zip(prs(self.s).flatten())
            .and_then(|(t, prs)| linked_pr(&t.tree, prs));
        match (linked, self.place()) {
            (Some(p), _) => Some(p.number),
            (None, Place::Pr { number, .. }) if self.data.repo != self.main => Some(number),
            _ => None,
        }
    }

    fn read_only(&self) -> bool {
        matches!(self.place(), Place::Pr { number, .. } if self.own_pr() != Some(number))
    }

    /// D1-R71: the tree whose sessions the panel may dock.
    fn session_tree(&self) -> Option<&'a WorktreeStatus> {
        if self.place() == Place::Prs || self.read_only() {
            return None;
        }
        self.tree()
    }

    fn speaking(&self) -> Option<&'a SessionSummary> {
        loudest(&self.session_tree()?.tree.sessions)
    }

    fn open_sessions(&self) -> Vec<&'a SessionSummary> {
        self.session_tree()
            .map_or_else(Vec::new, |t| t.tree.sessions.iter().filter(|s| s.open).collect())
    }

    /// D1-R71 `docking`.
    fn docking(&self) -> Option<&'a SessionSummary> {
        if !self.s.page.in_session {
            return None;
        }
        let open = self.open_sessions();
        let last = self.s.page.last_sessions.get(&self.data.repo);
        open.iter()
            .find(|s| Some(&s.id) == last)
            .copied()
            .or_else(|| self.speaking())
            .or_else(|| open.first().copied())
    }

    /// D1-R72 `worktree_of_pr(n)`.
    fn worktree_of(&self, n: u64) -> Option<&'a WorktreeStatus> {
        worktree_of_pr(n, trees(self.s)?, prs(self.s).flatten()?)
    }

    fn shown_layout(&self, window_w: f32) -> Layout {
        let p = &self.s.page;
        shown_layout(p.layout, self.dock, p.split_anyway, window_w)
    }

    fn pr_numbers(&self) -> Vec<u64> {
        let listed = prs(self.s).flatten().into_iter().chain(self.diff.prs.as_deref());
        listed.flatten().map(|p| p.number).collect()
    }

    /// `pr_url(n)` (D1-R72) as a function of `n` alone, for the PR lists.
    fn pr_href(&self) -> Rc<dyn Fn(u64) -> Location> {
        let base = self.s.shell.navigating_to().unwrap_or(self.s.shell.location()).clone();
        let main = self.main.to_string();
        let paths: HashMap<u64, String> = self
            .pr_numbers()
            .into_iter()
            .filter_map(|n| Some((n, self.worktree_of(n)?.tree.path.clone())))
            .collect();
        Rc::new(move |n| pr_url_from(&base, paths.get(&n).unwrap_or(&main), n))
    }

    /// D1-R72 `worktree_name(n)`.
    fn worktree_name(&self) -> Rc<dyn Fn(u64) -> Option<String>> {
        let names: HashMap<u64, String> = self
            .pr_numbers()
            .into_iter()
            .filter_map(|n| Some((n, self.worktree_of(n)?.tree.branch.clone()?)))
            .collect();
        Rc::new(move |n| names.get(&n).cloned())
    }

    /// D1-R74 `seen_prs`, for this repo only.
    fn seen_prs(&self) -> Option<&'a [PrSummary]> {
        let (repo, list) = self.s.page.seen_prs.as_ref()?;
        (repo == &self.data.repo).then_some(list.as_slice())
    }
}

/// `url({repo, pr: n, view: None}, reset = true)` over `base`.
fn pr_url_from(base: &Location, repo: &str, n: u64) -> Location {
    let mut loc = base.clone();
    loc.route = Route::Diff;
    for k in crate::page::COMPARE_KEYS {
        loc.delete(k);
    }
    loc.set("repo", repo);
    loc.set("pr", &n.to_string());
    loc.delete("view");
    loc
}

// ---------------------------------------------------------------------------------------------
// View

/// The Main route's page (§7.1).
pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = t();
    let mut page = col().key("page").w_full().h_full().fill(t.canvas);
    // D1-R93 row 4 before the first Page: nothing at all
    let Some(d) = derive(s) else { return page };
    let width = cx.layout_size("page").map_or(1440.0, |r| r[0]);
    let b = s.shell.bridge();
    // a file open off the finder takes the files layout, whatever the page showed
    let rev = d.range.map_or("", |r| r.to.as_str());
    let browsing = s.page.ready && super::browse::shown(s, &d.data.repo, rev).is_some();
    let body = if browsing { Body::Layout } else { d.body() };
    let header = col()
        .key("page-header")
        .w_full()
        .fill(t.canvas)
        .child(mode_bar(s, &d, width));
    let main = col()
        .key("page-main")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(body_el(s, cx, &d, body, width));
    page = page.child(header).child(main);
    if d.asking {
        page = page.child(chats_layer(s, b, cx));
    }
    if d.pr.is_some() {
        // D7 §7.16: the card is its bubble's popover, in any host
        page = page.child(review_card(s, cx));
        // the comment delete confirmation, the page's own children as the guide dialog's are: a pin is to the
        // parent, and inside another raised layer the backdrop has nothing under it to blur
        page = page.children(confirm_dialog(s).into_iter().flatten());
    }
    if let Some(mode) = s.page.dialog {
        page = page.children(guide_dialog(s, b, dialog_props(&d, mode)));
    }
    let marker = el()
        .key(format!("page-sync/{:x}", sync_key(s, &d)))
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .on_layout_tx(|s: &mut AppState, _, tx: &mut Tx| sync(s, tx));
    // D1-R90's page keys, past what its parts attached: find, then an open offer's, before ChatsLayer's
    // where the find bar is drawn (the view toolbar's `diffs`): elsewhere `/` would open a bar that isn't there
    if shows_diffs(s) {
        s.actions.attach(find_actions());
    }
    s.actions.attach(offer_actions());
    if d.view == View::Files {
        s.actions.attach(file_steps(&s.page.reading));
        s.actions.attach(files_host::view_actions(s));
    }
    let (find, close) = super::browse::actions(&d.data.repo, rev, d.diff.files.clone());
    s.actions.attach_global([
        find,
        crate::ui::agents::terminal_panel::toggle(),
        crate::ui::agents::terminal_panel::enter(),
    ]);
    s.actions.attach([close]);
    if s.page.browse.finding() {
        let _layer = s.actions.push_layer();
        page = page.children(super::browse::finder(s));
    }
    page.child(marker)
}

/// D1-R85 `dialog_initial` and the GuideDialog's props.
fn dialog_props<'a>(d: &Derived<'a>, mode: GuideDialogMode) -> GuideDialogProps<'a> {
    let on_branch = d
        .branch_sel
        .map(|b| b.info.name.clone())
        .or(d.lane.filter(|l| l.base.is_some()).map(|l| l.name.clone()));
    // the lane commit matching the shown commit
    let sha = d
        .lane
        .zip(d.commit)
        .and_then(|(l, c)| l.commits.iter().find(|x| same_sha(&x.sha, &c.sha)));
    let sha = sha.map(|c| c.sha.clone());
    let initial = DialogInitial {
        tab: if on_branch.is_some() || d.range.is_none() {
            GuideTab::Branch
        } else {
            GuideTab::Range
        },
        branch: on_branch.unwrap_or_else(|| suggested_branch(d.data)),
        first: d.branch_sel.and_then(|b| b.first.clone()).or(sha.clone()),
        last: d.branch_sel.and_then(|b| b.last.clone()).or(sha),
        start: d.range.map_or("HEAD~1".into(), |r| r.from.clone()),
        stop: d.range.map_or("HEAD".into(), |r| r.to.clone()),
    };
    let onscreen = mode == GuideDialogMode::OnScreen;
    GuideDialogProps {
        repo: &d.data.repo,
        initial,
        guides: &d.data.guides,
        branches: &d.data.branches,
        commits: &d.data.commits,
        can_generate: !d.data.commits.is_empty(),
        onscreen,
        pr: d.pr.filter(|_| onscreen).map(|p| p.number),
        previous: d
            .diff
            .guide
            .as_ref()
            .filter(|g| onscreen && g.earlier)
            .map(|g| (g.start.clone(), g.stop.clone())),
        on_open: on_range(),
        on_close: Rc::new(|s: &mut AppState, _: &mut Tx| s.page.dialog = None),
    }
}

#[cfg(test)]
mod tests;
