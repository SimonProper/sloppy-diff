//! owner: D8-WP9 — 80 §7.1 R81–R94: the /agents page
//! The worktrees come from the strip's `follow_worktrees(repo, fetch = true)` (D1-R68): the page draws the strip
//! with the same arguments, so it shares that stream (upstream 2d54dbf, "so they share it") rather than opening a
//! second watcher; `AgentsUi.live` stays unused.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{Cx, El, TextEdit, Tx, col, el, row, text};
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{
    AgentSettings, AgentsPage, Effort, Layout, Mode, ModelOption, Scripts, SessionStatus, SessionSummary, SlashCommand,
    Tab, WorktreeSnapshot, WorktreeStatus, modes, repo_name,
};

use super::session_view::{SessionViewProps, SessionViewState, session_view};
use super::terminal_view::TerminalViewState;
use super::{composer, factory, palette, settings, sidebar, terminal_panel};
use crate::AppState;
use crate::actions::Action;
use crate::bridge::{Bridge, LiveQuery, Query};
use crate::nav::{Location, Route};
use crate::ui::chat::editor::field::EditorState;
use crate::ui::shell::places::{in_tab_order, linked_pr};
use crate::ui::shell::{Nav, RefPickerProps, RefTab, SidebarProps, browse, ref_pill_picker, sidebar_layout};
use crate::ui::visual::PopoverStack;
use crate::ui::visual::primitives::{depth, dialog};
use crate::ui::visual::space;
use crate::ui::visual::{Depth, Look, Opt, Radius, Segmented, Size, alpha, button, segmented, t, ty};

/// `AppState.agents` (R81). The route (`repo`, `cwd`, `session`, `new`) is the shell's `Location`.
#[derive(Default)]
pub struct AgentsUi {
    /// `follow_worktrees(repo, fetch = true)` while the page is shown; unused, the strip's is shared (module doc)
    pub live: LiveQuery<WorktreeSnapshot>,
    pub failure: String,
    /// the ⌘O session finder is open
    pub finding: bool,
    /// pref `agents-terminal == "open"`
    pub terminal: bool,
    /// the terminals in the main column's place, not beside it
    pub terminal_wide: bool,
    /// until when the panel counts as just shown or hidden (`terminal_panel::flipped`)
    pub terminal_flipped: Option<std::time::Instant>,
    /// `stored_size("agents-terminal-width")`
    pub panel_width: Option<f32>,
    pub syncing: HashSet<String>,
    pub removing: Option<WorktreeStatus>,
    /// composer (R93): the text and the overrides of the settings
    pub task: String,
    pub mode: Option<Mode>,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub starting: bool,
    /// (route key, picked place)
    pub where_: Option<(String, String)>,
    pub base: Option<String>,
    /// bumped by `new_session`: re-keys and refocuses the composer
    pub asked: u32,
    pub editing: Option<AgentSettings>,
    pub editing_scripts: Scripts,
    pub settings: Query<AgentSettings>,
    pub scripts: Query<Scripts>,
    pub models: Query<Vec<ModelOption>>,
    /// the `/` commands and skills an agent's field offers; asked for with the models
    pub commands: Query<Vec<SlashCommand>>,
    /// the repo's branches, local and the remotes', for the composer's branch picker
    pub branches: Query<Vec<sloppy_core::types::Branch>>,
    /// unsent text per session id, memory only (80 §3.5); SessionView reads and writes it, docked too
    pub drafts: HashMap<String, String>,
    pub session_view: SessionViewState,
    pub terminal_view: TerminalViewState,
    pub terminal_panel: super::terminal_panel::TerminalPanelState,
    /// `agents_page(repo param)`: the main checkout and `here` (R81), for the param in `here_for`
    pub here: Query<AgentsPage>,
    pub here_for: Option<String>,
    /// R83: the last session was looked for since the page mounted
    pub restored: bool,
    /// the window title last set (R82)
    pub title: String,
    /// R88: the working session asked about closing
    pub closing: Option<SessionSummary>,
    /// the composer's field; its text is `task`
    pub field: EditorState,
    /// the flows and the field one is started from (`factory`)
    pub factory: factory::FactoryUi,
    /// the palette's input and picked row (R105)
    pub query: TextEdit,
    pub picked: usize,
    /// the settings form's text inputs (R94): wrapper, setup, run, checks
    pub inputs: [TextEdit; 4],
    /// the sidebar row under the pointer (its element key): its actions are mounted only then (R85)
    pub hovered: Option<String>,
}

/// What the page shows, from the route, `here` and the worktrees (R81).
pub struct Page<'a> {
    /// the main checkout
    pub repo: String,
    pub cwd: String,
    pub session: Option<String>,
    /// the route has `new`
    pub fresh: bool,
    /// the route key `where_` is picked for
    pub href: String,
    pub snapshot: Option<&'a WorktreeSnapshot>,
    pub error: Option<&'a str>,
    /// in the strip's tab order
    pub trees: Vec<&'a WorktreeStatus>,
}

impl<'a> Page<'a> {
    pub fn new(
        s: &AppState,
        here: &AgentsPage,
        snapshot: Option<&'a WorktreeSnapshot>,
        error: Option<&'a str>,
    ) -> Page<'a> {
        let loc = s.shell.location();
        let trees = snapshot.map_or_else(Vec::new, |x| in_tab_order(&here.repo, &x.worktrees));
        Page {
            repo: here.repo.clone(),
            cwd: loc.get("cwd").unwrap_or(&here.here).to_string(),
            session: loc.get("session").filter(|x| !x.is_empty()).map(Into::into),
            fresh: loc.has("new"),
            href: loc.to_href(),
            snapshot,
            error,
            trees,
        }
    }

    /// The tree whose path is `cwd`, else the first (a `cwd` whose worktree was removed).
    pub fn tree(&self) -> Option<&'a WorktreeStatus> {
        let here = self.trees.iter().find(|t| t.tree.path == self.cwd);
        here.or(self.trees.first()).copied()
    }

    /// The main tree's branch, else `HEAD`.
    pub fn main_branch(&self) -> String {
        self.trees
            .iter()
            .find(|t| t.tree.main)
            .and_then(|t| t.tree.branch.clone())
            .unwrap_or_else(|| "HEAD".into())
    }
}

/// The page as the shell's state has it; None until `agents_page` answered.
pub fn page_of(s: &AppState) -> Option<Page<'_>> {
    let here = s.agents.here.current.as_ref()?;
    let q = &s.shell.strip.trees.q;
    Some(Page::new(s, here, q.current.as_ref(), q.error.as_deref()))
}

/// `t.branch`, or `detached <head[..7]>`.
pub fn label(t: &WorktreeStatus) -> String {
    let head = &t.tree.head;
    t.tree
        .branch
        .clone()
        .unwrap_or_else(|| format!("detached {}", head.get(..7).unwrap_or(head)))
}

/// R82: `(n) <repo> · agents · sloppy code`, n the open sessions waiting on you.
pub fn window_title(p: &Page) -> String {
    let n = p
        .trees
        .iter()
        .flat_map(|t| &t.tree.sessions)
        .filter(|x| x.open && x.waiting)
        .count();
    let lead = if n > 0 { format!("({n}) ") } else { String::new() };
    format!("{lead}{} · agents · sloppy code", repo_name(&p.repo))
}

pub(crate) fn bridge(s: &AppState) -> Bridge<AppState> {
    s.shell.bridge().clone()
}

// ---- actions (R88)

/// `open(params)`: the page's route with these params; leaves the settings form.
pub fn open(s: &mut AppState, tx: &mut Tx, repo: &str, params: &[(&str, &str)]) {
    s.agents.editing = None;
    let mut to = Location::new(Route::Agents);
    to.set("repo", repo);
    for (k, v) in params {
        to.set(k, v);
    }
    if !to.has("session") {
        // leaving the view stops its streams (gaps/D8-WP10.md)
        s.agents.session_view = SessionViewState::default();
    }
    let b = bridge(s);
    let opts = Nav {
        replace: true,
        no_scroll: false,
    };
    s.shell.navigate(to, opts, &b, tx);
}

/// Runs `f`, its error in `failure` (cleared first); `then` after either, with the value on success.
pub fn act<T: Send + 'static>(
    s: &mut AppState,
    f: impl Future<Output = sloppy_core::Result<T>> + Send + 'static,
    then: impl FnOnce(&mut AppState, &mut Tx, Option<T>) + Send + 'static,
) {
    s.agents.failure.clear();
    bridge(s).command(f, move |s, tx, r| {
        let r = r.map_err(|e| s.agents.failure = e.to_string()).ok();
        then(s, tx, r);
    });
}

/// `show(s)`: opens a session, making a terminal's one the app's, putting a closed one back in the sidebar.
pub fn show(s: &mut AppState, tx: &mut Tx, repo: &str, x: &SessionSummary) {
    s.agents.finding = false;
    s.agents.failure.clear();
    let (r, cwd, id) = (repo.to_string(), x.cwd.clone(), x.id.clone());
    if x.claude {
        let (repo, c) = (r.clone(), cwd.clone());
        act(
            s,
            async move { sloppy_agents::open_claude_code_session(&repo, &c, id).await },
            move |s, tx, id| {
                if let Some(id) = id {
                    open(s, tx, &r, &[("cwd", &cwd), ("session", &id)]);
                }
            },
        );
    } else if !x.open {
        let (repo, i) = (r.clone(), id.clone());
        act(
            s,
            async move { sloppy_agents::set_session_open(&repo, &i, true).await },
            move |s, tx, done| {
                if done.is_some() {
                    open(s, tx, &r, &[("cwd", &cwd), ("session", &id)]);
                }
            },
        );
    } else {
        open(s, tx, repo, &[("cwd", &cwd), ("session", &id)]);
    }
}

/// `close(s)`: a working session asks first (R88).
pub fn close(s: &mut AppState, tx: &mut Tx, repo: &str, x: &SessionSummary) {
    let working = x.waiting || matches!(x.status, SessionStatus::Running | SessionStatus::Starting);
    if working {
        s.agents.closing = Some(x.clone());
    } else {
        really_close(s, tx, repo, x);
    }
}

pub fn really_close(s: &mut AppState, _: &mut Tx, repo: &str, x: &SessionSummary) {
    s.agents.closing = None;
    let current = s.shell.location().get("session") == Some(x.id.as_str());
    let (r, id, cwd) = (repo.to_string(), x.id.clone(), x.cwd.clone());
    let main = r.clone();
    act(
        s,
        async move { sloppy_agents::set_session_open(&main, &id, false).await },
        move |s, tx, done| {
            if done.is_some() && current {
                open(s, tx, &r, &[("cwd", &cwd)]);
            }
        },
    );
}

/// `new_session(path)`: the composer for `path`, focused again.
pub fn new_session(s: &mut AppState, tx: &mut Tx, repo: &str, path: &str) {
    open(s, tx, repo, &[("cwd", path)]);
    load_branches(s, repo);
    s.agents.asked += 1;
    s.agents.field.focus();
}

/// The repo's branches as they are now, for the composer's picker.
fn load_branches(s: &mut AppState, repo: &str) {
    let (b, main) = (bridge(s), repo.to_string());
    b.query(s, |s| &mut s.agents.branches, async move {
        sloppy_git::list_branches(&main).await
    });
}

/// The worktree's branch as a picker: another one is switched to in place, the sessions staying with the
/// worktree. One that another worktree is on can't be on this one too, so picking it goes to that worktree.
/// It sits in the band stuck at the top of the scroller keyed `within`: its list opens under where the band is
/// held, not where it would have scrolled to.
pub fn branch_switch(s: &AppState, p: &Page, tree: &WorktreeStatus, within: &str) -> El {
    // the 24 pt pill in the middle of the 44 pt band
    PopoverStack::in_sticky(within, Some(10.0), None, || switch_picker(s, p, tree))
}

fn switch_picker(s: &AppState, p: &Page, tree: &WorktreeStatus) -> El {
    let on = tree.tree.branch.clone();
    // `current` as `list_branches` has it is the main checkout's
    let branches = s.agents.branches.current.iter().flatten().cloned().map(|mut b| {
        b.current = Some(&b.name) == on.as_ref();
        b
    });
    let held: Vec<(String, String)> = p
        .trees
        .iter()
        .filter_map(|x| Some((x.tree.branch.clone()?, x.tree.path.clone())))
        .collect();
    let (repo, cwd) = (p.repo.clone(), p.cwd.clone());
    ref_pill_picker(
        s,
        "agents-switch",
        RefPickerProps {
            label: "on".into(),
            compact: true,
            value: label(tree),
            fallback: String::new(),
            branches: branches.collect(),
            commits: Vec::new(),
            more: Vec::new(),
            more_label: String::new(),
            prs: Vec::new(),
            only: Some(vec![RefTab::Branches]),
            placeholder: "Switch this worktree to a branch, local or a remote's".into(),
            on_select: Rc::new(move |s: &mut AppState, tx: &mut Tx, v: String| {
                if let Some((_, path)) = held.iter().find(|(b, _)| *b == v) {
                    return open(s, tx, &repo, &[("cwd", path)]);
                }
                let (r, c, again) = (repo.clone(), cwd.clone(), repo.clone());
                act(
                    s,
                    async move { sloppy_agents::switch_worktree(&r, &c, &v).await },
                    // a remote's branch has a local one now
                    move |s, _, _| load_branches(s, &again),
                );
            }),
        },
    )
}

/// The composer's text, field included.
pub fn set_task(s: &mut AppState, text: &str) {
    s.agents.task = text.to_string();
    s.agents.field.set_value(text);
}

// ---- keys (R92)

/// R92: ⌘O finds a session, to open it (global, so it closes the finder it opened; ⌘K is the window's palette), ⌘N starts one where you are. ⌘J is the
/// terminal panel's (`terminal_panel::toggle`); ⌘. is the SessionView's.
fn page_actions() -> [Action; 2] {
    let find = Action::new("agents.find", "Find a session", |s, _| {
        s.agents.finding = !s.agents.finding;
        s.agents.query = TextEdit::default();
        s.agents.query.focused = s.agents.finding;
        s.agents.picked = 0;
    })
    .keys(&["mod+o"]);
    let new = Action::new("agents.new", "New session here", |s, tx| {
        let Some(p) = page_of(s) else { return };
        let (repo, cwd) = (p.repo, p.cwd);
        new_session(s, tx, &repo, &cwd);
    })
    .keys(&["mod+n"])
    .when(|s| page_of(s).is_some());
    [find, new]
}

/// `i`, as vim's insert: back into the reply field, or the composer's.
fn type_here(session: bool) -> Action {
    Action::new("field.focus", "Type here", move |s, _| {
        s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
        match session {
            true => s.agents.session_view.field.focus(),
            false => s.agents.field.focus(),
        }
    })
    .keys(&["i"])
}

// ---- view (R84)

/// `Route::Agents` (R84).
pub fn agents_page(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = t();
    let root = col().key("agents-page").w_full().h_full().fill(t.canvas);
    // once per mount: the last session is looked for again (R83)
    let mount = el()
        .key("agents-page/mount")
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .on_layout(|s: &mut AppState, _| s.agents.restored = false);
    let marker = el()
        .key(format!("agents-page/sync/{:x}", sync_key(s)))
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .on_layout_tx(|s: &mut AppState, _, tx: &mut Tx| sync(s, tx));
    let root = root.child(mount).child(marker);
    let Some(p) = page_of(s) else { return root };
    let b = s.shell.bridge();
    let width = cx.layout_size("agents-page").map_or(1440.0, |r| r[0]);
    let header = col()
        .key("agents-page/header")
        .w_full()
        .fill(t.canvas)
        .child(bar(s, &p, width));

    let main = if s.agents.editing.is_some() {
        scrolling(settings::settings_form(s, cx, &p))
    } else if s.shell.location().has("factory") {
        scrolling(factory::overview(s, cx, &p))
    } else if let Some(id) = &p.session {
        let tree = p.tree();
        let mut review = Location::new(Route::Diff);
        review.set("repo", &p.cwd);
        if let Some(t) = tree.filter(|t| t.sync.ahead_base.is_some_and(|n| n > 0))
            && let Some(branch) = &t.tree.branch
        {
            review.set("branch", branch);
        }
        let repo = p.repo.clone();
        let cwd = p.cwd.clone();
        let session = col()
            // the same element for every session (SessionView keys what's a session's own by its id)
            .key("agents-page/session")
            .w_full()
            .h_full()
            // the middle column lands its changes at once (`Spring::NONE`, inherited); the session springs again,
            // whole, as it does docked in the diff's panel: lines added above the field ease in, and the
            // transcript gives way on the same spring as the composer grows
            .motion(rune_motion::motion::DEFAULT)
            .child(session_view(
                s,
                cx,
                SessionViewProps {
                    repo: p.repo.clone(),
                    id: id.clone(),
                    branch: tree.map_or_else(|| p.cwd.clone(), label),
                    switch: tree.map(|t| branch_switch(s, &p, t, &format!("agents/{id}"))),
                    review: review.to_href(),
                    on_fork: Rc::new(move |s: &mut AppState, tx: &mut Tx, id: String| {
                        open(s, tx, &repo, &[("cwd", &cwd), ("session", &id)])
                    }),
                    docked: false,
                    // lines picked in a file found with ⌘P
                    attached: Some(browse::picks(s)),
                    attach: Some(Rc::new(browse::with_picks)),
                    on_jump: Rc::new(|_: &mut AppState, _: &mut Tx, _| {}),
                },
            ));
        // beside the terminal panel as it comes or goes, it's at its new width at once
        if terminal_panel::flipped(s) {
            session.instant_changes()
        } else {
            session
        }
    } else {
        scrolling(composer::new_session(s, cx, &p))
    };

    // a file found with ⌘P, from this worktree as it is now: beside the session, or in its place
    let mut file = browse::panel(s, cx, &p.cwd, "");
    let main = match file.take_if(|_| s.page.browse.wide) {
        Some(file) => file,
        None => main,
    };
    let mut props = SidebarProps::new(Layout::Unified, main);
    // beside a file the session keeps less: the panel may take what's past 40 columns of it
    props.chars = if file.is_some() { 40 } else { 70 };
    // the session springs to its new place itself (`.motion` above), but for the terminal panel's coming or going
    props.slide = terminal_panel::flipped(s);
    props.aside = Some(sidebar::sidebar(s, cx, &p));
    props.header = sidebar::header(s, &p);
    props.rail = Some(sidebar::rail(s, cx, &p));
    props.size_key = keys::AGENTS_SIDEBAR_WIDTH.into();
    props.default_width = 300.0;
    props.panel_key = keys::AGENTS_TERMINAL_WIDTH.into();
    // the worktree's terminals while they're shown (⌘J), else the file
    props.panel = if s.agents.terminal {
        Some(terminal_panel::terminal_panel(
            s,
            cx,
            &p.repo,
            &p.cwd,
            terminal_panel::hide(),
        ))
    } else {
        file
    };
    // half the window until it's dragged
    props.panel_width = s.page.browse.panel_width.or(Some(width * 0.5));
    props.bind_panel_width = Some(|s| &mut s.page.browse.panel_width);
    props.on_panel_close = Some(Rc::new(|s: &mut AppState, tx: &mut Tx| {
        if s.agents.terminal {
            terminal_panel::flip(s, tx);
        } else {
            s.page.browse.close()
        }
    }));
    let body = col()
        .key("agents-page/main")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(sidebar_layout(s, props));

    let mut root = root.child(header).child(body);
    if !s.agents.failure.is_empty() {
        root = root.child(toast(&s.agents.failure));
    }
    // each dialog a layer of its own over the page, whose shortcuts are off under it
    if let Some(t) = &s.agents.removing {
        let _layer = s.actions.push_layer();
        root = root.children(sidebar::remove_dialog(&p, t));
    }
    if let Some(x) = &s.agents.closing {
        let _layer = s.actions.push_layer();
        root = root.children(close_dialog(&p, x));
    }
    if s.agents.finding {
        let _layer = s.actions.push_layer();
        root = root.children(palette::command_palette(s, cx, &p));
    }
    if s.page.browse.finding() {
        let _layer = s.actions.push_layer();
        root = root.children(browse::finder(s));
    }
    let [find, new] = page_actions();
    let (find_file, close_file) = browse::actions(&p.cwd, "", Default::default());
    s.actions
        .attach_global([find, find_file, terminal_panel::toggle(), terminal_panel::enter()]);
    s.actions.attach([new, close_file]);
    s.actions.attach(session_steps(&p));
    s.actions.attach([type_here(p.session.is_some())]);
    root
}

/// ⌃⌘J / ⌃⌘K: the session below or above in the sidebar (the picked worktree's), wrapping.
fn session_steps(p: &Page) -> [Action; 2] {
    use crate::actions::go;
    let list: Vec<SessionSummary> = p
        .tree()
        .into_iter()
        .flat_map(|t| t.tree.sessions.iter().filter(|x| x.open))
        .cloned()
        .collect();
    let at = p.session.as_ref().and_then(|id| list.iter().position(|x| &x.id == id));
    go::pair((go::ITEM_NEXT, go::ITEM_PREVIOUS), "session", list.len(), at, |i| {
        let (repo, x) = (p.repo.clone(), list[i].clone());
        Rc::new(move |s, tx| {
            // its row in view, in a sidebar longer than the window
            tx.scroll_into_view(format!("agents-page/row/{}", x.id));
            show(s, tx, &repo, &x)
        })
    })
}

/// The settings form and the composer scroll in the middle column; SessionView scrolls itself.
fn scrolling(child: El) -> El {
    col()
        .key("agents-page/scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(child)
}

/// The 44-high bar: the mode tabs, then Settings (R84).
fn bar(s: &AppState, p: &Page, width: f32) -> El {
    let wide = width >= 1351.0;
    let prs = s.shell.strip.prs.current.as_ref().and_then(|x| x.as_deref());
    let own_pr = p
        .tree()
        .zip(prs)
        .and_then(|(t, prs)| linked_pr(&t.tree, prs))
        .map(|x| x.number);
    let options = modes(own_pr)
        .into_iter()
        .map(|(value, label)| Opt {
            value,
            label,
            title: None,
        })
        .collect();
    let (cwd, branch) = (p.cwd.clone(), p.tree().and_then(|t| t.tree.branch.clone()));
    let mut seg = Segmented::new(
        options,
        Tab::Agents,
        Rc::new(move |s: &mut AppState, tx: &mut Tx, tab: Tab| {
            let mut to = Location::new(Route::Diff);
            to.set("repo", &cwd);
            match tab {
                Tab::Agents => return,
                Tab::Branch => {
                    if let Some(b) = &branch {
                        to.set("branch", b);
                    }
                }
                Tab::Range => {
                    to.set("from", "HEAD~1");
                    to.set("to", "HEAD");
                }
                Tab::Pr => {
                    if let Some(n) = own_pr {
                        to.set("pr", &n.to_string());
                    }
                }
                Tab::Worktree => {}
            }
            s.agents.editing = None;
            s.agents.session_view = SessionViewState::default();
            let b = bridge(s);
            s.shell.navigate(to, Nav::default(), &b, tx);
        }),
    );
    seg.label = Some("Agents and comparisons".into());
    s.actions.attach(seg.place_actions());
    s.actions.attach(seg.goto_actions());
    let look = Look {
        size: Size::Lg,
        pressed: s.agents.editing.is_some(),
        ..Look::default()
    };
    let settings = button(look)
        .key("agents-page/settings")
        .child(look.label("Settings"))
        .on_press(|s: &mut AppState| {
            let a = &mut s.agents;
            if a.editing.take().is_some() {
                return;
            }
            let editing = a.settings.current.clone().unwrap_or_default();
            let scripts = a.scripts.current.clone().unwrap_or_default();
            for (input, v) in a
                .inputs
                .iter_mut()
                .zip([&editing.wrapper, &scripts.setup, &scripts.run, &scripts.checks])
            {
                *input = TextEdit::default();
                input.text = v.clone();
            }
            a.editing = Some(editing);
            a.editing_scripts = scripts;
        });
    let on = s.shell.location().has("factory");
    let flows = Look {
        size: Size::Lg,
        pressed: on,
        ..Look::default()
    };
    let (repo, at) = (p.repo.clone(), p.cwd.clone());
    let factory = button(flows)
        .key("agents-page/factory")
        .child(flows.label("Factory"))
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            let to: &[(&str, &str)] = if on {
                &[("cwd", &at)]
            } else {
                &[("cwd", &at), ("factory", "")]
            };
            open(s, tx, &repo, to);
        });
    row()
        .key("agents-page/bar")
        .h(44.0)
        .w_full()
        .items_center()
        .px(space::EDGE)
        .gap(if wide { 8.0 } else { 6.0 })
        .child(col().child(segmented(seg)))
        .child(el().grow(1.0))
        .child(crate::ui::chat::header::icon_button(
            "agents-page/terminal".into(),
            crate::ui::visual::Icon::Terminal,
            1.5,
            "Terminal (⌘J)",
            "Terminal",
            Some(Rc::new(terminal_panel::flip)),
        ))
        .child(factory)
        .child(settings)
}

/// R89: an action's error, 144 from the top, centred.
fn toast(msg: &str) -> El {
    let t = t();
    let card = row()
        .key("agents-page/failure")
        .role("alert")
        .max_w(640.0)
        .items_start()
        .gap(12.0)
        .px(12.0)
        .py(8.0)
        .radius(t.radius(Radius::Xl))
        .border(1.0, alpha(t.del, 40.0))
        .fill(t.surface)
        .child(el().size(6.0, 6.0).mt(6.0).radius(3.0).fill(t.del).a11y_hidden())
        .child(text(msg).font(ty::ROW).color(t.fg).wrap_anywhere().shrink().min_w(0.0))
        .child(
            text("×")
                .key("agents-page/failure/dismiss")
                .font(ty::ROW)
                .color(t.muted)
                .role("button")
                .label("Dismiss")
                .focusable(true)
                .on_press(|s: &mut AppState| s.agents.failure.clear()),
        );
    row()
        .pin(Some(16.0), Some(144.0), Some(16.0), None)
        .justify_center()
        .child(depth(card, Depth::Float))
}

/// R88: the native `confirm` as a dialog.
fn close_dialog(p: &Page, x: &SessionSummary) -> [El; 2] {
    let t = t();
    let (repo, y) = (p.repo.clone(), x.clone());
    let look = Look::default();
    let card = col()
        .padding(16.0)
        .gap(16.0)
        .child(
            text(format!(
                "\"{}\" is working. Close it and stop its Claude Code?",
                x.title
            ))
            .font(ty::ROW)
            .color(t.fg)
            .wrap(),
        )
        .child(
            row()
                .justify_end()
                .gap(8.0)
                .child(
                    button(look)
                        .key("agents-page/closing/cancel")
                        .child(look.label("Cancel"))
                        .on_press(|s: &mut AppState| s.agents.closing = None),
                )
                .child(
                    button(Look {
                        variant: crate::ui::visual::Variant::Solid,
                        ..look
                    })
                    .key("agents-page/closing/ok")
                    .child(
                        Look {
                            variant: crate::ui::visual::Variant::Solid,
                            ..look
                        }
                        .label("OK"),
                    )
                    .on_press_tx(move |s: &mut AppState, tx: &mut Tx| really_close(s, tx, &repo, &y)),
                ),
        );
    dialog("agents-page/closing", None, 384.0, card, |s| s.agents.closing = None)
}

// ---- effects

/// What `sync` reads, so its marker runs again when one changes.
fn sync_key(s: &AppState) -> u64 {
    let mut h = DefaultHasher::new();
    let loc = s.shell.location();
    loc.to_href().hash(&mut h);
    s.agents.here.current.is_some().hash(&mut h);
    s.shell.strip.trees.q.current.is_some().hash(&mut h);
    s.agents.restored.hash(&mut h);
    if let Some(p) = page_of(s) {
        window_title(&p).hash(&mut h);
    }
    h.finish()
}

/// The old `$effect`s: `here`, the settings and scripts, the title, and remembering the last session (R82, R83).
fn sync(s: &mut AppState, tx: &mut Tx) {
    let param = s.shell.location().get("repo").map(str::to_string);
    if s.agents.here_for != param || (s.agents.here.current.is_none() && !s.agents.here.loading) {
        s.agents.here_for = param.clone();
        bridge(s).query(s, |s| &mut s.agents.here, async move {
            sloppy_agents::agents_page(param.as_deref()).await
        });
    }
    let Some(p) = page_of(s) else { return };
    let (repo, cwd, session) = (p.repo.clone(), p.cwd.clone(), p.session.clone());
    let title = window_title(&p);
    let loaded = !p.trees.is_empty() || p.snapshot.is_some();
    let last = p.tree().and_then(|t| {
        let map: HashMap<String, String> = prefs().get(keys::AGENTS_LAST_SESSION).unwrap_or_default();
        let id = map.get(&cwd)?;
        t.tree
            .sessions
            .iter()
            .any(|x| &x.id == id && x.open)
            .then(|| id.clone())
    });
    // the factory is a view asked for, as a new session is
    let fresh = p.fresh || s.shell.location().has("factory");
    factory::follow(s, &repo);
    if s.agents.title != title {
        tx.set_title(title.clone());
        s.agents.title = title;
    }
    if s.agents.settings.current.is_none() && !s.agents.settings.loading {
        refresh_queries(s, &bridge(s));
    }
    // R83: remember the session shown
    if let Some(id) = &session {
        let mut map: HashMap<String, String> = prefs().get(keys::AGENTS_LAST_SESSION).unwrap_or_default();
        if map.get(&cwd) != Some(id) {
            map.insert(cwd.clone(), id.clone());
            prefs().set(keys::AGENTS_LAST_SESSION, &map);
        }
    }
    // R83: on arriving only, a view asked for later stays it
    if !s.agents.restored && loaded {
        s.agents.restored = true;
        if session.is_none()
            && !fresh
            && let Some(last) = last
        {
            open(s, tx, &repo, &[("cwd", &cwd), ("session", &last)]);
        }
    }
}

/// 02 §4.3: re-issues D8's mounted non-live queries, the settings and the page repo's scripts.
pub fn refresh_queries(s: &mut AppState, b: &Bridge<AppState>) {
    b.query(s, |s| &mut s.agents.settings, async {
        Ok(sloppy_agents::get_agent_settings().await)
    });
    let Some(repo) = s.agents.here.current.as_ref().map(|h| h.repo.clone()) else {
        return;
    };
    load_branches(s, &repo);
    b.query(s, |s| &mut s.agents.scripts, async move {
        sloppy_agents::get_scripts(&repo).await
    });
}
