//! owner: D1-WP5 — 10 §6.10 R94–R103, §7.2: WorktreeStrip
//! The title bar: the repo, its pull requests, and a tab per open worktree (the main checkout
//! first) or pull request read without one. The view records its props, so the state-only entry
//! points (⌘W's `close_here`, ⌘1–9's tab actions) know which tab is `here`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt;
use rune::{Anim, Color, Cx, Drag, El, Phase, Span, TextStyle, Tx, col, el, rich, row, text};
use sloppy_core::prefs::{keys as pref_keys, prefs};
use sloppy_core::types::{PrSummary, SessionSummary, WorktreeSnapshot, WorktreeStatus};

use super::pickers::repo_button::repo_button;
use super::places::{
    Glyph, Place, Tabs, first_tabs, linked_pr, loudest, move_tab, ordered, read_tabs, reordered, save_tabs, signal,
    tab_keys, worktree_of_pr,
};
use super::router::Nav;
use crate::AppState;
use crate::actions::Action;
use crate::bridge::{Bridge, LiveQuery, Query};
use crate::nav::{Location, Route};
use crate::ui::visual::icons::icon_sw;
use crate::ui::visual::motion::{PULSE, TW_150_OUT};
use crate::ui::visual::primitives::depth;
use crate::ui::visual::space;
use crate::ui::visual::type_ as ty;
use crate::ui::visual::{
    Depth, Icon, PopoverProps, Radius, TITLE_BAR_INSET_MAC, TriggerProps, alpha, icon, logo, popover, popover_panel, t,
    theme_toggle,
};

/// The tab slide and the dragged tab's settle (D1-R99).
const SLIDE: Duration = Duration::from_millis(150);
/// The tab scroller, the scope of D1-R102's reveal.
const TABS: &str = "strip-tabs";

/// `Shell.strip`.
#[derive(Default)]
pub struct StripState {
    pub(crate) dragging: Option<DragState>,
    pub(crate) choosing: bool,
    /// D1-R96: the href the tabs were last opened for; written by the view
    pub(crate) opened_for: RefCell<String>,
    /// `follow_worktrees(main, fetch)`, one per window, shared with the page (D1-R68)
    pub(crate) trees: LiveQuery<WorktreeSnapshot>,
    /// `get_pull_requests(main)`: None until it answers, Some(None) without gh or a GitHub remote
    pub(crate) prs: Query<Option<Vec<PrSummary>>>,
    /// the (main, fetch) the two follow
    pub(crate) following: Option<(String, bool)>,
    /// the last view run's props; written by the view
    pub(crate) shown: RefCell<Option<Shown>>,
    /// a drag ended over its tab, so the release's press isn't a click (D1-R99 step 6)
    dragged: bool,
    /// `keys.len()` when the `here` tab was last scrolled into view (D1-R102)
    revealed: usize,
}

/// A tab drag in progress (D1-R99).
#[derive(Default)]
pub struct DragState {
    key: String,
    /// `key`'s index in its group, and where it would land
    from: usize,
    to: usize,
    /// what the others slide by: the dragged tab's width and the gap after it
    room: f32,
    /// the dragged tab's offset
    dx: f32,
    /// let go: it settles into its gap, then the order is saved
    released: bool,
}

/// What the strip was last drawn for.
#[derive(Clone)]
pub(crate) struct Shown {
    main: String,
    place: Place,
    /// the location it was drawn on: a stale record (another route since) is ignored
    href: String,
}

/// The view's derived values (the old component's `$derived`s).
struct Strip<'a> {
    main: &'a str,
    trees: Option<&'a [WorktreeStatus]>,
    /// None: not answered yet (`undefined`); Some(None): `null`
    prs: Option<Option<&'a [PrSummary]>>,
    here: String,
    saved: Option<Tabs>,
    tabs: Option<Tabs>,
    keys: Vec<String>,
}

impl<'a> Strip<'a> {
    fn of(s: &'a AppState, main: &'a str, place: &Place) -> Strip<'a> {
        let st = &s.shell.strip;
        // another repo's results don't count while this one's load
        let ours = st.following.as_ref().is_some_and(|(m, _)| m == main);
        let trees = st
            .trees
            .q
            .current
            .as_ref()
            .filter(|_| ours)
            .map(|w| w.worktrees.as_slice());
        let prs = st.prs.current.as_ref().filter(|_| ours).map(|p| p.as_deref());
        let list = prs.flatten().unwrap_or(&[]);
        let here = match place {
            Place::Prs => "prs".to_string(),
            Place::Tree { path } => path.clone(),
            // a PR is read in a worktree only when it's checked out there, else in the main checkout
            Place::Pr { root, .. } if root != main => root.clone(),
            Place::Pr { number, .. } => {
                let checkout = trees.and_then(|t| worktree_of_pr(*number, t, list));
                if checkout.is_some_and(|t| t.tree.path == main) {
                    main.to_string()
                } else {
                    format!("#{number}")
                }
            }
        };
        let saved = read_tabs(main);
        let tabs = saved.clone().or_else(|| trees.map(|t| first_tabs(t, list)));
        let keys = match (&tabs, trees) {
            (Some(tabs), Some(trees)) => tab_keys(tabs, trees, list),
            _ => Vec::new(),
        };
        Strip {
            main,
            trees,
            prs,
            here,
            saved,
            tabs,
            keys,
        }
    }

    fn list(&self) -> &'a [PrSummary] {
        self.prs.flatten().unwrap_or(&[])
    }

    fn tree_at(&self, path: &str) -> Option<&'a WorktreeStatus> {
        self.trees?.iter().find(|t| t.tree.path == path)
    }

    /// What a tab is called where its key is listed (the palette): the worktree's branch, or the PR's number and
    /// title.
    fn name_of(&self, key: &str) -> String {
        match key.strip_prefix('#') {
            Some(n) => {
                let title = n
                    .parse::<u64>()
                    .ok()
                    .and_then(|n| self.list().iter().find(|p| p.number == n));
                title.map_or_else(|| format!("#{n}"), |p| format!("#{n} {}", p.title.trim()))
            }
            None => self.tree_at(key).map_or_else(|| key.to_string(), label),
        }
    }

    /// D1-R98.
    fn closable(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key) && key != self.main
    }

    /// D1-R101's hint, the tab's action's shortcut; the two leading spaces are intentional.
    fn shortcut(&self, key: &str) -> String {
        let n = match self.keys.iter().position(|k| k == key) {
            Some(i) if i + 1 == self.keys.len() => 9,
            Some(i) if i < 8 => i + 1,
            _ => return String::new(),
        };
        format!("  {}", go_to_tab(n, String::new(), "", None).hint().unwrap_or_default())
    }

    /// D1-R97: where you last were in the tab, else a worktree's agents or its changes.
    fn href_of(&self, key: &str) -> Location {
        let last: BTreeMap<String, String> = prefs()
            .get(&pref_keys::worktree_tabs_last(self.main))
            .unwrap_or_default();
        if let Some(mut to) = last
            .get(key)
            .and_then(|h| Location::parse_href(h))
            .filter(|to| self.owns(key, to))
        {
            // not a new session's empty field again, nor a session closed since
            to.delete("new");
            if let Some(id) = to.get("session").map(str::to_string) {
                let open = self
                    .tree_at(key)
                    .is_some_and(|t| t.tree.sessions.iter().any(|s| s.id == id && s.open));
                if !open {
                    to.delete("session");
                }
            }
            return to;
        }
        let mut to = Location::new(Route::Diff);
        if key == "prs" {
            to.set("repo", self.main);
            to.set("pr", "");
        } else if let Some(n) = key.strip_prefix('#') {
            to.set("repo", self.main);
            to.set("pr", n);
        } else if self
            .tree_at(key)
            .is_some_and(|t| t.tree.sessions.iter().any(|s| s.open))
        {
            to.route = Route::Agents;
            to.set("repo", self.main);
            to.set("cwd", key);
        } else {
            to.set("repo", key);
        }
        to
    }
}

/// `t.branch ?? "detached {head[..7]}"`.
fn label(t: &WorktreeStatus) -> String {
    let head = &t.tree.head;
    t.tree
        .branch
        .clone()
        .unwrap_or_else(|| format!("detached {}", head.get(..7).unwrap_or(head)))
}

fn number_of(key: &str) -> Option<u64> {
    key.strip_prefix('#')?.parse().ok()
}

mod last;
use last::remember;

mod view;

pub use self::view::*;

/// An element key for `key` (a path): Rune reads a `/` in a key as a key path.
fn keyed(kind: &str, key: &str) -> String {
    format!("{kind}:{}", key.replace('/', "\\"))
}

fn tab_key(key: &str) -> String {
    keyed("strip-tab", key)
}

/// The record the view left, if it's for the location on screen.
fn current(s: &AppState) -> Option<Shown> {
    let shown = s.shell.strip.shown.borrow().clone()?;
    (shown.href == s.shell.location().to_href()).then_some(shown)
}

// ---- data (D1-R68) ----

/// Points the strip's two queries at `(main, fetch)`; the view does this itself once laid out. Only a new repo
/// empties them: Agents ⇄ Diff flips `fetch`, and emptied tabs would replay their enter (UI-fixes #4).
/// D1-WP8 may call it earlier (it's a no-op when already following).
pub fn follow(s: &mut AppState, b: &Bridge<AppState>, main: &str, fetch: bool) {
    let want = (main.to_string(), fetch);
    if s.shell.strip.following.as_ref() == Some(&want) {
        return;
    }
    let moved = s.shell.strip.following.as_ref().is_none_or(|(m, _)| m != main);
    s.shell.strip.following = Some(want);
    if moved {
        (s.shell.strip.trees, s.shell.strip.prs) = Default::default();
        refresh_queries(s, b);
    }
    // ponytail: one subscription per window, the strip's; the agents page's own (D8) is a second one
    let repo = main.to_string();
    b.live(
        s,
        |s| &mut s.shell.strip.trees,
        move |_| sloppy_agents::follow_worktrees(repo, fetch).boxed(),
    );
}

/// D1's non-live query, `get_pull_requests(main)` (02 §4.3), for router::refresh_queries.
pub fn refresh_queries(s: &mut AppState, b: &Bridge<AppState>) {
    let Some((main, _)) = s.shell.strip.following.clone() else {
        return;
    };
    b.query(s, |s| &mut s.shell.strip.prs, async move {
        Ok(sloppy_gh::get_pull_requests(Path::new(&main)).await)
    });
}

// ---- actions (D1-R96..R101) ----

/// D1-R98 `go`.
fn go(s: &mut AppState, tx: &mut Tx, shown: &Shown, key: &str) {
    s.shell.strip.choosing = false;
    let v = Strip::of(s, &shown.main, &shown.place);
    if key == v.here {
        return;
    }
    let to = v.href_of(key);
    let b = s.shell.bridge().clone();
    s.shell.navigate(to, Nav::default(), &b, tx);
}

/// D1-R98 `close`: the tab goes, the worktree stays; closing the one you're on moves to the next.
fn close(s: &mut AppState, tx: &mut Tx, shown: &Shown, key: &str) {
    let v = Strip::of(s, &shown.main, &shown.place);
    let Some(tabs) = v.tabs.clone() else { return };
    if !v.closable(key) {
        return;
    }
    let i = v.keys.iter().position(|k| k == key).unwrap_or(0);
    let next = v
        .keys
        .get(i + 1)
        .or_else(|| v.keys.get(i.wrapping_sub(1)))
        .map_or("prs", String::as_str)
        .to_string();
    let here = v.here.clone();
    let tabs = match number_of(key) {
        Some(n) => Tabs {
            prs: tabs.prs.iter().copied().filter(|&m| m != n).collect(),
            preview: tabs.preview.filter(|&p| p != n),
            ..tabs
        },
        None => Tabs {
            closed: tabs.closed.iter().cloned().chain([key.to_string()]).collect(),
            ..tabs
        },
    };
    save_tabs(&shown.main, &tabs);
    if key == here {
        go(s, tx, shown, &next);
    }
}

/// D1-R98 `keep`: the preview gets a tab of its own.
fn keep(s: &AppState, shown: &Shown, n: u64) {
    let v = Strip::of(s, &shown.main, &shown.place);
    if let Some(tabs) = v.tabs.filter(|t| t.preview == Some(n)) {
        let prs = tabs.prs.iter().copied().chain([n]).collect();
        save_tabs(
            &shown.main,
            &Tabs {
                prs,
                preview: None,
                ..tabs
            },
        );
    }
}

/// The old `window.closeTab` (D1-R98): closes the tab on screen; false when it can't be closed.
/// For `menu::close_tab` (⌘W).
pub fn close_here(s: &mut AppState, tx: &mut Tx) -> bool {
    let Some(shown) = current(s) else { return false };
    let v = Strip::of(s, &shown.main, &shown.place);
    if !v.closable(&v.here) {
        return false;
    }
    let here = v.here.clone();
    close(s, tx, &shown, &here);
    true
}

/// D1-R101: ⌘1–⌘8 go to that tab, ⌘9 to the last, as in a browser (`key`: the tab, None = no such tab).
fn go_to_tab(n: usize, key: String, name: &str, shown: Option<Rc<Shown>>) -> Action {
    let label = match (n, name) {
        (_, name) if !name.is_empty() => format!("Go to {name}"),
        (9, _) => "Go to the last tab".to_owned(),
        _ => format!("Go to tab {n}"),
    };
    let some = shown.is_some() && !key.is_empty();
    Action::new(format!("worktree.tab-{n}"), label, move |s, tx| {
        if let Some(shown) = &shown {
            s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
            go(s, tx, shown, &key);
        }
    })
    .keys(&[&format!("mod+{n}")])
    .when(move |_| some)
}

/// ⌘⇧] and ⌘⇧[: the next and previous tab, wrapping, as in a browser (from the pull requests, the first and
/// the last).
fn tab_steps(keys: &[String], here: &str, shown: Rc<Shown>) -> [Action; 2] {
    use crate::actions::go;
    let at = keys.iter().position(|k| k == here);
    let keys = keys.to_vec();
    go::pair((go::TAB_NEXT, go::TAB_PREVIOUS), "tab", keys.len(), at, |i| {
        let (key, shown) = (keys[i].clone(), shown.clone());
        Rc::new(move |s, tx| self::go(s, tx, &shown, &key))
    })
}

/// D1-R99, browser-tab style: the tab follows the pointer along its group, the others slide
/// aside as it passes their middles, and let go it settles into the gap. `rects` are the group's
/// layout rects, as the view last read them.
fn drag(s: &mut AppState, d: &mut Drag, tx: &mut Tx, key: &str, group: &[String], rects: &[[f32; 4]]) {
    let st = &mut s.shell.strip;
    let Some(from) = group
        .iter()
        .position(|k| k == key)
        .filter(|_| rects.len() == group.len())
    else {
        return;
    };
    let own = rects[from];
    let right = |r: [f32; 4]| r[0] + r[2];
    match d.phase {
        Phase::Down => {
            st.dragged = false;
            st.dragging = None;
        }
        Phase::Move if st.dragging.as_ref().is_some_and(|g| g.released) => {}
        Phase::Move => {
            let pulled = d.dx;
            if st.dragging.is_none() {
                // under 4 px it's still a click
                if pulled.abs() < 4.0 {
                    return;
                }
                let gap = if rects.len() > 1 {
                    rects[1][0] - right(rects[0])
                } else {
                    0.0
                };
                st.dragging = Some(DragState {
                    key: key.to_string(),
                    from,
                    to: from,
                    room: own[2] + gap,
                    ..DragState::default()
                });
            }
            let Some(g) = st.dragging.as_mut() else { return };
            // along the strip, not past its first and last tabs
            let last = rects[rects.len() - 1];
            g.dx = pulled.max(rects[0][0] - own[0]).min(right(last) - right(own));
            let middle = own[0] + own[2] / 2.0 + g.dx;
            g.to = rects
                .iter()
                .enumerate()
                .filter(|&(i, r)| i != from && r[0] + r[2] / 2.0 < middle)
                .count();
            // the others slide on their own curve; the dragged one follows at once
            tx.animated();
        }
        Phase::Up => {
            let Some(g) = st.dragging.as_mut() else { return };
            if d.cancelled() {
                st.dragging = None;
                tx.instant();
                return;
            }
            st.dragged = true;
            g.released = true;
            g.dx = if g.to > from {
                right(rects[g.to]) - right(own)
            } else {
                rects[g.to][0] - own[0]
            };
            let over = group[g.to].clone();
            tx.animated();
            let b = s.shell.bridge().clone();
            b.command(
                async {
                    tokio::time::sleep(SLIDE).await;
                    Ok(())
                },
                move |s, tx, _| settle(s, tx, &over),
            );
        }
    }
}

/// D1-R99 step 5: the order is kept and the slides undone at once, so nothing moves as the tabs
/// are drawn again in their new order.
fn settle(s: &mut AppState, tx: &mut Tx, over: &str) {
    let Some(g) = s.shell.strip.dragging.take() else { return };
    tx.instant();
    let Some(shown) = s.shell.strip.shown.borrow().clone() else {
        return;
    };
    let v = Strip::of(s, &shown.main, &shown.place);
    let next = move_tab(&v.keys, &g.key, over);
    if let Some(tabs) = v.tabs.as_ref().filter(|_| next != v.keys) {
        save_tabs(&shown.main, &reordered(tabs, &next));
    }
}

/// §7.2 states, Headless (no Metal): the strip under a bare root, with its data set by hand.
#[cfg(test)]
mod tests;
