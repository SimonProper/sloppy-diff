//! owner: D8-WP9 — 80 §7.1 R85–R91, §7.5 R105: the sidebar's rules and states, the palette's matching. Seeded
//! worktrees (no IO): a test view mounts `sidebar`/`rail` over its own snapshot.

use std::cell::RefCell;

use rune::{Cx, El, col, el};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::agents::page::{Page, branch_switch, window_title};
use sloppy_app::ui::agents::palette::{Entry, found};
use sloppy_app::ui::agents::sidebar::{
    Kind, action_label, action_title, actions, age, conflicted, rail, remove_dialog, resolution, sidebar, standing,
};
use sloppy_app::ui::visual::begin_frame;
use sloppy_core::types::{
    AgentsPage, FetchState, Operation, SessionStatus, SessionSummary, Sync, Worktree, WorktreeSnapshot, WorktreeStatus,
};

const MAIN: &str = "/repo";
const WT: &str = "/wt/fix";

fn session(id: &str, title: &str, status: SessionStatus, at: f64) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        cwd: WT.into(),
        title: title.into(),
        status,
        waiting: false,
        updated_at: at,
        claude: false,
        open: true,
        unread: false,
        failed: false,
    }
}

fn tree(path: &str, branch: Option<&str>, main: bool, sync: Sync, sessions: Vec<SessionSummary>) -> WorktreeStatus {
    WorktreeStatus {
        tree: Worktree {
            path: path.into(),
            branch: branch.map(Into::into),
            head: "abcdef0123456789".into(),
            main,
            sessions,
        },
        sync,
    }
}

fn wt(sync: Sync) -> WorktreeStatus {
    tree(WT, Some("fix"), false, sync, vec![])
}

#[test]
fn actions_follow_the_counts() {
    let s = |ahead, behind, behind_base| Sync {
        ahead,
        behind,
        behind_base,
        base: Some("origin/main".into()),
        ..Sync::default()
    };
    // only behind its upstream: pull
    assert_eq!(actions(&wt(s(Some(0), Some(2), Some(3)))), [Kind::Pull]);
    // behind the base and unpushed: both, rebase first
    assert_eq!(actions(&wt(s(Some(1), Some(0), Some(3)))), [Kind::Rebase, Kind::Push]);
    // never pushed: the base's commits count
    let never = Sync {
        ahead_base: Some(2),
        ..Sync::default()
    };
    assert_eq!(actions(&wt(never.clone())), [Kind::Push]);
    assert_eq!(
        action_title(&wt(never), Kind::Push),
        "git push --set-upstream origin --force-with-lease"
    );
    // detached: nothing to push
    let detached = tree(WT, None, false, s(Some(1), Some(0), None), vec![]);
    assert!(actions(&detached).is_empty());
    // conflicts take them all away
    let mut c = s(Some(0), Some(2), None);
    c.conflicts = Some(vec![]);
    assert!(actions(&wt(c)).is_empty());
    // diverged: force push
    let diverged = wt(s(Some(1), Some(1), None));
    assert_eq!(actions(&diverged), [Kind::Push]);
    assert_eq!(action_label(&diverged, Kind::Push), "Force push");
    assert!(action_title(&diverged, Kind::Push).starts_with("Diverged from its upstream, a rebase rewrote it"));
    // main pushes without a lease
    let main = tree(MAIN, Some("main"), true, s(Some(1), Some(0), None), vec![]);
    assert_eq!(action_title(&main, Kind::Push), "git push");
    let mut dirty = s(Some(0), Some(2), Some(1));
    dirty.dirty = true;
    assert_eq!(
        action_title(&wt(dirty.clone()), Kind::Pull),
        "Fast-forwards to its upstream, its uncommitted changes stashed and put back"
    );
    assert_eq!(
        action_title(&wt(dirty), Kind::Rebase),
        "git rebase origin/main, its uncommitted changes stashed and put back, conflicts are left for the agent"
    );
    // busy: why not
    let busy = tree(
        WT,
        Some("fix"),
        false,
        s(Some(0), Some(2), None),
        vec![session("a", "A", SessionStatus::Running, 0.0)],
    );
    assert_eq!(action_title(&busy, Kind::Pull), "Wait for the agent's turn to end");
}

#[test]
fn standing_and_age() {
    let x = wt(Sync {
        ahead: Some(2),
        behind: Some(1),
        behind_base: Some(4),
        base: Some("origin/main".into()),
        added: 3,
        removed: 1,
        ..Sync::default()
    });
    assert_eq!(
        standing(&x),
        [
            "Diverged from its upstream: 2 ahead, 1 behind. Rebase or merge first",
            "4 behind origin/main",
            "uncommitted: +3 \u{2212}1"
        ]
    );
    let y = wt(Sync {
        ahead: Some(1),
        ..Sync::default()
    });
    assert_eq!(standing(&y), ["1 ahead of its upstream, 0 behind"]);
    let m = 60_000.0;
    assert_eq!(age(1000.0 * m, 1000.0 * m - 59_000.0), "now");
    assert_eq!(age(1000.0 * m, 995.0 * m), "5m");
    assert_eq!(age(10_000.0 * m, 10_000.0 * m - 179.0 * m), "2h");
    assert_eq!(age(10_000.0 * m, 10_000.0 * m - 3000.0 * m), "2d");
}

#[test]
fn conflict_texts() {
    let c = |op, stash, files: &[&str]| {
        wt(Sync {
            operation: op,
            stash_conflict: stash,
            base: Some("origin/main".into()),
            conflicts: Some(files.iter().map(|f| f.to_string()).collect()),
            ..Sync::default()
        })
    };
    assert_eq!(
        conflicted(&c(Some(Operation::Rebase), false, &["a"])),
        "Rebase stopped on 1 conflict"
    );
    assert_eq!(
        conflicted(&c(Some(Operation::Rebase), false, &[])),
        "Rebase stopped on its conflicts"
    );
    assert_eq!(
        conflicted(&c(Some(Operation::CherryPick), false, &["a", "b"])),
        "A cherry-pick is stopped on 2 conflicts"
    );
    assert_eq!(
        conflicted(&c(None, true, &["a"])),
        "Your stashed changes conflict in 1 file, and are kept in the stash too"
    );
    assert_eq!(conflicted(&c(None, false, &["a", "b"])), "2 files are in conflict");
    assert!(
        resolution(&c(Some(Operation::Rebase), false, &["a.ts", "b.ts"]))
            .starts_with("The rebase of this branch onto origin/main stopped on conflicts in `a.ts`, `b.ts`. Resolve")
    );
    assert!(resolution(&c(Some(Operation::Merge), false, &["a"])).ends_with("`GIT_EDITOR=true git commit --no-edit`."));
    assert!(
        resolution(&c(Some(Operation::Revert), false, &["a"])).ends_with("`GIT_EDITOR=true git revert --continue`.")
    );
    assert!(resolution(&c(None, true, &["a"])).starts_with("Bringing this branch up to date stashed"));
    assert_eq!(
        resolution(&c(None, false, &["a"])),
        "These files are in conflict: `a`. Find out why, resolve them keeping what both sides meant, and tell me what \
         you did."
    );
}

#[test]
fn the_palette_matches_by_score_then_order() {
    let mut a = session("a", "Fix the cart", SessionStatus::Idle, 1.0);
    a.open = false;
    let b = session("b", "Explain the change", SessionStatus::Idle, 2.0);
    let t = tree(WT, Some("fix"), false, Sync::default(), vec![a, b]);
    let trees = vec![&t];
    let all = found(&trees, "");
    // newest first, then the new session
    let ids: Vec<_> = all
        .iter()
        .map(|f| match &f.entry {
            Entry::Session(x) => x.id.clone(),
            Entry::New { path } => format!("new {path}"),
        })
        .collect();
    assert_eq!(ids, ["b", "a", "new /wt/fix"]);
    // the branch's positions shift past the title and its space
    let hits = found(&trees, "cart fix");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Fix the cart");
    assert!(hits[0].in_title.contains(&8));
    let hits = found(&trees, "^new fi");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].branch, "fix");
    assert_eq!(hits[0].in_branch, [0, 1]);
    assert!(found(&trees, "zzzq").is_empty());
}

// ---- the views

thread_local! {
    static SNAP: RefCell<Option<WorktreeSnapshot>> = const { RefCell::new(None) };
    static REMOVING: RefCell<bool> = const { RefCell::new(false) };
}

fn here() -> AgentsPage {
    AgentsPage {
        repo: MAIN.into(),
        here: MAIN.into(),
    }
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let Some(snap) = SNAP.with_borrow(|x| x.clone()) else {
        return el();
    };
    let p = Page::new(s, &here(), Some(&snap), None);
    let mut out = col()
        .w_full()
        .h_full()
        .child(col().w(300.0).h(700.0).child(sidebar(s, cx, &p)))
        .child(rail(s, cx, &p));
    if let Some(t) = &s.agents.removing {
        out = out.children(remove_dialog(&p, t));
    }
    out
}

fn mount(trees: Vec<WorktreeStatus>) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    SNAP.set(Some(WorktreeSnapshot {
        worktrees: trees,
        base: Some("origin/main".into()),
        fetch: FetchState {
            at: Some(sloppy_core::json::now_ms() - 3.0 * 60_000.0),
            error: Some("no network".into()),
            fetching: false,
        },
        changes: Default::default(),
    }));
    let mut h = Headless::new(AppState::default(), view, (1000.0, 900.0));
    let b = Bridge::for_test(h.updates());
    h.state_mut().shell.connect(b, || true);
    h.frame();
    h.frame();
    h
}

fn texts(h: &Headless<AppState>) -> Vec<String> {
    h.rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.text)
        .collect()
}

fn has(h: &Headless<AppState>, s: &str) -> bool {
    texts(h).iter().any(|t| t.contains(s))
}

fn shown(h: &Headless<AppState>, key: &str) -> bool {
    h.rt.elements()
        .into_iter()
        .any(|e| !e.exiting && e.key.as_deref() == Some(key))
}

/// Puts the pointer on the worktree row at `path`: its actions mount on hover.
fn hover_tree(h: &mut Headless<AppState>, path: &str) {
    let (x, y) = h.rt.find(&keyed("tree", path)).expect("the worktree row");
    h.rt.pointer_move(x, y);
    h.frame();
}

fn keyed(kind: &str, path: &str) -> String {
    format!("agents-page/{kind}:{}", path.replace('/', "\\"))
}

#[test]
fn sidebar_states() {
    let main = tree(MAIN, Some("main"), true, Sync::default(), vec![]);
    let mut waiting = session("w", "Needs an answer", SessionStatus::Running, 0.0);
    waiting.waiting = true;
    let mut closed = session("c", "Closed one", SessionStatus::Idle, 0.0);
    closed.open = false;
    let fix = tree(
        WT,
        Some("fix"),
        false,
        Sync {
            ahead: Some(1),
            behind: Some(0),
            behind_base: Some(2),
            base: Some("origin/main".into()),
            added: 4,
            removed: 2,
            dirty: true,
            operation: Some(Operation::Rebase),
            conflicts: Some(vec!["src/a.ts".into()]),
            ..Sync::default()
        },
        vec![waiting, closed],
    );
    let mut h = mount(vec![main, fix.clone()]);
    // R85: label lines, counts, the base without its remote
    assert!(has(&h, "main") && has(&h, "fix"));
    assert!(has(&h, "↑1"));
    assert!(has(&h, "↓2 main"));
    assert!(has(&h, "+4 \u{2212}2"));
    // conflicts: no sync action, the box with its buttons
    assert!(!shown(&h, &keyed("sync-push", WT)));
    assert!(has(&h, "Rebase stopped on 1 conflict"));
    assert!(shown(&h, &keyed("conflict-chat", WT)));
    assert!(shown(&h, &keyed("conflict-abort", WT)));
    // open sessions only
    assert!(shown(&h, "agents-page/row/w"));
    assert!(!shown(&h, "agents-page/row/c"));
    assert!(shown(&h, "agents-page/rail/w"));
    // the footer: the failed fetch
    assert!(has(&h, "Fetched 3m ago"));
    // R90: a non-main tree has ×; busy (running), so it's disabled
    assert!(!shown(&h, &keyed("remove", MAIN)));
    hover_tree(&mut h, WT);
    assert!(shown(&h, &keyed("remove", WT)));
    h.click(&keyed("remove", WT));
    assert!(
        h.state().agents.removing.is_none(),
        "busy: Wait for the agent's turn to end"
    );

    // not busy: removing asks, and says what's lost
    let mut calm = fix;
    calm.tree.sessions.clear();
    calm.sync.ahead = Some(2);
    let mut h = mount(vec![calm]);
    hover_tree(&mut h, WT);
    h.click(&keyed("remove", WT));
    assert!(h.state().agents.removing.is_some());
    h.frame();
    assert!(has(&h, "Remove fix?"), "{:?}", texts(&h));
    assert!(has(
        &h,
        "2 commits aren't pushed and will be lost. Its uncommitted changes are lost."
    ));
    h.click("agents-page/removing/cancel");
    assert!(h.state().agents.removing.is_none());
}

#[test]
fn hidden_actions_are_not_there_to_hit() {
    let mut calm = wt(Sync {
        ahead: Some(1),
        behind: Some(0),
        ..Sync::default()
    });
    calm.tree
        .sessions
        .push(session("s", "Idle one", SessionStatus::Idle, 0.0));
    let mut h = mount(vec![calm]);
    let head = keyed("tree", WT);
    // not the cwd, not hovered, not syncing: no actions mounted, and the row's empty right end presses nothing
    assert!(!shown(&h, &keyed("remove", WT)));
    assert!(!shown(&h, &keyed("sync-push", WT)));
    assert!(!shown(&h, "agents-page/row/s/close"));
    let e =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(head.as_str()))
            .unwrap();
    let [x, y, w, hh] = e.rect;
    let (rx, ry) = (x + w - 10.0, y + hh / 2.0);
    h.rt.pointer_down(rx, ry);
    h.rt.pointer_up(rx, ry);
    h.frame();
    assert!(h.state().agents.removing.is_none());
    assert!(h.state().agents.syncing.is_empty());
    // it went to the worktree's own button: a new session there (6e88700), whose actions then stay
    assert_eq!(h.state().shell.location().get("cwd"), Some(WT));
    assert!(shown(&h, &keyed("sync-push", WT)));
    // a session row's × is mounted only under the pointer
    assert!(!shown(&h, "agents-page/row/s/close"));
    let (sx, sy) = h.rt.find("agents-page/row/s/hover").unwrap();
    h.rt.pointer_move(sx, sy);
    h.frame();
    assert!(shown(&h, "agents-page/row/s/close"));
    h.rt.pointer_move(900.0, 850.0);
    h.frame();
    assert!(!shown(&h, "agents-page/row/s/close"));
}

#[test]
fn sync_buttons_and_title() {
    let mut pulled = tree(
        WT,
        Some("fix"),
        false,
        Sync {
            ahead: Some(0),
            behind: Some(3),
            ..Sync::default()
        },
        vec![],
    );
    let mut x = session("x", "X", SessionStatus::Idle, 0.0);
    x.waiting = true;
    pulled.tree.sessions.push(x);
    let mut h = mount(vec![pulled]);
    hover_tree(&mut h, WT);
    assert!(shown(&h, &keyed("sync-pull", WT)));
    assert!(has(&h, "Pull"));
    let snap = SNAP.with_borrow(|x| x.clone()).unwrap();
    let p = Page::new(h.state(), &here(), Some(&snap), None);
    assert_eq!(window_title(&p), "(1) repo · agents · sloppy diff");
}

/// User nit: a press in a worktree card's padding, below its stats line, showed the press but picked nothing (the
/// handler sat on the inner column). The whole card is the button now; a session row likewise up to its edge.
#[test]
fn a_press_anywhere_on_a_card_picks_it() {
    let stats = Sync {
        added: 396,
        removed: 12,
        ..Sync::default()
    };
    let s = session("s", "Fix it", SessionStatus::Idle, 0.0);
    let mut h = mount(vec![
        tree(MAIN, Some("main"), true, Sync::default(), vec![]),
        tree(WT, Some("fix"), false, stats, vec![s]),
    ]);
    assert!(has(&h, "+396"));
    let rect = |h: &Headless<AppState>, key: &str| {
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let press = |h: &mut Headless<AppState>, x: f32, y: f32| {
        h.rt.pointer_down(x, y);
        h.rt.pointer_up(x, y);
        h.frame();
    };
    // the card's bottom 2 pt: under the stats line, inside its 4 pt padding
    let [x, y, _, hh] = rect(&h, &keyed("tree", WT));
    let line = rect(&h, &keyed("open", WT));
    assert!(y + hh - 2.0 > line[1] + line[3], "below the text");
    press(&mut h, x + 40.0, y + hh - 2.0);
    assert_eq!(
        h.state().shell.location().get("cwd"),
        Some(WT),
        "the worktree is picked"
    );
    // a session row's right edge, past its text
    let [x, y, w, hh] = rect(&h, "agents-page/row/s/hover");
    press(&mut h, x + w - 2.0, y + hh / 2.0);
    assert_eq!(
        h.state().shell.location().get("session"),
        Some("s"),
        "the session is shown"
    );
}

const LONG: &str = "feature/a-branch-named-at-such-length-that-no-header-has-the-room-to-show-all-of-it";

fn switch_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let snap = SNAP.with_borrow(|x| x.clone()).unwrap();
    let p = Page::new(s, &here(), Some(&snap), None);
    let tree = p.trees.iter().find(|t| !t.tree.main).unwrap();
    // the root is as wide as the window
    col().items_start().child(
        rune::row()
            .w(400.0)
            .child(el().grow(1.0))
            .child(branch_switch(s, &p, tree, "nowhere"))
            .child(el().key("after").w(100.0).h(24.0)),
    )
}

/// As the session view has it: in the band stuck at the top of what scrolls, over a transcript taller than the view.
fn banded_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let snap = SNAP.with_borrow(|x| x.clone()).unwrap();
    let p = Page::new(s, &here(), Some(&snap), None);
    let tree = p.trees.iter().find(|t| !t.tree.main).unwrap();
    let scroller = col()
        .key("vp")
        .w_full()
        .h(400.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(sloppy_app::ui::agents::band(vec![
            el().grow(1.0),
            branch_switch(s, &p, tree, "vp"),
        ]))
        .child(el().w_full().h(3000.0));
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(scroller)
        .children(sloppy_app::ui::visual::PopoverStack::layer())
}

/// User report: in a session long enough to scroll, pressing the branch picker did nothing. Its list was placed
/// from where the band would have scrolled to, far above the window.
#[test]
fn the_branch_picker_opens_under_the_band_of_a_scrolled_session() {
    sloppy_core::init_for_tests();
    SNAP.set(Some(WorktreeSnapshot {
        worktrees: vec![
            tree(MAIN, Some("main"), true, Sync::default(), vec![]),
            tree(WT, Some("fix"), false, Sync::default(), vec![]),
        ],
        base: None,
        fetch: FetchState::default(),
        changes: Default::default(),
    }));
    let mut h = Headless::new(AppState::default(), banded_view, (1000.0, 900.0));
    h.rt.update(|_, tx| tx.scroll_to_instant("vp", 0.0, 2000.0));
    h.frame();
    h.frame();
    h.click("ref-picker/agents-switch/trigger");
    h.frame();
    h.frame();
    let y = h.find_key("ref-picker/agents-switch/body").expect("the list")["rect"][1]
        .as_f64()
        .unwrap();
    assert!((34.0..60.0).contains(&y), "the list opens under the band, at {y}");
}

/// The session header's branch picker: a long name is cut short rather than pushing what follows out of the
/// bar, and a branch another worktree is on is gone to, not checked out a second time (git refuses that).
#[test]
fn the_branch_picker_switches_or_goes_to_the_worktree() {
    sloppy_core::init_for_tests();
    SNAP.set(Some(WorktreeSnapshot {
        worktrees: vec![
            tree(MAIN, Some("main"), true, Sync::default(), vec![]),
            tree(WT, Some(LONG), false, Sync::default(), vec![]),
        ],
        base: None,
        fetch: FetchState::default(),
        changes: Default::default(),
    }));
    let mut s = AppState::default();
    let branch = |name: &str| sloppy_core::types::Branch {
        name: name.into(),
        kind: sloppy_core::types::BranchKind::Local,
        sha: "abcdef012345".into(),
        // the main checkout's, as `list_branches` tells it
        current: name == "main",
        date: String::new(),
        subject: String::new(),
    };
    s.agents.branches.current = Some(vec![branch(LONG), branch("main")]);
    let mut h = Headless::new(s, switch_view, (1000.0, 900.0));
    let b = Bridge::for_test(h.updates());
    h.state_mut().shell.connect(b, || true);
    h.frame();
    h.frame();

    let rect = |h: &Headless<AppState>, key: &str| -> Vec<f64> {
        let r = &h.find_key(key).unwrap()["rect"];
        (0..4).map(|i| r[i].as_f64().unwrap()).collect()
    };
    let trigger = rect(&h, "ref-picker/agents-switch/trigger");
    let after = rect(&h, "after");
    assert!(trigger[2] <= 240.0, "the name is cut short: {trigger:?}");
    assert_eq!(after[0] + after[2], 400.0, "what follows it is still in the bar");
    assert_eq!(trigger[0] + trigger[2], after[0], "and beside it");

    h.click("ref-picker/agents-switch/trigger");
    h.frame();
    // this worktree's branch is the one marked, not the main checkout's
    assert!(h.find_text("HEAD").is_some());
    h.key("down");
    h.key("enter");
    h.frame();
    assert_eq!(h.state().shell.location().get("cwd"), Some(MAIN));
}
