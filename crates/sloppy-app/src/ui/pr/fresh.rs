//! owner: D7-WP7 — 70 §6.8 R60–R63: keep_fresh, refresh, on_event

use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::Tx;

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
    let f = &mut s.pr.fresh;
    f.busy = true;
    f.last = Some(now);
    if let Some(also) = f.also.clone() {
        also(s, b);
    }
    let done = invalidate_page(s, b);
    b.command(
        async move {
            let _ = done.await;
            Ok(())
        },
        |s, _, _: sloppy_core::Result<()>| s.pr.fresh.busy = false,
    );
    true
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
