//! The navigation every page shares (`actions::go`): ⌃⌘H / ⌃⌘L and ⌃⌘1–9 the tab's places, ⌃⌘K / ⌃⌘J its
//! items. Run by id as the Go menu runs them, and by key with nothing focused.

use super::guide_layout::long_guide;
use super::*;
use crate::actions::{go, run_id};

fn with_branches(mut s: AppState) -> AppState {
    s.shell.data.as_mut().unwrap().branches = vec![sloppy_core::types::Branch {
        name: "feature".into(),
        kind: sloppy_core::types::BranchKind::Local,
        sha: "s".into(),
        current: true,
        date: String::new(),
        subject: String::new(),
    }];
    s
}

fn go_id(h: &mut Headless<AppState>, id: &'static str) -> bool {
    let mut ran = false;
    h.rt.update(|s, tx| ran = run_id(s, tx, id));
    ran
}

/// On a worktree the places are the Agents and comparisons row: Agents, Uncommitted, Branch, Range.
#[test]
fn place_keys_step_through_the_mode_row() {
    let mut h = connected(with_branches(page(DiffMode::Branch, "/?repo=r&branch=feature")));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    assert!(go_id(&mut h, go::PLACE_NEXT));
    assert_eq!(target(&h).get("from"), Some("HEAD~1"), "Branch → Range");
    assert!(go_id(&mut h, go::PLACE_PREVIOUS));
    assert_eq!(target(&h), loc("/?repo=r"), "Branch → Uncommitted");
    // ⌃⌘3 is the place on screen: nothing to do
    h.key("cmd+ctrl+3");
    assert_eq!(target(&h), loc("/?repo=r"));
    // vim's H, as LazyVim's previous buffer
    h.key("shift+h");
    assert_eq!(target(&h), loc("/?repo=r"), "Branch → Uncommitted");
    h.key("cmd+ctrl+1");
    assert_eq!(h.state().shell.location().route, Route::Agents);
}

/// A pull request read without a worktree has no mode row: its views are the places, wrapping.
#[test]
fn place_keys_step_a_pull_requests_views() {
    let pr = sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone());
    let mut s = with_branches(page(DiffMode::Pr, &format!("/?repo=r&pr={}", pr.number)));
    s.shell.data.as_mut().unwrap().inputs.pr = pr.number.to_string();
    let mut sel = selection(Some(("a", "b")));
    sel.pr = Some(pr);
    s.page.diff.payload.selection = Some(sel);
    s.page.diff.payload.files = files();
    let mut h = connected(s);
    assert_eq!(derive(h.state()).unwrap().view, View::Overview);
    assert!(go_id(&mut h, go::PLACE_NEXT));
    assert_eq!(target(&h).get("view"), Some("files"));
    assert!(go_id(&mut h, go::PLACE_PREVIOUS), "Overview wraps to Guide");
    assert_eq!(target(&h).get("view"), Some("guide"));
}

/// The Files view's items are its files: the next one from the one being read, wrapping to the first.
#[test]
fn item_keys_step_through_the_files() {
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 700.0));
    for _ in 0..10 {
        h.frame();
    }
    let ids = h.state().page.reading.ids().to_vec();
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_eq!(h.state().page.reading.current(), Some(ids[0].as_str()));
    assert!(go_id(&mut h, go::ITEM_NEXT));
    assert_eq!(h.state().page.jumped.as_deref(), Some(ids[1].as_str()));
    for _ in 0..10 {
        h.frame();
    }
    assert_eq!(
        h.state().page.reading.current(),
        Some(ids[1].as_str()),
        "the jump is read"
    );
    assert!(go_id(&mut h, go::ITEM_NEXT));
    assert_eq!(
        h.state().page.jumped.as_deref(),
        Some(ids[0].as_str()),
        "the last wraps to the first"
    );
}

/// Short files that all fit: the diff is at its end, so a jump can't scroll and no header moves. The file
/// jumped to is still the one being read, so the next step goes on from it.
#[test]
fn item_keys_go_on_where_a_jump_cant_scroll() {
    let diff: String = ["a", "b", "c", "d"]
        .map(|p| format!("diff --git a/{p}.ts b/{p}.ts\n--- a/{p}.ts\n+++ b/{p}.ts\n@@ -1 +1 @@\n-x\n+y\n"))
        .concat();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = Arc::new(sloppy_diff::parse_diff(&diff));
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 1400.0));
    for _ in 0..10 {
        h.frame();
    }
    let ids = h.state().page.reading.ids().to_vec();
    assert_eq!(ids.len(), 4, "{ids:?}");
    for want in [1, 2] {
        assert!(go_id(&mut h, go::ITEM_NEXT));
        for _ in 0..10 {
            h.frame();
        }
        assert_eq!(h.state().page.reading.current(), Some(ids[want].as_str()));
    }
}

/// The Files view's vim keys: `j` / `k` step through the hunks, `G` and `gg` go to the end and back, `⌃d` half a
/// viewport down; none of them while a field has the focus.
#[test]
fn vim_keys_move_through_the_diff() {
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 700.0));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    let settle = |h: &mut Headless<AppState>| {
        for _ in 0..20 {
            h.frame();
        }
        crate::ui::shell::files_host::scroll_y(h.state())
    };
    assert_eq!(settle(&mut h), 0.0);
    h.key("j");
    let first = settle(&mut h);
    h.key("j");
    let second = settle(&mut h);
    assert!(0.0 < first && first < second, "{first} {second}");
    h.key("k");
    assert_eq!(settle(&mut h), first, "back to the first hunk");
    h.key("shift+g");
    let end = settle(&mut h);
    assert!(end > second, "{end}");
    h.key("g");
    h.key("g");
    assert_eq!(settle(&mut h), 0.0);
    h.key("ctrl+d");
    let half = settle(&mut h);
    assert!(
        half > 200.0 && half < 400.0,
        "half of the 700 pt window less its bars: {half}"
    );
}

/// ⌃h puts the keyboard in the sidebar, ringed: `j` there goes to the next file, not the next hunk; `l` gives the
/// keyboard back to the page, where `j` is the next hunk again.
#[test]
fn ctrl_h_takes_j_and_k_to_the_sidebar() {
    use crate::ui::shell::sidebar::Pane;
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 700.0));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    for _ in 0..10 {
        h.frame();
    }
    let ring = |h: &Headless<AppState>| h.find_key("sidebar/focus").is_some();
    let ids = h.state().page.reading.ids().to_vec();
    h.key("ctrl+h");
    h.frame();
    assert_eq!((h.state().shell.pane, ring(&h)), (Pane::Sidebar, true));
    h.key("j");
    assert_eq!(h.state().page.jumped.as_deref(), Some(ids[1].as_str()), "the next file");
    h.key("l");
    h.frame();
    assert_eq!((h.state().shell.pane, ring(&h)), (Pane::Main, false));
    let before = crate::ui::shell::files_host::scroll_y(h.state());
    for _ in 0..20 {
        h.frame();
    }
    let at = crate::ui::shell::files_host::scroll_y(h.state());
    h.key("k");
    for _ in 0..20 {
        h.frame();
    }
    assert!(
        crate::ui::shell::files_host::scroll_y(h.state()) < at.max(before),
        "k is a hunk again"
    );
}

/// ⌘K opens the palette over the page's actions; typing narrows it, ↵ runs the picked one and closes it, and
/// what can't run here isn't listed.
#[test]
fn the_palette_runs_what_the_page_has() {
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 700.0));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    for _ in 0..10 {
        h.frame();
    }
    h.key("cmd+k");
    h.frame();
    assert!(h.state().shell.palette.is_some());
    assert!(h.find_text("Next hunk").is_some());
    assert!(h.find_text("Close the sidebar").is_none(), "nothing to close");
    h.type_text("next hunk");
    h.frame();
    h.key("enter");
    for _ in 0..20 {
        h.frame();
    }
    assert!(h.state().shell.palette.is_none());
    assert!(crate::ui::shell::files_host::scroll_y(h.state()) > 0.0, "the next hunk");
    h.key("shift+/");
    h.frame();
    assert!(h.state().shell.palette.is_some(), "? opens it too");
    h.key("escape");
    h.frame();
    assert!(h.state().shell.palette.is_none());
}

/// A narrow window's sidebar is a rail: ⌃h opens it with the keyboard in it, `j` steps a file and leaves it open,
/// and one Escape gives the keyboard back and folds it (the rail's own Escape doesn't take it first).
#[test]
fn the_sidebar_keys_on_a_rail() {
    use crate::ui::shell::sidebar::Pane;
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (900.0, 700.0));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    for _ in 0..10 {
        h.frame();
    }
    let opened = |h: &Headless<AppState>| h.state().shell.sidebars.values().any(|st| st.opened);
    assert!(!opened(&h), "a folded rail");
    h.key("ctrl+h");
    h.frame();
    assert!(opened(&h) && h.state().shell.pane == Pane::Sidebar);
    h.key("j");
    h.frame();
    assert!(opened(&h), "stepping a file leaves it open");
    h.key("escape");
    h.frame();
    assert_eq!((opened(&h), h.state().shell.pane), (false, Pane::Main), "one Escape");
    // another place gives the keyboard back too
    h.key("ctrl+h");
    h.key("shift+h");
    assert_eq!(h.state().shell.pane, Pane::Main);
}

/// `/` and ⌘F only where the find bar is: on a pull request's Overview they open nothing unseen.
#[test]
fn find_keys_only_where_the_bar_is() {
    let pr = sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone());
    let mut s = with_branches(page(DiffMode::Pr, &format!("/?repo=r&pr={}", pr.number)));
    s.shell.data.as_mut().unwrap().inputs.pr = pr.number.to_string();
    let mut sel = selection(Some(("a", "b")));
    sel.pr = Some(pr);
    s.page.diff.payload.selection = Some(sel);
    s.page.diff.payload.files = files();
    let mut h = connected(s);
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    assert_eq!(derive(h.state()).unwrap().view, View::Overview);
    h.key("/");
    h.key("cmd+f");
    assert!(!h.state().diff.find.open);
    // nor asking about lines, with none shown
    h.key("a");
    assert!(h.state().threads.cursor.is_none(), "no pick started on the Overview");
    // `g d` goes to the diff, where `/` opens the bar
    h.key("g");
    h.key("d");
    assert_eq!(target(&h).get("view"), Some("files"));
}

/// `g` and a place's first letter go to it: `g b` Branch from Uncommitted, `g a` Agents.
#[test]
fn g_letters_go_to_places() {
    let mut h = connected(with_branches(page(DiffMode::Worktree, "/?repo=r")));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    h.key("g");
    h.key("b");
    assert_eq!(target(&h).get("branch"), Some("feature"));
    h.key("g");
    h.key("a");
    assert_eq!(h.state().shell.location().route, Route::Agents);
}
