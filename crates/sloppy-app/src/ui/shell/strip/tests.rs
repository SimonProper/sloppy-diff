use std::cell::Cell;

use rune::{Cx, Mods};
use sloppy_core::types::{FetchState, SessionStatus, Sync, Worktree};

use super::*;
use crate::testing::Headless;
use crate::ui::visual::PopoverStack;

thread_local! {
    static PROPS: RefCell<(String, Place)> = const { RefCell::new((String::new(), Place::Prs)) };
    /// the first frame is built before the test can connect the Bridge
    static READY: Cell<bool> = const { Cell::new(false) };
    /// the root shows the held strip, as it does while the next page loads
    static HELD: Cell<bool> = const { Cell::new(false) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    let root = col().key("root").w_full().h_full();
    if !READY.get() {
        return root;
    }
    let (main, place) = PROPS.with(|p| p.borrow().clone());
    let strip = match HELD.get() {
        true => held_strip(s, cx, false),
        false => Some(worktree_strip(s, cx, s.shell.bridge(), &main, &place, false, true)),
    };
    root.children(strip).children(PopoverStack::layer())
}

fn session(id: &str) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        cwd: String::new(),
        title: format!("{id} task"),
        status: SessionStatus::Idle,
        waiting: false,
        updated_at: 0.0,
        claude: false,
        open: true,
        unread: false,
        failed: false,
    }
}

fn tree(path: &str, main: bool, sessions: Vec<SessionSummary>) -> WorktreeStatus {
    WorktreeStatus {
        tree: Worktree {
            path: path.into(),
            branch: Some(path.rsplit('/').next().unwrap_or(path).into()),
            head: "0123456789abcdef".into(),
            main,
            sessions,
        },
        sync: Sync::default(),
    }
}

fn pr(number: u64, head: &str) -> PrSummary {
    PrSummary {
        number,
        title: format!("Fix {number}"),
        author: "me".into(),
        head_ref_name: head.into(),
        base_ref_name: "main".into(),
        is_draft: false,
        updated_at: String::new(),
        review_decision: None,
        mine: false,
        requested: false,
        reviewed: None,
        stack: None,
    }
}

/// `main` with trees /m (main), /m-a (one open session), /m-quiet; `here` = `place`.
fn boot(
    main: &str,
    place: Place,
    trees: Option<Vec<WorktreeStatus>>,
    prs: Option<Vec<PrSummary>>,
) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    READY.set(false);
    PROPS.with(|p| *p.borrow_mut() = (main.to_string(), place));
    let mut h = Headless::new(AppState::default(), view, (1200.0, 600.0));
    let b = Bridge::for_test(h.updates());
    let main = main.to_string();
    // through `update`, so the view runs again
    h.rt.update(move |s, _| {
        s.shell.connect(b, || true);
        s.shell.location = Location::parse_href(&format!("/?repo={main}")).unwrap();
        s.shell.strip.following = Some((main, false));
        if let Some(worktrees) = trees {
            let snap = WorktreeSnapshot {
                worktrees,
                base: None,
                fetch: FetchState::default(),
                changes: Default::default(),
            };
            Bridge::<AppState>::set(&mut s.shell.strip.trees.q, snap);
        }
        if let Some(prs) = prs {
            Bridge::<AppState>::set(&mut s.shell.strip.prs, Some(prs));
        }
        READY.set(true);
    });
    h.frame();
    h.frame();
    h
}

fn three(main: &str) -> Vec<WorktreeStatus> {
    vec![
        tree(main, true, vec![]),
        tree(&format!("{main}-a"), false, vec![session("a")]),
        tree(&format!("{main}-quiet"), false, vec![]),
    ]
}

fn keys_shown(h: &Headless<AppState>) -> Vec<String> {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| {
            e["key"]
                .as_str()?
                .strip_prefix("strip-tab:")
                .map(|k| k.replace('\\', "/"))
        })
        .collect()
}

fn run<T>(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState, &mut Tx) -> T) -> T {
    let mut out = None;
    h.rt.update(|s, tx| out = Some(f(s, tx)));
    h.frame();
    out.unwrap()
}

fn going_to(h: &Headless<AppState>) -> Option<String> {
    let s = h.state();
    s.shell.navigating_to().map(Location::to_href).or_else(|| {
        let at = s.shell.location().to_href();
        (s.shell.location().route != Route::Diff).then_some(at)
    })
}

#[test]
fn empty_while_loading_shows_no_tabs() {
    let h = boot("/t/strip/empty", Place::Prs, None, None);
    assert!(h.find_key("title-bar").is_some());
    assert!(h.find_text("Pull requests").is_some());
    assert!(keys_shown(&h).is_empty());
    // nothing answered yet: no tabs were saved
    assert_eq!(read_tabs("/t/strip/empty"), None);
}

#[test]
fn the_strip_follows_its_main_once_laid_out() {
    sloppy_core::init_for_tests();
    READY.set(false);
    PROPS.with(|p| *p.borrow_mut() = ("/t/strip/feed".into(), Place::Prs));
    let mut h = Headless::new(AppState::default(), view, (1200.0, 600.0));
    let b = Bridge::for_test(h.updates());
    h.rt.update(move |s, _| {
        s.shell.connect(b, || true);
        READY.set(true);
    });
    h.frame();
    h.frame();
    let st = &h.state().shell.strip;
    assert_eq!(st.following, Some(("/t/strip/feed".to_string(), false)));
    assert!(st.prs.loading || st.prs.current.is_some());
}

#[test]
fn selected_tab_first_look_is_saved() {
    let main = "/t/strip/sel";
    let a = format!("{main}-a");
    let h = boot(main, Place::Tree { path: a.clone() }, Some(three(main)), Some(vec![]));
    // the quiet worktree starts closed (D1-R58), the first look is kept (D1-R96)
    assert_eq!(keys_shown(&h), vec![main.to_string(), a.clone()]);
    assert_eq!(read_tabs(main).map(|t| t.closed), Some(vec![format!("{main}-quiet")]));
    // the tab on screen has its closer; the main checkout's never does
    assert!(h.find_key(&keyed("strip-close", &a)).is_some());
    assert!(h.find_key(&keyed("strip-close", main)).is_none());
    // and where you are in it is remembered
    let last: BTreeMap<String, String> = prefs().get(&pref_keys::worktree_tabs_last(main)).unwrap();
    assert_eq!(last.get(&a).map(String::as_str), Some("/?repo=%2Ft%2Fstrip%2Fsel"));
}

#[test]
fn dirty_worktree_shows_its_counts_pr_and_signal() {
    let main = "/t/strip/dirty";
    let mut trees = three(main);
    trees[1].sync.added = 3;
    trees[1].sync.removed = 1;
    trees[1].tree.branch = Some("fix-login".into());
    trees[1].tree.sessions[0].unread = true;
    let h = boot(
        main,
        Place::Tree { path: main.into() },
        Some(trees),
        Some(vec![pr(7, "fix-login")]),
    );
    assert!(h.find_text("+3 −1").is_some());
    assert!(h.find_text("#7").is_some());
    assert!(h.find_text("fix-login").is_some());
    let tree = h.tree();
    let labels: Vec<&str> = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["label"].as_str())
        .collect();
    assert!(labels.contains(&"Done, not looked at yet:"), "{labels:?}");
    // the PR button counts the PRs
    assert!(h.find_text("1").is_some());
}

#[test]
fn closing_the_tab_on_screen_moves_to_the_next() {
    let main = "/t/strip/close";
    let a = format!("{main}-a");
    let mut h = boot(main, Place::Tree { path: a.clone() }, Some(three(main)), Some(vec![]));
    h.click(&keyed("strip-close", &a));
    assert_eq!(read_tabs(main).map(|t| t.closed.contains(&a)), Some(true));
    // `a` was last: the one before it, the main checkout, with no session → its changes
    assert_eq!(going_to(&h).as_deref(), Some("/?repo=%2Ft%2Fstrip%2Fclose"));
}

#[test]
fn close_here_is_false_on_the_main_checkout() {
    let main = "/t/strip/main";
    let mut h = boot(main, Place::Tree { path: main.into() }, Some(three(main)), Some(vec![]));
    assert!(!run(&mut h, close_here));
    PROPS.with(|p| {
        p.borrow_mut().1 = Place::Tree {
            path: format!("{main}-a"),
        }
    });
    run(&mut h, |_, _| ());
    assert!(run(&mut h, close_here));
    assert_eq!(
        read_tabs(main).map(|t| t.closed.contains(&format!("{main}-a"))),
        Some(true)
    );
    // another route since the strip was drawn: nothing to close
    h.state_mut().shell.location = Location::new(Route::Theme);
    assert!(!run(&mut h, close_here));
}

#[test]
fn hovering_a_tab_reveals_its_closer() {
    let main = "/t/strip/hover";
    let a = format!("{main}-a");
    let b = format!("{main}-b");
    let mut trees = three(main);
    trees.push(tree(&b, false, vec![session("b")]));
    let mut h = boot(main, Place::Tree { path: a.clone() }, Some(trees), Some(vec![]));
    let close_b = keyed("strip-close", &b);
    let (x, y) = h.rt.find(&close_b).expect("b's closer");
    h.rt.pointer_move(x, y);
    h.frame();
    h.click(&close_b);
    assert_eq!(read_tabs(main).map(|t| t.closed.contains(&b)), Some(true));
    // not the tab on screen: no navigation
    assert_eq!(going_to(&h), None);
}

#[test]
fn keyboard_cmd_digits_go_to_tabs() {
    let main = "/t/strip/keys";
    let mut h = boot(main, Place::Tree { path: main.into() }, Some(three(main)), Some(vec![]));
    let ev = |c: char, mods: Mods| rune::KeyEvent {
        key: rune::Key::Command(c),
        mods,
    };
    let cmd = Mods {
        cmd: true,
        ..Mods::default()
    };
    // ⌘1 is the tab on screen: consumed, no navigation
    assert!(run(&mut h, |s, tx| crate::actions::dispatch(s, &ev('1', cmd), tx)));
    assert_eq!(going_to(&h), None);
    assert!(!run(&mut h, |s, tx| crate::actions::dispatch(s, &ev('3', cmd), tx)));
    let alt = Mods { alt: true, ..cmd };
    assert!(!run(&mut h, |s, tx| crate::actions::dispatch(s, &ev('9', alt), tx)));
    // ⌘0 is the pull requests, left of tab 1
    assert!(run(&mut h, |s, tx| crate::actions::dispatch(s, &ev('0', cmd), tx)));
    assert!(going_to(&h).is_some_and(|to| to.contains("pr=")), "{:?}", going_to(&h));
    h.rt.update(|s, _| s.shell.navigating_to = None);
    // ⌘9 is the last: `a`, which has an open session → its agents
    assert!(run(&mut h, |s, tx| crate::actions::dispatch(s, &ev('9', cmd), tx)));
    assert_eq!(
        going_to(&h).as_deref(),
        Some("/agents?repo=%2Ft%2Fstrip%2Fkeys&cwd=%2Ft%2Fstrip%2Fkeys-a")
    );
}

/// ⌘⇧] and ⌘⇧[ step to the next and previous tab, wrapping; the Go menu runs the same actions by id.
#[test]
fn cmd_shift_brackets_step_through_the_tabs() {
    use crate::actions::{go, run_id};
    let main = "/t/strip/step";
    let mut trees = three(main);
    trees.push(tree(&format!("{main}-b"), false, vec![session("b")]));
    let mut h = boot(main, Place::Tree { path: main.into() }, Some(trees), Some(vec![]));
    h.rt.on_key = Some(crate::ui::shell::router::window_key);
    let tabs = keys_shown(&h);
    assert_eq!(tabs.len(), 3, "{tabs:?}");
    h.key("cmd+shift+]");
    let to = going_to(&h).unwrap_or_default();
    assert!(to.ends_with(&tabs[1].replace('/', "%2F")), "next: {to}");
    // vim's gt, the same
    h.rt.update(|s, _| s.shell.navigating_to = None);
    h.key("g");
    h.key("t");
    let to = going_to(&h).unwrap_or_default();
    assert!(to.ends_with(&tabs[1].replace('/', "%2F")), "gt: {to}");
    run(&mut h, |s, tx| run_id(s, tx, go::TAB_PREVIOUS));
    let to = going_to(&h).unwrap_or_default();
    assert!(
        to.ends_with(&tabs[2].replace('/', "%2F")),
        "the first wraps to the last: {to}"
    );
}

/// User report: a PR tab opened the Agents page. From PR #12 to a worktree's agents, the title bar holds the
/// PR page's strip while the Agents page loads; that must not take the Agents page for the PR tab's last place.
#[test]
fn a_pr_tab_opens_its_pr_after_a_visit_to_the_agents_page() {
    let main = "/t/strip/pr-tab";
    let a = format!("{main}-a");
    let place = Place::Pr {
        number: 12,
        root: main.into(),
    };
    let mut h = boot(main, place, Some(three(main)), Some(vec![pr(12, "elsewhere")]));
    let at = |h: &mut Headless<AppState>, href: String| {
        h.rt.update(move |s, _| s.shell.location = Location::parse_href(&href).unwrap());
        h.frame();
    };
    at(&mut h, format!("/?repo={main}&pr=12"));
    // to the Agents page: the held strip first, then the page's own
    HELD.set(true);
    at(&mut h, format!("/agents?repo={main}&cwd={a}"));
    HELD.set(false);
    PROPS.with(|p| *p.borrow_mut() = (main.to_string(), Place::Tree { path: a.clone() }));
    h.rt.invalidate();
    h.frame();
    h.click(&tab_key("#12"));
    let to = h
        .state()
        .shell
        .navigating_to()
        .cloned()
        .unwrap_or_else(|| h.state().shell.location().clone());
    assert_eq!((to.route, to.get("pr")), (Route::Diff, Some("12")), "{}", to.to_href());
    assert_eq!(to.get("repo"), Some(main));
    // and Pull requests, the list
    h.click("strip-prs");
    let to = h
        .state()
        .shell
        .navigating_to()
        .cloned()
        .unwrap_or_else(|| h.state().shell.location().clone());
    assert_eq!((to.route, to.get("pr")), (Route::Diff, Some("")), "{}", to.to_href());
}

/// Last places saved under the wrong tab by builds before a70fc2a stay in the prefs: a tab passes over one that
/// isn't its own and opens its default.
#[test]
fn a_tab_passes_over_a_saved_place_that_isnt_its_own() {
    let main = "/t/strip/stale";
    let a = format!("{main}-a");
    let agents = format!("/agents?repo={main}&cwd={a}");
    let stale = BTreeMap::from([
        ("#12".to_string(), agents.clone()),
        ("prs".to_string(), agents.clone()),
        (main.to_string(), format!("/?repo={main}&pr=12")),
    ]);
    prefs().set(&pref_keys::worktree_tabs_last(main), &stale);
    let place = Place::Tree { path: a.clone() };
    let mut h = boot(main, place, Some(three(main)), Some(vec![pr(12, "elsewhere")]));
    h.rt.update(move |s, _| s.shell.location = Location::parse_href(&agents).unwrap());
    h.frame();
    save_tabs(
        main,
        &Tabs {
            prs: vec![12],
            ..read_tabs(main).unwrap_or_default()
        },
    );
    h.rt.invalidate();
    h.settle();
    let to = |h: &Headless<AppState>| {
        let s = h.state();
        s.shell
            .navigating_to()
            .cloned()
            .unwrap_or_else(|| s.shell.location().clone())
    };
    // #12 is the third tab, mostly scrolled out of this narrow strip: its ⌘3, the same `go` a press runs
    assert_eq!(keys_shown(&h).get(2).map(String::as_str), Some("#12"));
    let cmd3 = rune::KeyEvent {
        key: rune::Key::Command('3'),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    };
    assert!(run(&mut h, |s, tx| crate::actions::dispatch(s, &cmd3, tx)));
    let at = to(&h);
    assert_eq!(
        (at.route, at.get("pr"), at.get("repo")),
        (Route::Diff, Some("12"), Some(main)),
        "{}",
        at.to_href()
    );
    h.click("strip-prs");
    let at = to(&h);
    assert_eq!((at.route, at.get("pr")), (Route::Diff, Some("")), "{}", at.to_href());
    // #12 isn't checked out in the main checkout: its tab opens the checkout's diff, not the PR
    h.click(&tab_key(main));
    let at = to(&h);
    assert_eq!(
        (at.route, at.get("pr"), at.get("repo")),
        (Route::Diff, None, Some(main)),
        "{}",
        at.to_href()
    );
}

#[test]
fn a_pr_read_without_a_worktree_is_a_preview_until_kept() {
    let main = "/t/strip/preview";
    let place = Place::Pr {
        number: 9,
        root: main.into(),
    };
    let h = boot(main, place, Some(three(main)), Some(vec![pr(9, "elsewhere")]));
    assert_eq!(keys_shown(&h).last().map(String::as_str), Some("#9"));
    assert_eq!(read_tabs(main).and_then(|t| t.preview), Some(9));
    assert!(h.find_text("Fix 9").is_some());
    let shown = current(h.state()).unwrap();
    keep(h.state(), &shown, 9);
    let tabs = read_tabs(main).unwrap();
    assert_eq!((tabs.prs, tabs.preview), (vec![9], None));
}

#[test]
fn the_chooser_counts_and_lists_worktrees_without_a_tab() {
    let main = "/t/strip/chooser";
    let mut trees = three(main);
    let mut waiting = session("w");
    waiting.waiting = true;
    trees.push(tree(&format!("{main}-w"), false, vec![waiting]));
    // a saved order that leaves `-w` closed: it needs you from outside the tabs
    save_tabs(
        main,
        &Tabs {
            closed: vec![format!("{main}-w"), format!("{main}-quiet")],
            ..Tabs::default()
        },
    );
    let mut h = boot(main, Place::Tree { path: main.into() }, Some(trees), Some(vec![]));
    assert_eq!(
        h.find_key("strip-chooser-badge").and_then(|b| b.get("label").cloned()),
        None
    );
    assert!(h.find_text("1").is_some());
    h.click("strip-chooser/trigger");
    assert!(h.state().shell.strip.choosing);
    assert!(h.find_text("NOT IN A TAB").is_some());
    assert!(h.find_text("w task · needs you").is_some());
    h.click(&keyed("strip-choice", &format!("{main}-quiet")));
    assert!(!h.state().shell.strip.choosing);
    assert_eq!(going_to(&h).as_deref(), Some("/?repo=%2Ft%2Fstrip%2Fchooser-quiet"));
}

#[test]
fn dragging_a_tab_past_its_neighbour_reorders() {
    let main = "/t/strip/drag";
    let a = format!("{main}-a");
    // wider than `a`: at the clamp, an equal-width tab's middle only meets its neighbour's (as before)
    let b = format!("{main}-a-much-longer-branch");
    let mut trees = three(main);
    trees.push(tree(&b, false, vec![session("b")]));
    let h = boot(main, Place::Tree { path: main.into() }, Some(trees), Some(vec![]));
    let pending = h.state().shell.bridge().clone();
    let mut h = h.with_pending(move || pending.pending());
    assert_eq!(keys_shown(&h), vec![main.to_string(), a.clone(), b.clone()]);
    let (x, y) = h.rt.find(&tab_key(&a)).unwrap();
    h.rt.pointer_down(x, y);
    h.frame();
    for step in 1..=10 {
        h.rt.pointer_move(x + step as f32 * 30.0, y);
        h.frame();
    }
    assert!(h.state().shell.strip.dragging.as_ref().is_some_and(|g| g.to == 1));
    h.rt.pointer_up(x + 300.0, y);
    h.frame();
    std::thread::sleep(SLIDE);
    h.settle();
    assert!(h.state().shell.strip.dragging.is_none());
    assert_eq!(keys_shown(&h), vec![main.to_string(), b.clone(), a.clone()]);
    assert_eq!(read_tabs(main).map(|t| t.order), Some(vec![main.to_string(), b, a]));
    // the release over the tab wasn't a click
    assert_eq!(going_to(&h), None);
}
