use rune::Tx;
use serde_json::json;
use sloppy_core::types::{BranchInfo, Selection};

use super::*;
use crate::bridge::Bridge;
use crate::testing::Headless;

fn loc(href: &str) -> Location {
    Location::parse_href(href).unwrap()
}

fn c(sha: &str, parent: &str) -> Commit {
    Commit {
        sha: sha.into(),
        subject: format!("subject {sha}"),
        author: "a".into(),
        date: "2024-01-01T00:00:00Z".into(),
        refs: Vec::new(),
        parents: vec![parent.into()],
    }
}

fn info(sha: &str, parent: &str) -> CommitInfo {
    CommitInfo {
        sha: sha.into(),
        subject: String::new(),
        author: String::new(),
        date: String::new(),
        parents: vec![parent.into()],
        body: String::new(),
        hash: sha.into(),
        parent_hashes: vec![parent.into()],
    }
}

fn data(mode: DiffMode) -> PageData {
    PageData {
        repo: "/r/demo".into(),
        mode,
        inputs: Default::default(),
        change_mode: Default::default(),
        guides: Vec::new(),
        main: None,
        branch: Some("feature".into()),
        default_base: Some("main".into()),
        branches: Vec::new(),
        commits: Vec::new(),
    }
}

fn selection(range: Option<(&str, &str)>) -> Selection {
    Selection {
        from: range.map_or("HEAD", |r| r.0).into(),
        to: range.map_or("", |r| r.1).into(),
        range: range.map(|(from, to)| ResolvedRange {
            from: from.into(),
            to: to.into(),
        }),
        branch: None,
        commit: None,
        on: None,
        pr: None,
    }
}

/// A loaded page in `mode` at `href`.
fn page(mode: DiffMode, href: &str) -> AppState {
    let mut s = AppState::default();
    s.shell.data = Some(data(mode));
    s.shell.location = loc(href);
    s.page.ready = true;
    s.page.diff.mode = mode;
    s.page.diff.payload.selection = Some(selection(None));
    s
}

fn body(s: &AppState) -> Body {
    derive(s).unwrap().body()
}

fn files() -> Arc<Vec<DiffFile>> {
    Arc::new(sloppy_diff::parse_diff(
        "diff --git a/src/cart.ts b/src/cart.ts\n--- a/src/cart.ts\n+++ b/src/cart.ts\n@@ -1 +1 @@\n-a\n+b\n",
    ))
}

fn guide() -> sloppy_core::types::Guide {
    serde_json::from_value(json!({
        "version": 1, "repo": "/r/demo", "start": "a", "stop": "b", "createdAt": "t", "model": "m",
        "title": "T", "summary": "S", "sections": []
    }))
    .unwrap()
}

#[test]
fn url_view_and_held_view() {
    assert_eq!(url_view(&loc("/?view=explainer"), DiffMode::Range), View::Files);
    assert_eq!(url_view(&loc("/?view=overview"), DiffMode::Range), View::Files);
    assert_eq!(url_view(&loc("/?view=bogus"), DiffMode::Pr), View::Overview);
    assert_eq!(url_view(&loc("/?view=map"), DiffMode::Pr), View::Files);
    let mut s = page(DiffMode::Range, "/?view=guide");
    assert_eq!(derive(&s).unwrap().view, View::Guide);
    s.page.pending = true;
    s.page.held = View::Files;
    let d = derive(&s).unwrap();
    assert_eq!(
        (d.view, d.url_view),
        (View::Files, View::Guide),
        "pending shows the held view"
    );
}

#[test]
fn view_tabs() {
    let names = |m, r| tabs(m, r).into_iter().map(|t| t.1).collect::<Vec<_>>();
    assert_eq!(names(DiffMode::Worktree, false), ["Diff"]);
    assert_eq!(names(DiffMode::Range, true), ["Diff", "Guide"]);
    assert_eq!(names(DiffMode::Pr, true), ["Overview", "Diff", "Guide"]);
}

/// D1-R93, one row at a time.
#[test]
fn body_table() {
    let s = AppState::default();
    assert!(derive(&s).is_none(), "nothing before the first Page");

    let mut s = page(DiffMode::Worktree, "/");
    s.page.ready = false;
    assert_eq!(body(&s), Body::Nothing);
    s.page.ready = true;
    assert_eq!(body(&s), Body::NoChanges);
    s.page.diff.payload.files = files();
    assert_eq!(body(&s), Body::Layout);
    s.page.diff.payload.error = Some("fatal".into());
    assert_eq!(body(&s), Body::Error);
    assert!(!derive(&s).unwrap().has_view_nav);
    assert_eq!(derive(&s).unwrap().sticky_top, 92.0);

    let mut s = page(DiffMode::Range, "/?view=guide");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    assert_eq!(body(&s), Body::NoGuide);
    assert_eq!(derive(&s).unwrap().sticky_top, 136.0);
    s.page.diff.payload.guide = Some(guide());
    assert_eq!(body(&s), Body::Guide);
    s.shell.location = loc("/?view=map");
    assert_eq!(
        derive(&s).unwrap().view,
        View::Files,
        "the dropped map view lands on the files view"
    );
    assert_eq!(body(&s), Body::NoChanges);

    // PR mode: the picker, opening a PR, a PR that didn't load
    let mut s = page(DiffMode::Pr, "/?pr=");
    assert_eq!(body(&s), Body::PrList);
    s.page.diff.payload.error = Some("gh failed".into());
    assert_eq!(body(&s), Body::Error, "picking with an error and nothing pending");
    s.page.diff.payload.error = None;
    s.shell.navigating_to = Some(loc("/?pr=7"));
    assert_eq!(body(&s), Body::PrSkeleton, "opening the picked PR");
    s.shell.data.as_mut().unwrap().inputs.pr = "7".into();
    assert_eq!(body(&s), Body::PrSkeleton);
    s.shell.navigating_to = None;
    s.shell.location = loc("/?pr=7");
    assert_eq!(body(&s), Body::PrPicker);
}

/// Branch → Agents → Uncommitted: until the worktree's diff lands, the branch's isn't shown under Uncommitted.
#[test]
fn held_diff_of_another_tab_isnt_shown() {
    let mut s = page(DiffMode::Worktree, "/");
    s.page.diff.mode = DiffMode::Branch;
    s.page.diff.payload.files = files();
    s.page.pending = true;
    assert_eq!(body(&s), Body::Nothing);
    s.page.diff.mode = DiffMode::Worktree;
    s.page.diff.payload.files = Arc::new(Vec::new());
    s.page.pending = false;
    assert_eq!(body(&s), Body::NoChanges, "then the worktree's own diff");

    // a commit picked in a branch's sidebar keeps the branch's diff while it loads
    let mut s = page(DiffMode::Commit, "/");
    s.page.diff.mode = DiffMode::Branch;
    s.page.diff.payload.files = files();
    s.page.pending = true;
    assert_eq!(body(&s), Body::Layout);
}

#[test]
fn skeleton_once_slow() {
    let mut s = page(DiffMode::Worktree, "/");
    let mut tx = Tx::default();
    s.page.loading.update(true, &mut tx);
    std::thread::sleep(std::time::Duration::from_millis(260));
    s.page.loading.update(true, &mut tx);
    assert_eq!(body(&s), Body::Skeleton);
}

/// D1-R75, R76 (lane commits oldest first; `earlier` newest first).
#[test]
fn lane_steps() {
    let lane = Lane {
        name: "feature".into(),
        base: Some("main".into()),
        commits: vec![
            c("c1000001", "e2000002"),
            c("c2000002", "c1000001"),
            c("c3000003", "c2000002"),
        ],
        earlier: vec![c("e2000002", "e1000001"), c("e1000001", "e0000000")],
    };
    let st = steps(Some(&lane), Some(&info("c2000002", "c1000001")), &[]);
    assert_eq!(st.at, Some(3));
    assert_eq!(st.position, Some((2, 3)));
    assert_eq!(st.older.as_deref(), Some("c1000001"));
    assert_eq!(st.newer.as_deref(), Some("c3000003"));
    let st = steps(Some(&lane), Some(&info("c1000001", "e2000002")), &[]);
    assert_eq!(st.older.as_deref(), Some("e2000002"), "steps back into `earlier`");
    let st = steps(Some(&lane), Some(&info("e2000002", "e1000001")), &[]);
    assert_eq!((st.position, st.newer.as_deref()), (None, Some("c1000001")));
    let st = steps(Some(&lane), Some(&info("e1000001", "e0000000")), &[]);
    assert_eq!(st.older.as_deref(), Some("e0000000"), "at 0: the commit's parent");
    // past the lane: back onto it only
    let st = steps(
        Some(&lane),
        Some(&info("d9000009", "c3000003")),
        &[c("x1000001", "d9000009")],
    );
    assert_eq!((st.at, st.older.as_deref(), st.newer), (None, Some("c3000003"), None));
    // no lane: any commit whose first parent it is
    let st = steps(None, Some(&info("d9000009", "c3000003")), &[c("x1000001", "d9000009")]);
    assert_eq!(st.newer.as_deref(), Some("x1000001"));
    assert_eq!(steps(None, None, &[]), Steps::default());
}

#[test]
fn suggested_branch_rules() {
    let mut d = data(DiffMode::Worktree);
    assert_eq!(suggested_branch(&d), "feature");
    d.branch = Some("main".into());
    d.branches = vec![sloppy_core::types::Branch {
        name: "topic".into(),
        kind: BranchKind::Local,
        sha: "s".into(),
        current: false,
        date: String::new(),
        subject: String::new(),
    }];
    assert_eq!(suggested_branch(&d), "topic");
    d.branches.clear();
    assert_eq!(suggested_branch(&d), "main");
    d.branch = None;
    assert_eq!(suggested_branch(&d), "HEAD");
}

#[test]
fn places() {
    let mut d = data(DiffMode::Pr);
    for (pr, want) in [("", None), ("07", None), ("12", Some(12)), ("1x", None)] {
        d.inputs.pr = pr.into();
        let got = match place(&d) {
            Place::Pr { number, .. } => Some(number),
            Place::Prs => None,
            Place::Tree { .. } => panic!("pr mode"),
        };
        assert_eq!(got, want, "{pr:?}");
    }
    assert_eq!(place(&data(DiffMode::Range)), Place::Tree { path: "/r/demo".into() });
}

#[test]
fn split_beside_the_panel() {
    assert_eq!(shown_layout(Layout::Split, 440.0, false, 1500.0), Layout::Unified);
    assert_eq!(shown_layout(Layout::Split, 440.0, true, 1500.0), Layout::Split);
    assert_eq!(shown_layout(Layout::Split, 440.0, false, 1700.0), Layout::Split);
    assert_eq!(shown_layout(Layout::Split, 0.0, false, 800.0), Layout::Split);
    assert_eq!(shown_layout(Layout::Unified, 440.0, true, 1700.0), Layout::Unified);
}

fn connected(s: AppState) -> Headless<AppState> {
    connected_at(s, (1440.0, 900.0))
}

fn connected_at(s: AppState, size: (f32, f32)) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    let mut h = Headless::new(AppState::default(), super::super::root, size);
    let b = Bridge::for_test(h.updates());
    // through an update, so the view runs again
    h.rt.update(move |st, _| {
        *st = s;
        st.shell.connect(b, || true);
    });
    h.frame();
    h.frame();
    h
}

fn run(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState, &mut Tx)) {
    h.rt.update(f);
}

fn target(h: &Headless<AppState>) -> Location {
    h.state()
        .shell
        .navigating_to()
        .unwrap_or(h.state().shell.location())
        .clone()
}

/// D1-R82.
#[test]
fn set_mode_targets() {
    let mut s = page(DiffMode::Branch, "/?repo=r&branch=feature&view=guide");
    s.page.diff.payload.selection = Some(selection(Some(("a1", "b2"))));
    let mut h = connected(s);
    run(&mut h, |s, tx| set_mode(s, tx, Tab::Branch));
    assert_eq!(
        target(&h),
        loc("/?repo=r&branch=feature&view=guide"),
        "the shown tab does nothing"
    );
    run(&mut h, |s, tx| set_mode(s, tx, Tab::Range));
    assert_eq!(target(&h), loc("/?repo=r&from=a1&to=b2"));
    run(&mut h, |s, tx| set_mode(s, tx, Tab::Worktree));
    assert_eq!(target(&h), loc("/?repo=r"));
    run(&mut h, |s, tx| set_mode(s, tx, Tab::Agents));
    assert_eq!(
        h.state().shell.location(),
        &loc("/agents?repo=%2Fr%2Fdemo&cwd=%2Fr%2Fdemo")
    );
}

/// D1-R80.
#[test]
fn pick_commits_targets() {
    let mut s = page(DiffMode::Branch, "/?repo=r&branch=feature");
    let commits = vec![c("c1", "c0"), c("c2", "c1"), c("c3", "c2")];
    s.page.diff.payload.selection.as_mut().unwrap().branch = Some(BranchSelection {
        info: BranchInfo {
            name: "feature".into(),
            base: "main".into(),
            merge_base: "m".into(),
            merged: false,
            tip: "c3".into(),
            commits,
        },
        first: None,
        last: None,
    });
    let mut h = connected(s);
    let pick = |h: &mut Headless<AppState>, a: Option<&str>, b: Option<&str>| {
        let (a, b) = (a.map(String::from), b.map(String::from));
        run(h, |s, tx| pick_commits(s, tx, a, b));
        target(h)
    };
    assert_eq!(
        pick(&mut h, Some("c2"), Some("c2")),
        loc("/?repo=r&commit=c2&on=feature")
    );
    assert_eq!(
        pick(&mut h, Some("c1"), Some("c3")),
        loc("/?repo=r&branch=feature&commits=c1..c3")
    );
    assert_eq!(pick(&mut h, None, Some("c3")), loc("/?repo=r&branch=feature"));
}

/// D1-R66: a view switch navigates without scrolling and runs `then` once that view shows.
#[test]
fn switch_view_then_runs_after() {
    let mut s = page(DiffMode::Range, "/?repo=r&view=guide");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    let mut h = connected(s);
    run(&mut h, |s, tx| {
        switch_view(
            s,
            tx,
            View::Files,
            Some(Box::new(|s, _| s.page.asked_running = "ran".into())),
        )
    });
    assert_eq!(target(&h).get("view"), None, "the default view leaves no param");
    assert!(h.state().page.after_switch.is_some());
    // the load lands (as D1-R61 swaps the location), then the view shows and the sync runs `then`
    run(&mut h, |s, _| s.shell.location = s.shell.navigating_to.take().unwrap());
    h.frame();
    h.frame();
    assert!(h.state().page.after_switch.is_none());
    assert_eq!(h.state().page.asked_running, "ran");
}

/// D1-R87, R71: the sync configures the threads once per version and leaves the session on open.
#[test]
fn sync_configures_threads() {
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files();
    s.page.threads_version = 4;
    let mut h = connected(s);
    let st = h.state();
    assert!(st.page.prefs_read);
    assert_eq!(st.page.configured, Some(4));
    assert_eq!(st.threads.config.threads_version, 4);
    assert_eq!(
        (st.threads.config.from.as_str(), st.threads.config.to.as_str()),
        ("a", "b")
    );
    assert_eq!(st.threads.mentionable.files, ["src/cart.ts"]);
    assert!(st.page.in_session);
    h.state_mut().threads.open = Some("t1".into());
    h.frame();
    h.frame();
    assert!(!h.state().page.in_session, "opening a thread leaves the session");
}

mod guide_layout;
mod keys;
mod spacing;
