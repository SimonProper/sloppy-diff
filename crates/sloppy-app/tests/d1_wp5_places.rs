//! owner: D1-WP5 — 10 §9.4 places goldens (places.test.ts), plus tabs prefs (D1-R58).

use sloppy_app::ui::shell::places::{
    Tabs, checked_out, first_tabs, linked_pr, loudest, move_tab, read_tabs, reordered, save_tabs, tab_keys,
    worktree_of_pr,
};
use sloppy_core::types::{PrSummary, SessionStatus, SessionSummary, Sync, Worktree, WorktreeStatus};

fn pr(number: u64, head: &str) -> PrSummary {
    pr_on(number, head, "main")
}

fn pr_on(number: u64, head: &str, base: &str) -> PrSummary {
    PrSummary {
        number,
        title: format!("PR {number}"),
        author: "me".into(),
        head_ref_name: head.into(),
        base_ref_name: base.into(),
        is_draft: false,
        updated_at: String::new(),
        review_decision: None,
        mine: false,
        requested: false,
        reviewed: None,
        stack: None,
    }
}

fn session(id: &str) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        cwd: String::new(),
        title: id.into(),
        status: SessionStatus::Idle,
        waiting: false,
        updated_at: 0.0,
        claude: false,
        open: true,
        unread: false,
        failed: false,
    }
}

fn worktree(branch: Option<&str>, path: &str) -> Worktree {
    Worktree {
        path: path.into(),
        branch: branch.map(Into::into),
        head: "0123456789abcdef".into(),
        main: false,
        sessions: Vec::new(),
    }
}

/// `tree(path)`: branch = the path without its leading `/`, not main, no sessions.
fn tree(path: &str) -> WorktreeStatus {
    WorktreeStatus {
        tree: worktree(Some(path.trim_start_matches('/')), path),
        sync: Sync::default(),
    }
}

fn keys(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn none() -> Tabs {
    Tabs::default()
}

#[test]
fn linked_pr_by_branch_or_by_name() {
    let prs = [pr(1, "fix-login"), pr_on(2, "main", "main")];
    let n = |t: Worktree| linked_pr(&t, &prs).map(|p| p.number);
    assert_eq!(n(worktree(Some("fix-login"), "/w/fix-login")), Some(1));
    let trees = [tree("/other"), tree("/fix-login")];
    assert_eq!(
        worktree_of_pr(1, &trees, &prs).map(|t| t.tree.path.as_str()),
        Some("/fix-login")
    );
    assert_eq!(n(worktree(Some("main"), "/w/pr-2")), Some(2));
    assert_eq!(n(worktree(None, "/w/pr-1")), Some(1));
    assert_eq!(n(worktree(None, "/w/x")), None);
    assert_eq!(n(worktree(Some("main"), "/w/main")), None);
}

#[test]
fn loudest_is_the_one_to_act_on() {
    let done = SessionSummary {
        unread: true,
        ..session("done")
    };
    let working = SessionSummary {
        status: SessionStatus::Running,
        ..session("working")
    };
    let waiting = SessionSummary {
        waiting: true,
        ..session("waiting")
    };
    let id = |v: &[SessionSummary]| loudest(v).map(|s| s.id.clone());
    assert_eq!(
        id(&[done.clone(), working.clone(), waiting]).as_deref(),
        Some("waiting")
    );
    assert_eq!(id(&[done, working]).as_deref(), Some("working"));
    let closed = SessionSummary {
        waiting: true,
        open: false,
        ..session("closed")
    };
    assert_eq!(id(&[session("idle"), closed]), None);
}

fn trees() -> Vec<WorktreeStatus> {
    let mut main = tree("/main");
    main.tree.branch = Some("main".into());
    main.tree.main = true;
    let mut busy = tree("/busy");
    busy.tree.sessions = vec![session("s")];
    vec![main, tree("/quiet"), busy]
}

#[test]
fn tab_keys_and_first_tabs() {
    let trees = trees();
    assert_eq!(
        tab_keys(&first_tabs(&trees, &[]), &trees, &[]),
        keys(&["/main", "/busy"])
    );
    assert_eq!(
        tab_keys(&first_tabs(&trees, &[pr(3, "quiet")]), &trees, &[]),
        keys(&["/main", "/quiet", "/busy"])
    );
    let order = Tabs {
        order: keys(&["/busy"]),
        ..none()
    };
    assert_eq!(tab_keys(&order, &trees, &[]), keys(&["/main", "/busy", "/quiet"]));

    let tabs = Tabs {
        prs: vec![5, 6],
        preview: Some(7),
        ..none()
    };
    let main = trees[0].clone();
    assert_eq!(
        tab_keys(&tabs, std::slice::from_ref(&main), &[]),
        keys(&["/main", "#5", "#6", "#7"])
    );
    assert_eq!(
        tab_keys(&tabs, &[main, tree("/w/pr-6")], &[pr(6, "x")]),
        keys(&["/main", "/w/pr-6", "#5", "#7"])
    );
}

#[test]
fn move_tab_among_its_own_kind() {
    let k = keys(&["/main", "/a", "/b", "#1", "#2"]);
    assert_eq!(move_tab(&k, "/a", "/b"), keys(&["/main", "/b", "/a", "#1", "#2"]));
    assert_eq!(move_tab(&k, "/b", "/a"), keys(&["/main", "/b", "/a", "#1", "#2"]));
    assert_eq!(move_tab(&k, "#1", "/a"), k);
    assert_eq!(move_tab(&k, "/x", "/a"), k);
    assert_eq!(move_tab(&k, "/a", "/a"), k);
}

#[test]
fn reordered_keeps_a_dragged_preview() {
    let k = keys(&["/main", "/a", "/b", "#1", "#2"]);
    let tabs = Tabs {
        order: keys(&["/c"]),
        prs: vec![1],
        preview: Some(2),
        ..none()
    };
    assert_eq!(
        reordered(&tabs, &move_tab(&k, "#2", "#1")),
        Tabs {
            order: keys(&["/main", "/a", "/b", "/c"]),
            closed: vec![],
            prs: vec![2, 1],
            preview: None,
        }
    );
}

/// D1-R58 persistence: missing, unparseable or `closed` not an array → None; checked_out moves a PR tab.
#[test]
fn tabs_prefs_round_trip() {
    sloppy_core::init_for_tests();
    let main = "/t/d1-wp5/prefs";
    assert_eq!(read_tabs(main), None);
    let prefs = sloppy_core::prefs();
    let key = sloppy_core::prefs::keys::worktree_tabs(main);
    prefs.set(
        &key,
        &serde_json::json!({"order": [], "closed": "x", "prs": [], "preview": null}),
    );
    assert_eq!(read_tabs(main), None);
    prefs.set(&key, "not json tabs");
    assert_eq!(read_tabs(main), None);

    let tabs = Tabs {
        order: keys(&["/w/pr-4", "/a"]),
        closed: keys(&["/w/pr-4"]),
        prs: vec![4, 5],
        preview: Some(4),
    };
    save_tabs(main, &tabs);
    assert_eq!(read_tabs(main), Some(tabs));
    checked_out(main, 4, "/w/pr-4");
    assert_eq!(
        read_tabs(main),
        Some(Tabs {
            order: keys(&["/a", "/w/pr-4"]),
            closed: vec![],
            prs: vec![5],
            preview: None,
        })
    );
    // no tabs yet: nothing is written
    checked_out("/t/d1-wp5/none", 1, "/x");
    assert_eq!(read_tabs("/t/d1-wp5/none"), None);
}
