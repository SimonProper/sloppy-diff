//! owner: D7-WP7 — 70 §6.8 R60–R63: keep_fresh, refresh, on_event

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::Tx;
use sloppy_core::types::DiffMode;

use crate::AppState;
use crate::bridge::Bridge;
pub use crate::ui::shell::{ReloadDone, ShellEvent};
use crate::ui::shell::{invalidate_all, invalidate_page};

/// The PR page polls this often (D7-R61).
pub const POLL: Duration = Duration::from_secs(30);
/// A tick this soon after the last reload does nothing (D7-R62).
const QUIET: Duration = Duration::from_secs(5);

/// What D1's `keep_fresh` call set up (D7-R61, R63), and the old module's `last` / `busy`.
#[derive(Default)]
pub struct FreshUi {
    /// D1 sets it per mode: on while the Main route is shown
    pub fresh_enabled: bool,
    /// poll every 30 s (mode == pr)
    pub poll: bool,
    /// D1's "refresh the PR list query"
    pub also: Option<Rc<dyn Fn(&mut AppState, &Bridge<AppState>)>>,
    /// when the page was last reloaded by a write or a tick
    pub last: Option<Instant>,
    /// a tick's reload is in flight
    pub busy: bool,
    /// the working tree changed while one was: one more once it's done
    again: bool,
    /// the worktrees' change counts last seen (`WorktreeSnapshot::changes`)
    seen: HashMap<String, u64>,
    /// the next poll tick
    due: Option<Instant>,
}

/// D7-R61: D1 calls it on entering the Main route (and on each page), for every page mode.
pub fn keep_fresh(s: &mut AppState, tx: &mut Tx, poll: bool, also: Rc<dyn Fn(&mut AppState, &Bridge<AppState>)>) {
    let now = Instant::now();
    let f = &mut s.pr.fresh;
    f.fresh_enabled = true;
    f.poll = poll;
    f.also = Some(also);
    // focusing the window as it lands isn't a reason to reload
    f.last = Some(now);
    f.due = poll.then(|| now + POLL);
    if poll {
        tx.wake_after(POLL);
    }
}

/// D7-R60: after every successful write; reloads the page and every query. Never errors: the write is on GitHub
/// already and the next load catches up.
pub fn refresh(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone {
    s.pr.fresh.last = Some(Instant::now());
    invalidate_all(s, b)
}

/// D7-R61/R62: window focus gained or became visible → `tick`.
pub fn on_event(s: &mut AppState, b: &Bridge<AppState>, _event: ShellEvent) {
    tick(s, b);
}

/// D7-R62: reload only the page (a query left from another range would close the language servers the visible one
/// uses), after D1's `also`. Skipped while hidden, busy, navigating, or within 5 s of the last reload.
/// True when it started one.
pub fn tick(s: &mut AppState, b: &Bridge<AppState>) -> bool {
    let now = Instant::now();
    let f = &s.pr.fresh;
    let recent = f.last.is_some_and(|l| now.duration_since(l) < QUIET);
    if !f.fresh_enabled || !s.shell.visible() || f.busy || s.shell.navigation_pending() || recent {
        return false;
    }
    if let Some(also) = s.pr.fresh.also.clone() {
        also(s, b);
    }
    reload(s, b);
    true
}

/// Reloads the page behind what's shown, one at a time.
fn reload(s: &mut AppState, b: &Bridge<AppState>) {
    let f = &mut s.pr.fresh;
    f.busy = true;
    f.last = Some(Instant::now());
    let done = invalidate_page(s, b);
    let again = b.clone();
    b.command(
        async move {
            let _ = done.await;
            Ok(())
        },
        move |s, _, _: sloppy_core::Result<()>| {
            s.pr.fresh.busy = false;
            if std::mem::take(&mut s.pr.fresh.again) {
                worktree_changed(s, &again);
            }
        },
    );
}

/// The working tree shown changed: its diff is reloaded with no quiet time, an agent's edit showing as it's made.
/// One reload at a time, and one more after it for what changed meanwhile: the last change is always shown, and
/// a file that keeps changing can't hold the diff off. Hidden, the window's next show reloads it.
fn worktree_changed(s: &mut AppState, b: &Bridge<AppState>) {
    let f = &mut s.pr.fresh;
    if f.busy {
        f.again = true;
    } else if f.fresh_enabled && s.shell.visible() && !s.shell.navigation_pending() {
        reload(s, b);
    }
}

/// The worktrees' watcher told of a change (the strip's snapshot, looked at each poll): the file open from that
/// working tree is read again, and the uncommitted diff of it reloaded. No other mode: a commit's diff is what
/// it was, and a pull request's reload asks GitHub.
pub fn poll_worktrees(s: &mut AppState, b: &Bridge<AppState>) {
    let Some(now) = s.shell.strip.trees.q.current.as_ref().map(|w| &w.changes) else {
        return;
    };
    if *now == s.pr.fresh.seen {
        return;
    }
    let seen = std::mem::replace(&mut s.pr.fresh.seen, now.clone());
    // a worktree first seen has changed nothing yet
    let rose = |path: &str| seen.get(path).is_some_and(|was| s.pr.fresh.seen.get(path) > Some(was));
    let changed: Vec<String> = seen.keys().filter(|p| rose(p)).cloned().collect();
    crate::ui::shell::browse::reread(s, &changed);
    let local = |d: &sloppy_core::types::PageData| d.mode == DiffMode::Worktree && changed.contains(&d.repo);
    if s.shell.page_data().is_some_and(local) {
        worktree_changed(s, b);
    }
}

/// The 30 s poll tick (D7-R61), from D1's `AppSpec::poll`; true when state changed.
pub fn poll(s: &mut AppState, tx: &mut Tx, b: &Bridge<AppState>) -> bool {
    let f = &mut s.pr.fresh;
    let now = Instant::now();
    if !(f.fresh_enabled && f.poll && f.due.is_some_and(|d| now >= d)) {
        return false;
    }
    f.due = Some(now + POLL);
    tx.wake_after(POLL);
    tick(s, b)
}
