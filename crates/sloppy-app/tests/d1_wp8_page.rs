//! owner: D1-WP8 — 10 §6.8–6.9, §7.1–7.6: the page on D3a's fixture (Headless, real git), M1 as far as merged
//! components allow. The pure orchestrator rules (body table, lane steps, set_mode, …) are unit tests in page.rs.

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::DiffHost;
use sloppy_app::ui::shell::files_host;
use sloppy_app::ui::shell::router::window_key;
use sloppy_app::ui::shell::{Nav, root};
use sloppy_core::types::{DiffMode, repo_name};
use sloppy_git::testing::Fixture;

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    root(s, cx)
}

fn boot() -> Headless<AppState> {
    sloppy_core::init_for_tests();
    let mut h = Headless::new(AppState::default(), view, (1440.0, 900.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    // AppSpec::on_key, as main.rs sets it
    h.rt.on_key = Some(window_key);
    h.with_pending(move || p.pending())
}

fn open(h: &mut Headless<AppState>, root: &str, query: &[(&str, &str)]) {
    let mut to = Location::new(Route::Diff);
    to.set("repo", root);
    for (k, v) in query {
        to.set(k, v);
    }
    h.rt.update(|s, tx| {
        let b = s.shell.bridge().clone();
        s.shell.navigate(to, Nav::default(), &b, tx);
    });
    h.settle();
    // the page's sync marker and the views it unlocks
    for _ in 0..3 {
        h.frame();
    }
}

fn param(h: &Headless<AppState>, k: &str) -> String {
    h.state().shell.location().param(k).to_string()
}

/// M1 (04 §7): an unsaved edit to src/cart.ts shows in Uncommitted mode.
#[test]
fn m1_uncommitted_edit() {
    let f = Fixture::create();
    f.write("src/cart.ts", "export const edited = 1;\n");
    let mut h = boot();
    open(&mut h, f.root(), &[]);
    let data = h.state().shell.page_data().expect("the page loaded");
    assert_eq!(data.mode, DiffMode::Worktree);
    // D1-R5's title is set by the router from this
    assert_eq!(
        format!("{} · sloppy code", repo_name(&data.repo)),
        format!("{} · sloppy code", repo_name(f.root()))
    );
    assert!(h.find_key("page-header").is_some());
    assert!(h.find_key("page-mode-bar").is_some());
    assert!(h.find_text("Uncommitted").is_some(), "the mode control");
    assert!(h.find_text("1 file").is_some(), "the file count");
    assert!(h.find_key("title-bar").is_some(), "the WorktreeStrip");
}

#[test]
fn m1_cart_header_renders() {
    let f = Fixture::create();
    f.write("src/cart.ts", "export const edited = 1;\n");
    let mut h = boot();
    open(&mut h, f.root(), &[]);
    // the files host's header row (keyed by file id; src/cart.ts is the only change) and the edited line
    let files = files_host::host(h.state()).files();
    assert_eq!(files.len(), 1);
    let id = &files[0];
    assert!(
        h.find_key(&format!("{id}/Header")).is_some(),
        "the src/cart.ts header row"
    );
    assert!(h.find_text("cart.ts").is_some());
    assert!(
        h.find_text("export const edited = 1;").is_some(),
        "the edited line's row"
    );
}

/// D1-R93 row 11: nothing uncommitted on a clean checkout.
#[test]
fn clean_worktree_has_no_changes() {
    let f = Fixture::create();
    let mut h = boot();
    open(&mut h, f.root(), &[]);
    assert!(h.find_text("No changes").is_some());
    assert!(h.find_text("Nothing uncommitted.").is_some());
    assert!(
        h.find_key("page-band").is_some(),
        "full-width bodies sit under the band"
    );
}

/// D1-R93 row 5: an unknown revision is an error card.
#[test]
fn bad_revision_shows_the_error_card() {
    let f = Fixture::create();
    let mut h = boot();
    open(&mut h, f.root(), &[("from", "no-such-ref"), ("to", "HEAD")]);
    assert!(h.find_text("Couldn't read a diff").is_some());
}

/// D1-R93 row 10 and D1-R65: a range without a guide; the band holds the view tabs.
#[test]
fn range_without_a_guide() {
    let f = Fixture::create();
    let mut h = boot();
    open(
        &mut h,
        f.root(),
        &[("from", "main"), ("to", "change"), ("view", "guide")],
    );
    assert!(h.find_text("No guide for this range yet").is_some());
    assert!(h.find_key("page-band").is_some());
    for tab in ["Diff", "Guide"] {
        assert!(h.find_text(tab).is_some(), "view tab {tab}");
    }
}

/// D1-R90: `[` steps to the older commit, `]` back; a modal stops both (D1-R91).
#[test]
fn brackets_step_commits() {
    let f = Fixture::create();
    let mut h = boot();
    open(&mut h, f.root(), &[("commit", "change")]);
    assert_eq!(h.state().shell.page_data().unwrap().mode, DiffMode::Commit);
    let start = param(&h, "commit");
    // `[` is ignored until the commit steps have loaded (async); under load that can trail `open`, so press again
    // (bounded) while it is still ignored: an accepted press changes the location at once
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        h.key("[");
        h.settle();
        if param(&h, "commit") != start || std::time::Instant::now() > until {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let older = param(&h, "commit");
    assert_ne!(older, start, "[ went to the older commit");
    // a dialog's layer turning the page keys off: actions::tests::a_binding_in_a_layer_below_the_top_is_skipped
    // (a layer pushed here lasts only until the next view pass, which the async step reload can trigger)
    // the steps reload for the new commit (async): retry `]` (bounded) like `[` above
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        h.key("]");
        h.settle();
        if param(&h, "commit") != older || std::time::Instant::now() > until {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_ne!(param(&h, "commit"), older, "] went back to a newer commit");
}
