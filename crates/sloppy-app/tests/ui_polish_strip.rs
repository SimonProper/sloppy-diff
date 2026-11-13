//! The worktree strip lives in the window root, not in a route's page: switching between the Agents and Diff
//! routes keeps its tabs mounted and at rest, so they don't replay their enter animation (UI-fixes 2026-11-12 #4).

use std::time::Duration;

use rune::Tx;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::{Nav, root};

fn go(h: &mut Headless<AppState>, route: Route, repo: &str) {
    let mut to = Location::new(route);
    to.set("repo", repo);
    h.updates().update(move |s: &mut AppState, tx: &mut Tx| {
        let b = s.shell.bridge().clone();
        s.shell.navigate(to, Nav::default(), &b, tx);
    });
}

/// Every strip tab's path and whether it is at rest (opaque, unscaled, not moving, not leaving).
fn tabs(h: &Headless<AppState>) -> Vec<(String, bool)> {
    h.rt.elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("strip-tab:")))
        .map(|e| (e.path, !e.exiting && e.opacity == 1.0 && e.scale == 1.0 && !e.moving))
        .collect()
}

/// Frames (letting the fixture feeds answer between them) across which the tabs must stay exactly `want`.
fn hold(h: &mut Headless<AppState>, want: &[(String, bool)], what: &str) {
    for i in 0..60 {
        h.frame();
        assert_eq!(tabs(h), want, "{what}, frame {i}: the tabs left or re-entered");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn switching_routes_keeps_the_strip_tabs_at_rest() {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let repo = "/ui-polish-strip";
    let mut h = Headless::new(AppState::default(), root, (1440.0, 900.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    go(&mut h, Route::Diff, repo);
    h.settle();
    for _ in 0..180 {
        h.frame();
    }
    let before = tabs(&h);
    assert!(!before.is_empty() && before.iter().all(|(_, rest)| *rest), "{before:?}");
    // Diff (the strip follows without fetching) ⇄ Agents (with): the worktrees stay while the feed restarts
    go(&mut h, Route::Agents, repo);
    hold(&mut h, &before, "to Agents");
    go(&mut h, Route::Diff, repo);
    hold(&mut h, &before, "back to Diff");
    // a route whose data hasn't answered yet keeps the strip too
    go(&mut h, Route::Diff, "/ui-polish-strip-other");
    h.frame();
    assert_eq!(tabs(&h), before, "the strip left while the page loads");
}
