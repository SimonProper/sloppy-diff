//! owner: D1-WP4 — 10 §6.1–6.2 R1–R19, R60–R61; 02 §4.3: Shell (location, navigate, reload), the root view

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use futures::FutureExt;
use futures::StreamExt;
use futures::channel::oneshot;
use rune::{Cx, Drag, El, Key, KeyEvent, Phase, Transition, Tx, col, el};
use sloppy_core::prefs::keys;
use sloppy_core::types::{DiffMode, DiffPayload, PageData, repo_name};

use super::page::{ShownDiff, View};
use super::pickers::PickersState;
use super::places::Place;
use super::sidebar::SidebarState;
use super::strip::{StripState, held_strip, worktree_strip};
use crate::AppState;
use crate::bridge::{Bridge, LiveHandle};
use crate::nav::{DiffRequest, Location, PageLoadEvent, Route};
use crate::ui::pr::fresh;
use crate::ui::visual::primitives::popover::pointer_over;
use crate::ui::visual::primitives::tip;
use crate::ui::visual::{PopoverStack, begin_frame, t, theme_editor};

thread_local! {
    /// `Cx::is_reduced_motion()` as the root view last saw it; `poll` has no `Cx` (gap D5-WP5-2).
    static REDUCED_MOTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// the route whose page the root view last built with its content (the Agents page's waits for its data)
    static BUILT: std::cell::Cell<Option<Route>> = const { std::cell::Cell::new(None) };
}

/// The files view's scroll viewport (D1-R132); a navigation without `no_scroll` resets it (D1-R13).
const PAGE_VIEWPORT: &str = "files-viewport";

/// The window's navigation state (`AppState.shell`), plus the per-component state of D1's shared views.
#[derive(Default)]
pub struct Shell {
    /// page.url; starts at `Location { route: Diff, params: [] }` (D1-R10)
    pub(crate) location: Location,
    /// navigating.to: Some while a navigation's `PageData` is pending
    pub(crate) navigating_to: Option<Location>,
    /// page.data
    pub(crate) data: Option<PageData>,
    /// D1-R14a: Some once, after the first payload of a route restored from a stored href
    pub(crate) restored_chat: Option<String>,
    pub(crate) strip: StripState,
    /// SidebarLayout state per `size_key` (D1-R111)
    pub(crate) sidebars: HashMap<String, SidebarState>,
    /// where the keyboard is: the page or its sidebar (⌃h / ⌃l)
    pub(crate) pane: super::sidebar::Pane,
    /// the command palette, while open (`:`, `?`)
    pub(crate) palette: Option<super::palette::Palette>,
    pub(crate) pickers: PickersState,
    /// built in main.rs from `App::handle()` (gaps/D1-WP0.md 2)
    bridge: Option<Bridge<AppState>>,
    /// `AppHandle::is_visible`, polled for `BecameVisible` (D1-R60b)
    is_visible: Option<Box<dyn Fn() -> bool>>,
    was_visible: bool,
    // GAP(D1-WP4-1): the load driver lives here, not in PageState.{load, request, reload_waiters}:
    // `Shell::navigate` only gets `&mut Shell`, and `Bridge::every` (not `live`) keeps every event.
    /// the current `load_page` stream; replacing it cancels the old one (C-R12)
    load: Option<LiveHandle>,
    /// what `load` is loading (equality ignores force)
    request: Option<DiffRequest>,
    /// D1-R60a: resolved on the next applied `Diff`, or when `load` is replaced or ends
    waiters: Vec<oneshot::Sender<()>>,
    /// the in-flight navigation asked for `no_scroll` (D1-R13)
    no_scroll: bool,
    /// D1-R14a: the next `Diff` belongs to a route opened from a stored href (navigation or View ▸ Reload)
    restore: bool,
    /// D2-R34: where /theme's "back" goes
    theme_back: Option<Location>,
    /// the route whose page has been built; `poll` moves it on, and until then the page swap lands at once
    shown_route: Option<Route>,
}

/// Navigation options; keepFocus is always on (D1-R13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Nav {
    pub replace: bool,
    pub no_scroll: bool,
}

/// D1-R60b: delivered to D7's `fresh::on_event`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    FocusGained,
    BecameVisible,
}

/// D1-R60a: resolves once the next `Diff` is applied, or the load was replaced or ended without one.
pub type ReloadDone = futures::future::Shared<futures::channel::oneshot::Receiver<()>>;

/// One load event, or `None` once the stream has ended (D1-R60a "ended without one").
type Event = Option<PageLoadEvent>;

impl Shell {
    /// Wires the window's `Bridge` and visibility probe (main.rs; tests pass `Bridge::for_test`).
    pub fn connect(&mut self, b: Bridge<AppState>, is_visible: impl Fn() -> bool + 'static) {
        self.bridge = Some(b);
        self.is_visible = Some(Box::new(is_visible));
        self.was_visible = true;
    }

    /// Whether the window was visible at the last poll (true until connected).
    pub fn visible(&self) -> bool {
        self.was_visible
    }

    /// The window's `Bridge`, for handlers and the views that take one.
    pub fn bridge(&self) -> &Bridge<AppState> {
        self.bridge
            .as_ref()
            .expect("Shell::connect runs before the first frame")
    }

    /// goto (D1-R13, D1-R60).
    pub fn navigate(&mut self, to: Location, opts: Nav, b: &Bridge<AppState>, tx: &mut Tx) {
        if to.route == Route::Theme && self.location.route != Route::Theme {
            self.theme_back = Some(self.location.clone());
        }
        if to.route != Route::Diff {
            // leaving the Main route cancels its pending load, so coming back loads it again
            if self.navigating_to.take().is_some() {
                self.load = None;
                self.request = None;
                self.resolve_waiters();
            }
            self.location = to;
            return;
        }
        // D1-R60 step 1 (held = view) runs when the Page lands: GAP(D1-WP4-1)
        let req = DiffRequest::from_location(&to, sloppy_core::prefs(), false);
        if self.request.as_ref() == Some(&req) {
            // D1-R14: only `view` / `ask` changed
            match &mut self.navigating_to {
                Some(pending) => *pending = to,
                None => {
                    let entered = self.location.route != Route::Diff;
                    self.location = to;
                    if entered {
                        self.set_title(tx);
                    }
                }
            }
            return;
        }
        self.navigating_to = Some(to);
        self.no_scroll = opts.no_scroll;
        self.restore = true;
        self.start(req, b);
    }

    /// `url()` + `navigate` (D5 Elsewhere links and `?ask`, D7).
    pub fn navigate_params(
        &mut self,
        next: &[(&str, Option<&str>)],
        reset: bool,
        opts: Nav,
        b: &Bridge<AppState>,
        tx: &mut Tx,
    ) {
        let to = self.url(next, reset);
        self.navigate(to, opts, b, tx);
    }

    /// page.url
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// navigating.to
    pub fn navigating_to(&self) -> Option<&Location> {
        self.navigating_to.as_ref()
    }

    /// `navigating_to().is_some()` (D7-R62).
    pub fn navigation_pending(&self) -> bool {
        self.navigating_to.is_some()
    }

    /// page.data
    pub fn page_data(&self) -> Option<&PageData> {
        self.data.as_ref()
    }

    /// D1-R14a, D5-R69: taken once.
    pub fn restored_chat(&mut self) -> Option<String> {
        self.restored_chat.take()
    }

    // GAP(D1-WP4-2): the same as `page::url` (D1-WP3), which takes `&AppState`; `navigate_params(&mut self, ..)`
    // has only the Shell. `page::url(s, ..)` can become `s.shell.url(..)`.
    /// D1-R12: from `navigating_to` (else the location); `reset` deletes COMPARE_KEYS; then `next` in order.
    pub(crate) fn url(&self, next: &[(&str, Option<&str>)], reset: bool) -> Location {
        let mut loc = self.navigating_to.as_ref().unwrap_or(&self.location).clone();
        // as page::url: the old `?{params}` resolved against "/"
        loc.route = Route::Diff;
        if reset {
            for k in crate::page::COMPARE_KEYS {
                loc.delete(k);
            }
        }
        for (k, v) in next {
            match v {
                Some(v) if !v.is_empty() => loc.set(k, v),
                _ => loc.delete(k),
            }
        }
        loc
    }

    /// Replaces the load (the old stream is cancelled and its waiters resolved).
    fn start(&mut self, req: DiffRequest, b: &Bridge<AppState>) {
        self.resolve_waiters();
        self.request = Some(req.clone());
        let open = move |_| {
            crate::page::load_page(req)
                .map(|e| e.map(Some))
                .chain(futures::stream::once(async { Ok(None) }))
                .boxed()
        };
        self.load = Some(b.every(open, apply));
    }

    fn resolve_waiters(&mut self) {
        for w in self.waiters.drain(..) {
            let _ = w.send(());
        }
    }

    /// D1-R5.
    fn set_title(&self, tx: &mut Tx) {
        if let Some(d) = &self.data {
            tx.set_title(format!("{} · sloppy code", repo_name(&d.repo)));
        }
    }
}

/// Re-runs the current request with `force` (or the location's when nothing has loaded).
fn rerun(s: &mut AppState, b: &Bridge<AppState>, force: bool) {
    let shell = &mut s.shell;
    let loc = shell.navigating_to.as_ref().unwrap_or(&shell.location);
    let mut req = match &shell.request {
        Some(r) => r.clone(),
        None if loc.route == Route::Diff => DiffRequest::from_location(loc, sloppy_core::prefs(), force),
        None => return,
    };
    req.force = force;
    shell.start(req, b);
}

/// old invalidate('app:page'): re-runs load_page with force = false.
pub fn invalidate_page(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone {
    let (done, rx) = oneshot::channel();
    if s.shell.request.is_some() {
        rerun(s, b, false);
        s.shell.waiters.push(done);
    } else {
        let _ = done.send(());
    }
    rx.shared()
}

/// old invalidateAll(): invalidate_page, then every domain's `refresh_queries` (D3..D8, then D1's).
pub fn invalidate_all(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone {
    let done = invalidate_page(s, b);
    // GAP(D1-WP4-3): D3, D5, D6 and D7 have no `refresh_queries` hook yet
    crate::ui::guide::job::refresh_queries(s, b);
    crate::ui::agents::refresh_queries(s, b);
    refresh_queries(s, b);
    done
}

/// View ▸ Reload (force = true).
pub fn reload(s: &mut AppState, b: &Bridge<AppState>, force: bool) {
    rerun(s, b, force);
    s.shell.restore = true;
}

thread_local! {
    /// the href `keep_location` stored last
    static KEPT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Stores where the app is once it's there, for the next open to start from (`restore_location`). Not /theme, which
/// is left by its own "back".
pub fn keep_location(s: &AppState) {
    if s.shell.navigating_to.is_some() || s.shell.location.route == Route::Theme {
        return;
    }
    let href = s.shell.location.to_href();
    KEPT.with_borrow_mut(|kept| {
        if *kept != href {
            sloppy_core::prefs().set_str(keys::LAST_LOCATION, &href);
            *kept = href;
        }
    });
}

/// Starts where the app was when it was last open (`keep_location`), before the first load.
pub fn restore_location(s: &mut AppState) {
    let kept = sloppy_core::prefs().get_str(keys::LAST_LOCATION);
    if let Some(to) = kept.as_deref().and_then(Location::parse_href) {
        s.shell.location = to;
    }
}

/// A scene's start (`scenes.rs`): the first load over again with `k` set in the location. A scene runs after
/// `init` has started loading `/`, and a location changed under that load shows an empty page.
pub fn start_at(s: &mut AppState, k: &str, v: &str) {
    s.shell.location.set(k, v);
    s.shell.request = None;
    let b = s.shell.bridge().clone();
    reload(s, &b, true);
}

/// D1's own non-live queries (`get_pull_requests(main)`), 02 §4.3.
pub fn refresh_queries(s: &mut AppState, b: &Bridge<AppState>) {
    // D1-WP5: the shared `get_pull_requests(main)` slot (strip + page)
    super::strip::refresh_queries(s, b);
}

/// D1-R61: applies `load_page` events in order (C-R12).
fn apply(s: &mut AppState, tx: &mut Tx, items: Vec<sloppy_core::Result<Event>>) {
    for item in items {
        match item {
            Ok(Some(PageLoadEvent::Redirect(to))) => {
                // INT ruling on GAP(D1-WP3-2): lay the redirect over the current location (url(.., reset)),
                // so view, changes and ask survive; load it with the same force; the waiters carry over
                let next: Vec<_> = std::iter::once("repo")
                    .chain(crate::page::COMPARE_KEYS)
                    .map(|k| (k, to.get(k)))
                    .collect();
                let to = s.shell.url(&next, true);
                let force = s.shell.request.as_ref().is_some_and(|r| r.force);
                let req = DiffRequest::from_location(&to, sloppy_core::prefs(), force);
                s.shell.navigating_to = Some(to);
                let waiters = std::mem::take(&mut s.shell.waiters);
                let b = s.shell.bridge().clone();
                s.shell.start(req, &b);
                s.shell.waiters = waiters;
                return;
            }
            Ok(Some(PageLoadEvent::Page(data))) => on_page(s, tx, data),
            Ok(Some(PageLoadEvent::Diff(payload))) => {
                let page = &mut s.page;
                // Page set `pending` unless this is the "again" path
                page.diff = if page.pending {
                    let mode = s.shell.data.as_ref().map_or(DiffMode::Worktree, |d| d.mode);
                    ShownDiff { payload, mode }
                } else {
                    same(&page.diff, payload)
                };
                page.ready = true;
                page.pending = false;
                // D1-R87: D1-WP8 runs threads.configure / resume off this version
                page.threads_version += 1;
                if std::mem::take(&mut s.shell.restore) {
                    s.shell.restored_chat = s.shell.location.get("ask").filter(|a| !a.is_empty()).map(Into::into);
                }
                s.shell.resolve_waiters();
            }
            Ok(Some(PageLoadEvent::Fresh(mut next))) => {
                next.timing = std::mem::take(&mut s.page.diff.payload.timing);
                s.page.diff = same(&s.page.diff, next);
                s.page.threads_version += 1;
            }
            Ok(None) => ended(s),
            Err(e) => {
                sloppy_core::log("page", &format!("load failed: {e}"));
                ended(s);
            }
        }
    }
}

/// The stream ended (or failed) without a `Diff`: nothing may keep showing itself loading.
fn ended(s: &mut AppState) {
    if let Some(to) = s.shell.navigating_to.take() {
        s.shell.location = to;
    }
    s.page.pending = false;
    s.shell.resolve_waiters();
}

/// D1-R61 `Page`.
fn on_page(s: &mut AppState, tx: &mut Tx, data: PageData) {
    let shell = &mut s.shell;
    let page = &mut s.page;
    // D1-R60 step 1 (old beforeNavigate): `held = view`, the view as shown before the swap
    if !page.pending {
        let mode = shell.data.as_ref().map_or(DiffMode::Worktree, |d| d.mode);
        page.held = url_view(&shell.location, mode);
    }
    let pr = data.mode == DiffMode::Pr;
    shell.data = Some(data);
    if let Some(to) = shell.navigating_to.take() {
        shell.location = to;
        if !shell.no_scroll {
            tx.scroll_to_instant(PAGE_VIEWPORT, 0.0, 0.0);
        }
    }
    let at = shell.location.clone();
    let again = page.ready && page.loaded_at.as_ref().is_some_and(|l| same_place(l, &at));
    page.loaded_at = Some(at);
    if !again {
        page.pending = true;
    }
    shell.set_title(tx);
    // D1-R60b: keep_fresh for every page mode
    fresh::keep_fresh(s, tx, pr, Rc::new(refresh_queries));
}

// GAP(D1-WP4-1): a tab switch can't update PageState.loaded_at from `Shell::navigate`, so "again"
// compares locations without the client-only `view` and `ask` params instead (same result).
fn same_place(a: &Location, b: &Location) -> bool {
    let strip = |l: &Location| {
        let mut l = l.clone();
        l.delete("view");
        l.delete("ask");
        l
    };
    strip(a) == strip(b)
}

// GAP(D1-WP4-1): D1-R64's `url_view`; D1-WP8 may replace it with its own.
fn url_view(loc: &Location, mode: DiffMode) -> View {
    let pr = mode == DiffMode::Pr;
    match loc.param("view") {
        "guide" => View::Guide,
        "files" | "explainer" | "map" => View::Files,
        "overview" if pr => View::Overview,
        _ if pr => View::Overview,
        _ => View::Files,
    }
}

/// D1-R62: keep the shown files (and their version) when the range is unchanged; the mode is always kept.
fn same(cur: &ShownDiff, mut next: DiffPayload) -> ShownDiff {
    let range = |p: &DiffPayload| p.selection.as_ref().and_then(|s| s.range.clone());
    if let (Some(a), Some(b)) = (range(&cur.payload), range(&next))
        && a.from == b.from
        && a.to == b.to
    {
        next.files = cur.payload.files.clone();
        next.files_version = cur.payload.files_version;
    }
    ShownDiff {
        payload: next,
        mode: cur.mode,
    }
}

fn deliver(s: &mut AppState, e: ShellEvent) {
    let Some(b) = s.shell.bridge.clone() else { return };
    fresh::on_event(s, &b, e);
}

/// `AppSpec::poll`: `BecameVisible` (D1-R60b), D7's keep_fresh toggle and tick, the slow flag (D1-R63),
/// D5's StreamText reveal.
pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let Some(b) = s.shell.bridge.clone() else { return false };
    // a still or a script sees loaded pages: the frame waits for what's loading
    if rune::is_headless() {
        b.wait();
    }
    // a still, a script and the fixtures start where they say, and leave the real app's last place alone
    if !rune::is_headless() && !sloppy_core::fixtures::enabled() {
        keep_location(s);
    }
    let mut changed = false;
    if let Some(visible) = &s.shell.is_visible {
        let now = visible();
        if now && !s.shell.was_visible {
            deliver(s, ShellEvent::BecameVisible);
            changed = true;
        }
        s.shell.was_visible = now;
    }
    let route = s.shell.location.route;
    if s.shell.shown_route != Some(route) && BUILT.get() == Some(route) {
        s.shell.shown_route = Some(route);
        changed = true;
    }
    let main = route == Route::Diff;
    if !main && s.pr.fresh.fresh_enabled {
        s.pr.fresh.fresh_enabled = false;
    } else if main
        && !s.pr.fresh.fresh_enabled
        && let Some(d) = &s.shell.data
    {
        let pr = d.mode == DiffMode::Pr;
        fresh::keep_fresh(s, tx, pr, Rc::new(refresh_queries));
    }
    let was = s.page.loading.current();
    let busy = s.shell.navigating_to.is_some() || s.page.pending;
    s.page.loading.update(busy, tx);
    changed |= was != s.page.loading.current();
    // D5's StreamText reveal steps only here (gap D5-WP5-2)
    changed |= crate::ui::chat::stream_text::poll(s, now, REDUCED_MOTION.get(), tx);
    // D3b-WP3 GAP-2: whole-file reads land and the flash fades only here
    changed |= s.diff.poll(tx);
    // gaps/D5-WP6.md 2: "Copied" turns back to "Copy" after 1200 ms
    changed |= crate::ui::chat::turn_meta::poll();
    // gaps/D8-WP10.md: the session view's 1 s clock and optimistic-echo timeout
    changed |= crate::ui::agents::session_view::poll(s);
    // a sequence's first keys that waited too long go, and their hint with them
    changed |= s.actions.expire();
    // the keyboard was in a sidebar the page no longer has, or a terminal now hidden: back to the page
    let pane = s.shell.pane;
    let gone = match pane {
        super::sidebar::Pane::Sidebar => !super::sidebar::drawn(),
        super::sidebar::Pane::Terminal => !s.agents.terminal,
        super::sidebar::Pane::Main => false,
    };
    if gone {
        s.shell.pane = super::sidebar::Pane::Main;
        changed = true;
    }
    // 70 §3.4: an image handed out finished decoding (or failed)
    changed |= s.pr.images.as_mut().is_some_and(crate::ui::pr::Images::poll);
    // an agent's edit, a commit: what's shown of a working tree follows it (the reload shows itself landing)
    fresh::poll_worktrees(s, &b);
    changed | fresh::poll(s, tx, &b)
}

/// Window-level keys: Escape closes the top popover first (D2-R37, 10 §7.1). An Escape nothing took leaves the
/// field it was typed in, as in vim, so the page's plain keys (j, k, s…) work again.
pub fn window_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use super::sidebar::Pane;
    (ev.key == Key::Escape && PopoverStack::escape(s, tx))
        // the keyboard in the terminal (⌘J, ⌃J): what has no ⌘ is the shell's, Escape too
        || (s.shell.pane == Pane::Terminal && !ev.mods.cmd && crate::ui::agents::terminal_view::type_key(s, ev, tx))
        // in the sidebar Escape gives the keyboard back first, before what the page's Escape closes
        || (ev.key == Key::Escape && s.shell.pane == Pane::Sidebar && crate::actions::run_id(s, tx, "pane.main"))
        // the actions bound to the key in the top layer (upstream $lib/actions)
        || crate::actions::dispatch(s, ev, tx)
        || (ev.key == Key::Escape && leave_field(tx))
}

fn leave_field(tx: &mut Tx) -> bool {
    let typing = tx.focused().is_some_and(crate::actions::keys::is_input);
    if typing {
        tx.blur();
    }
    typing
}

// GAP(D1-WP4-7): Rune only dispatches Down to the hit target, not its ancestors. This covers
// blank window space; a non-consuming window-wide observer needs an upstream Rune hook.
fn window_pointer(s: &mut AppState, drag: &mut Drag, tx: &mut Tx) {
    if drag.phase == Phase::Down {
        // a press on the page gives it the keyboard back from the sidebar or the terminal
        s.shell.pane = super::sidebar::Pane::Main;
        let [x, y] = drag.window_point();
        tip::hide();
        PopoverStack::pointer_down(s, tx, x, y);
        s.diff.press_beside();
        // GAP(D4-WP7b-3): only presses on blank space reach here, so a press on another control leaves an open
        // guide description to Esc / leaving the card / a second ⓘ
        crate::ui::guide::view::close_description(s);
    }
}

/// A click on selectable text with no closer handler (diff code, agent output). It lands on the root, which must
/// not have `on_drag`: in Rune a press whose target drags never selects text, so `window_pointer` sits on a
/// backdrop below the page instead. No point here: a press on text is outside every popover, so all close.
fn window_press(s: &mut AppState, tx: &mut Tx) {
    s.shell.pane = super::sidebar::Pane::Main;
    PopoverStack::pointer_down(s, tx, f32::NAN, f32::NAN);
    s.diff.press_beside();
    crate::ui::guide::view::close_description(s);
}

fn theme_back(s: &mut AppState, tx: &mut Tx) {
    let to = s.shell.theme_back.take().unwrap_or_default();
    let b = s.shell.bridge().clone();
    s.shell.navigate(to, Nav::default(), &b, tx);
}

/// The window's root view: theme frame, window events, then the route's page.
pub fn root(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    // what this pass shows attaches its actions afresh
    s.actions.begin_frame();
    super::sidebar::begin_frame();
    // D2-R21: the window's default text colour
    cx.foreground(t().fg);
    REDUCED_MOTION.set(cx.is_reduced_motion());
    // a route switch swaps the page at once (no page fade, nothing in it entering), as the old app's
    // navigation did, until a commit has built the page's content (the Agents page's waits for its data)
    let route = s.shell.location.route;
    let swapping = s.shell.shown_route != Some(route);
    crate::ui::visual::primitives::segmented::remounting(swapping);
    let page = match route {
        Route::Diff => super::page::view(s, cx),
        Route::Agents => crate::ui::agents::agents_page(s, cx),
        Route::Theme => theme_editor(
            s,
            cx,
            (|s: &AppState| &s.theme, |s: &mut AppState| &mut s.theme),
            (
                |s: &AppState| &s.theme.editor.sample,
                |s: &mut AppState| &mut s.theme.editor.sample,
            ),
            Rc::new(theme_back),
        ),
    };
    // one title bar for the Diff and Agents routes, outside the route's page, so switching
    // between them keeps it mounted instead of replaying its enter animation
    let strip = match s.shell.location.route {
        Route::Diff => {
            let own = super::page::derive(s)
                .map(|d| worktree_strip(s, cx, s.shell.bridge(), d.main, &d.place(), false, true));
            own.or_else(|| held_strip(s, cx, false))
        }
        Route::Agents => {
            let own = crate::ui::agents::page_of(s).map(|p| {
                let place = Place::Tree { path: p.cwd.clone() };
                worktree_strip(s, cx, s.shell.bridge(), &p.repo, &place, true, true)
            });
            own.or_else(|| held_strip(s, cx, true))
        }
        Route::Theme => None,
    };
    BUILT.set((route != Route::Agents || crate::ui::agents::page_of(s).is_some()).then_some(route));
    // last: the palette lists what everything above attached
    s.actions.attach(super::palette::actions());
    window_root(strip, page, swapping)
        .children(pending_keys(s.actions.pending()))
        .children(super::palette::palette(s).into_iter().flatten())
}

/// The first keys of a sequence while it waits for the next ("g" of "g t"), in the window's corner, as vim's
/// `showcmd`.
fn pending_keys(keys: Option<String>) -> Option<El> {
    let t = t();
    keys.map(|k| {
        el().key("pending-keys")
            .pin(None, None, Some(16.0), Some(16.0))
            .radius(t.radius(crate::ui::visual::theme::Radius::Md))
            .fill(t.canvas)
            .border(1.0, t.line)
            .px(8.0)
            .py(4.0)
            .child(rune::text(k).font(crate::ui::visual::type_::META.mono()).color(t.fg))
    })
}

/// Shared chrome for every route; popover bodies must follow even the route's modals.
fn window_root(strip: Option<El>, page: El, swapping: bool) -> El {
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .on_window_focus(|s: &mut AppState, focused, _: &mut Tx| {
            if focused {
                deliver(s, ShellEvent::FocusGained);
            }
        })
        .on_key(window_key)
        .on_press_tx(window_press)
        // blank space: the topmost thing under a press that takes no input of its own
        .child(
            el().key("window-blank")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .on_drag(window_pointer),
        );
    // the pointer on a popover: what's under it takes no hover (Rune's would light through it)
    let covered = pointer_over(|k| k.ends_with("/body"));
    let under = |e: El| if covered { e.inert() } else { e };
    // the same shape with or without a strip, so the page isn't rebuilt when one appears
    let bar = under(col().key("title-bar-host").w_full().fill(t().canvas));
    root = root.child(match strip {
        Some(strip) => bar.child(strip),
        None => bar,
    });
    let route = under(col().key("route").grow(1.0).min_h(0.0).w_full());
    let route = if swapping { route.instant_changes() } else { route };
    root = root.child(route.child(page.transition(Transition::none())));
    // refs-svg: a drawing enlarged in a page's chat, its dialog over the window
    root = root.children(crate::ui::chat::diagram_view::take_dialogs());
    // D2-WP3: always last, above route modals; root is unpadded at window (0, 0).
    root.children(PopoverStack::layer()).children(tip::layer())
}

#[cfg(test)]
mod tests;

/// 10 §9.6 Reload (NEW) and the load driver, on the fake `load_page` (Page, 120 ms, Diff, 120 ms, Fresh).
/// Fixture-mode cases: `tests/d1_fixture_page.rs` runs them in a process with fixtures on (gaps/INT-fixtures.md).
#[cfg(feature = "testing")]
pub mod fixture_cases {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::testing::Headless;

    fn boot() -> Headless<AppState> {
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        let mut h = Headless::new(AppState::default(), root, (1440.0, 900.0));
        let b = Bridge::for_test(h.updates());
        let p = b.clone();
        h.state_mut().shell.connect(b, || true);
        let mut h = h.with_pending(move || p.pending());
        run(&mut h, |s, b, _| reload(s, b, true));
        h.settle();
        assert!(h.state().page.ready && !h.state().page.pending);
        // the AppSpec poll (visibility, keep_fresh, Slow, StreamText) runs on a loaded page
        run(&mut h, |s, _, tx| poll(s, 1.0, tx));
        assert!(h.state().pr.fresh.fresh_enabled);
        h
    }

    fn run<T>(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState, &Bridge<AppState>, &mut Tx) -> T) -> T {
        let mut out = None;
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            out = Some(f(s, &b, tx));
        });
        out.unwrap()
    }

    fn resolved(done: &ReloadDone) -> bool {
        done.clone().now_or_never().is_some()
    }

    pub fn invalidate_never_pends_and_resolves_on_the_new_diff() {
        let mut h = boot();
        h.state_mut().page.panel_width = Some(517.0);
        h.state_mut().page.scrolled.insert(View::Files, 730.0);
        h.state_mut().page.asked_running = "unsaved client state".into();
        let before = h.state().page.threads_version;
        let done = run(&mut h, |s, b, _| invalidate_page(s, b));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !resolved(&done) {
            h.frame();
            assert!(
                !h.state().page.pending,
                "a background reload never shows itself loading"
            );
            assert!(!h.state().shell.navigation_pending());
            assert!(Instant::now() < deadline, "ReloadDone never resolved");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            h.state().page.threads_version,
            before + 1,
            "resolved when the new Diff landed"
        );
        h.settle();
        assert!(!h.state().page.pending);
        assert_eq!(h.state().page.panel_width, Some(517.0));
        assert_eq!(h.state().page.scrolled.get(&View::Files), Some(&730.0));
        assert_eq!(h.state().page.asked_running, "unsaved client state");
    }

    /// The watcher's counts for the working tree shown and for another, as the strip's snapshot would bring them,
    /// then a poll.
    fn counted(h: &mut Headless<AppState>, repo: &str, n: u64, other: u64) {
        let snap = sloppy_core::types::WorktreeSnapshot {
            worktrees: vec![],
            base: None,
            fetch: Default::default(),
            changes: [(repo.to_string(), n), ("/another".to_string(), other)].into(),
        };
        run(h, |s, _, tx| {
            Bridge::<AppState>::set(&mut s.shell.strip.trees.q, snap);
            poll(s, 1.0, tx);
        });
    }

    pub fn a_working_tree_change_reloads_its_diff_and_once_more_for_one_meanwhile() {
        let mut h = boot();
        let repo = run(&mut h, |s, _, _| {
            let d = s.shell.data.as_mut().unwrap();
            d.mode = DiffMode::Worktree;
            d.repo.clone()
        });
        let before = h.state().page.threads_version;
        counted(&mut h, &repo, 1, 1);
        assert!(!h.state().pr.fresh.busy, "first seen, it has changed nothing yet");
        counted(&mut h, &repo, 1, 2);
        assert!(!h.state().pr.fresh.busy, "another worktree's change isn't this one's");
        counted(&mut h, &repo, 2, 2);
        assert!(h.state().pr.fresh.busy, "a change reloads at once, no quiet time");
        counted(&mut h, &repo, 3, 2);
        counted(&mut h, &repo, 4, 2);
        let deadline = Instant::now() + Duration::from_secs(5);
        while h.state().pr.fresh.busy {
            h.frame();
            assert!(!h.state().page.pending, "never shown loading");
            assert!(Instant::now() < deadline, "the reloads never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            h.state().page.threads_version,
            before + 2,
            "one reload, then one for the two changes that came during it"
        );
    }

    pub fn a_navigation_in_between_resolves_it() {
        let mut h = boot();
        let done = run(&mut h, |s, b, _| invalidate_page(s, b));
        run(&mut h, |s, b, tx| {
            s.shell
                .navigate(Location::parse_href("/?from=a&to=b").unwrap(), Nav::default(), b, tx)
        });
        assert!(resolved(&done));
        assert!(h.state().shell.navigation_pending());
        h.settle();
        assert!(!h.state().shell.navigation_pending());
        assert_eq!(h.state().shell.location().param("to"), "b");
    }

    pub fn a_view_or_chat_change_loads_nothing() {
        let mut h = boot();
        let version = h.state().page.threads_version;
        run(&mut h, |s, b, tx| {
            let next = [("view", Some("guide")), ("ask", Some("t1"))];
            s.shell.navigate_params(&next, false, Nav::default(), b, tx)
        });
        assert!(!h.state().shell.navigation_pending());
        assert_eq!(h.state().shell.location().param("view"), "guide");
        h.settle();
        assert_eq!(h.state().page.threads_version, version);
    }

    pub fn reload_restores_chat_once() {
        let mut h = boot();
        run(&mut h, |s, b, tx| {
            s.shell
                .navigate_params(&[("ask", Some("t1"))], false, Nav::default(), b, tx)
        });
        run(&mut h, |s, b, _| reload(s, b, true));
        h.settle();
        // the page's sync handed it to D5 once (D5-R69): the fake payload has no thread "t1", so
        // `open_lens` opens nothing, and a restored `?ask` stays until the panel next changes
        assert_eq!(h.state_mut().shell.restored_chat(), None);
        assert_eq!(
            (h.state().threads.open.as_deref(), h.state().threads.panel),
            (None, false)
        );
        assert_eq!(h.state().shell.location().param("ask"), "t1");
    }

    pub fn theme_and_back() {
        let mut h = boot();
        run(&mut h, |s, b, tx| {
            s.shell
                .navigate_params(&[("view", Some("map"))], false, Nav::default(), b, tx)
        });
        run(&mut h, |s, b, tx| {
            s.shell.navigate(Location::new(Route::Theme), Nav::default(), b, tx)
        });
        h.frame();
        assert!(h.find_key("theme-page").is_some());
        run(&mut h, |s, _, tx| theme_back(s, tx));
        assert_eq!(h.state().shell.location().param("view"), "map");
        assert!(
            !h.state().shell.navigation_pending(),
            "back to the loaded page loads nothing"
        );
    }
}
