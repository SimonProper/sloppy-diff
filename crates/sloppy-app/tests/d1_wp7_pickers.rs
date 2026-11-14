//! owner: D1-WP7 — 10 §7.9 states of RefPicker, CommitList, CommitCard, RepoList, RepoButton (Headless)

use std::cell::RefCell;
use std::rc::Rc;

use rune::{Cx, El, Mods, PhysicalInput, Tx, col, row};
use serde_json::Value;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::pickers::commit_card::commit_card;
use sloppy_app::ui::shell::pickers::repo_button::repo_button;
use sloppy_app::ui::shell::{
    CommitListProps, RefPickerProps, RefTab, RepoListProps, commit_list, ref_picker, repo_list,
};
use sloppy_app::ui::visual::{PopoverStack, begin_frame};
use sloppy_core::types::{Branch, BranchKind, Commit, CommitInfo};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static VALUE: RefCell<String> = const { RefCell::new(String::new()) };
    static SPAN: RefCell<(Option<String>, Option<String>)> = const { RefCell::new((None, None)) };
    static COMMITS: RefCell<usize> = const { RefCell::new(3) };
    static BRIDGE: RefCell<Option<Bridge<AppState>>> = const { RefCell::new(None) };
}

fn log() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn shell(s: &AppState, cx: &mut Cx<AppState>, child: El) -> El {
    begin_frame(&s.theme, cx);
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(row().padding(8.0).gap(8.0).child(child))
        .children(PopoverStack::layer())
}

fn rect(h: &Headless<AppState>, e: &Value) -> (f32, f32) {
    let r = &e["rect"];
    let f = |i: usize| r[i].as_f64().unwrap() as f32;
    (f(0) + f(2) / 2.0, f(1) + f(3) / 2.0)
}

fn press_text(h: &mut Headless<AppState>, text: &str) {
    let e = h.find_text(text).unwrap_or_else(|| panic!("no text {text:?}"));
    let (x, y) = rect(h, &e);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

/// Lets exit transitions finish, so removed elements leave the tree.
fn idle(h: &mut Headless<AppState>) {
    for _ in 0..30 {
        h.frame();
    }
}

fn focused(h: &Headless<AppState>, key: &str) -> bool {
    h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["focused"] == true
}

// ---------------------------------------------------------------- RefPicker

fn branch(name: &str, kind: BranchKind) -> Branch {
    Branch {
        name: name.into(),
        kind,
        sha: "abc1234".into(),
        current: name == "main",
        date: String::new(),
        subject: format!("{name} tip"),
    }
}

fn commit(i: usize) -> Commit {
    Commit {
        sha: i.to_string().repeat(7),
        subject: format!("Subject {i}"),
        author: "Ann".into(),
        date: "2020-01-01T00:00:00Z".into(),
        refs: Vec::new(),
        parents: Vec::new(),
    }
}

fn ref_props(only: Option<Vec<RefTab>>) -> RefPickerProps {
    RefPickerProps {
        label: "From".into(),
        compact: false,
        value: VALUE.with(|v| v.borrow().clone()),
        fallback: "main".into(),
        branches: vec![
            branch("main", BranchKind::Local),
            branch("origin/x", BranchKind::Remote),
        ],
        commits: vec![commit(1), commit(2)],
        more: vec![commit(3)],
        more_label: "Older".into(),
        prs: Vec::new(),
        only,
        placeholder: "Filter, or type any revision".into(),
        on_select: Rc::new(|_, _: &mut Tx, v| {
            LOG.with(|l| l.borrow_mut().push(v.clone()));
            VALUE.with(|x| *x.borrow_mut() = v);
        }),
    }
}

fn ref_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pickers = row()
        .gap(8.0)
        .child(ref_picker(s, "from", ref_props(None)))
        .child(ref_picker(s, "prs", ref_props(Some(vec![RefTab::Prs]))));
    shell(s, cx, pickers)
}

fn open(h: &mut Headless<AppState>, id: &str) {
    h.click(&format!("ref-picker/{id}/trigger"));
    h.frame();
    assert!(
        h.find_key(&format!("ref-picker/{id}/body")).is_some(),
        "{id} did not open"
    );
}

#[test]
fn ref_picker_states_and_keys() {
    let mut h = Headless::new(AppState::default(), ref_view, (1440.0, 900.0));
    // closed: the trigger names the fallback
    assert_eq!(h.find_key("ref-picker/from/trigger").unwrap()["label"], "From: main");
    assert!(h.find_key("ref-picker/from/body").is_none());

    // open: the filter takes focus, the branches tab lists both branches, HEAD marks the current one
    open(&mut h, "from");
    assert!(focused(&h, "ref-picker/from/filter#field"));
    assert!(h.find_text("origin/x").is_some());
    assert!(h.find_text("HEAD").is_some());
    assert!(h.find_text("abc1234 · main tip").is_some());
    // the list and its rows span the panel, however short the widest row is
    let width = |h: &Headless<AppState>, key: &str| h.find_key(key).unwrap()["rect"][2].as_f64().unwrap();
    let panel = width(&h, "ref-picker/from/body");
    assert!(width(&h, "ref-picker/from/list") >= panel - 2.0, "the list");
    assert!(width(&h, "ref-picker/from/list/0") >= panel - 12.0, "a row");

    // ↓ then ↵ picks the second row and closes
    h.key("down");
    h.key("enter");
    assert_eq!(log(), ["origin/x"]);
    h.frame();
    assert!(h.find_key("ref-picker/from/body").is_none());
    assert_eq!(
        h.find_key("ref-picker/from/trigger").unwrap()["label"],
        "From: origin/x"
    );

    // nothing matching: ↵ uses what was typed
    open(&mut h, "from");
    h.type_text("zzz");
    assert!(h.find_text("to use").is_some());
    assert!(h.find_text("zzz").is_some());
    h.key("enter");
    assert_eq!(log().last().unwrap(), "zzz");

    // the commits tab: the group heading, hover moves the active row
    open(&mut h, "from");
    press_text(&mut h, "Commits");
    assert!(h.find_text("OLDER").is_some());
    assert!(
        focused(&h, "ref-picker/from/filter#field"),
        "switching tabs keeps the filter focused"
    );
    let row3 = h.find_key("ref-picker/from/list/2").unwrap();
    let (x, y) = rect(&h, &row3);
    h.rt.pointer_move(x, y);
    h.frame();
    h.key("enter");
    assert_eq!(log().last().unwrap(), "3333333");
    // a commit value shows its sha on the trigger
    h.frame();
    assert_eq!(
        h.find_key("ref-picker/from/trigger").unwrap()["label"],
        "From: 3333333 · Subject 3"
    );

    // ↑ wraps to the last row; a click picks a row
    open(&mut h, "from");
    h.key("up");
    h.key("enter");
    assert_eq!(log().last().unwrap(), "3333333");
    open(&mut h, "from");
    h.click("ref-picker/from/list/0");
    assert_eq!(log().last().unwrap(), "1111111");

    // Escape closes and focus goes back to the trigger
    open(&mut h, "from");
    h.key("escape");
    h.frame();
    assert!(h.find_key("ref-picker/from/body").is_none());
    assert!(focused(&h, "ref-picker/from/trigger"));

    // an empty tab, no query
    open(&mut h, "prs");
    assert!(h.find_text("Nothing here").is_some());
}

// ---------------------------------------------------------------- CommitList

fn commit_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let commits = (0..COMMITS.with(|c| *c.borrow())).map(commit).collect();
    let (first, last) = SPAN.with(|v| v.borrow().clone());
    let list = commit_list(
        s,
        "c",
        CommitListProps {
            commits,
            first,
            last,
            name: Some("main".into()),
            can_show_all: true,
            fill: false,
            on_select: Rc::new(|_, _: &mut Tx, f, l| {
                LOG.with(|x| x.borrow_mut().push(format!("{f:?}..{l:?}")));
                SPAN.with(|v| *v.borrow_mut() = (f, l));
            }),
        },
    );
    shell(s, cx, col().w(320.0).child(list))
}

#[test]
fn commit_list_states_and_clicks() {
    let mut h = Headless::new(AppState::default(), commit_view, (1000.0, 800.0));
    assert!(h.find_text("COMMITS · 3").is_some());
    assert!(
        h.find_text("Click to see one commit, shift-click to select a span")
            .is_some()
    );
    assert!(h.find_text("Subject 2").is_some());
    assert!(h.find_text("Show all").is_none());

    // a click selects one commit: its short sha shows, Show all appears
    h.click("commit-list/c/list/1");
    assert_eq!(log(), ["Some(\"1111111\")..Some(\"1111111\")"]);
    h.frame();
    assert!(h.find_text("Show all").is_some());

    // shift-click extends from the anchor
    h.rt.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    h.click("commit-list/c/list/2");
    h.rt.physical_input(PhysicalInput::Modifiers(Mods::default()));
    assert_eq!(log().last().unwrap(), "Some(\"1111111\")..Some(\"2222222\")");

    // Show all goes back to the whole branch
    h.click("commit-list/c/show-all");
    assert_eq!(log().last().unwrap(), "None..None");

    // filtering keeps numbering; Escape clears; no match says so
    h.click("commit-list/c/search#field");
    h.type_text("subject 2");
    assert!(h.find_text("Showing 1 of 3 commits").is_some());
    assert!(h.find_key("commit-list/c/list/2").is_some());
    assert!(h.find_key("commit-list/c/list/0").is_none());
    h.type_text("zz");
    assert!(h.find_text("No commits match “subject 2zz”.").is_some());
    assert!(h.find_text("Try a commit subject or short SHA.").is_some());
    h.key("escape");
    idle(&mut h);
    assert!(h.find_text("Showing").is_none());
    assert!(h.find_key("commit-list/c/list/0").is_some());

    // the clear button empties the query and refocuses the field
    h.type_text("x");
    h.click("commit-list/c/clear");
    idle(&mut h);
    assert!(h.find_text("Showing").is_none());
    assert!(focused(&h, "commit-list/c/search#field"));
}

#[test]
fn commit_list_empty() {
    COMMITS.with(|c| *c.borrow_mut() = 0);
    let h = Headless::new(AppState::default(), commit_view, (1000.0, 800.0));
    assert!(h.find_text("No commits on this branch yet").is_some());
    assert!(h.find_text("Click to see one commit").is_none());
}

// ---------------------------------------------------------------- CommitCard

fn card_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let info = CommitInfo {
        sha: "abcdef1".into(),
        subject: "Merge things".into(),
        author: "Ann".into(),
        date: "2020-01-01T00:00:00Z".into(),
        parents: vec!["a".into(), "b".into()],
        body: "Long body".into(),
        hash: "abcdef1234".into(),
        parent_hashes: Vec::new(),
    };
    shell(s, cx, col().w(600.0).child(commit_card(&info)))
}

#[test]
fn commit_card_merge() {
    let h = Headless::new(AppState::default(), card_view, (1000.0, 800.0));
    for t in [
        "Merge things",
        "Long body",
        "Ann",
        "abcdef1",
        "merge commit, compared against its first parent",
    ] {
        assert!(h.find_text(t).is_some(), "{t}");
    }
    assert!(h.find_text("y ago").is_some(), "time_ago in years, with ` ago`");
}

// ---------------------------------------------------------------- RepoList, RepoButton

fn repo_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let b = BRIDGE.with(|b| b.borrow().clone());
    let Some(b) = b else { return shell(s, cx, col()) };
    let list = repo_list(
        s,
        &b,
        "r",
        RepoListProps {
            current: VALUE.with(|v| v.borrow().clone()),
            on_pick: Rc::new(|_, _: &mut Tx, p| LOG.with(|l| l.borrow_mut().push(p))),
            height: 320.0,
        },
    );
    shell(
        s,
        cx,
        col().w(512.0).child(list).child(repo_button(s, &b, "/nowhere/alpha")),
    )
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

// the real scan and `repo_root`: the fakes return a canned repo
#[test]
fn repo_list_and_button() {
    let _lock = sloppy_core::env::test_lock();
    sloppy_core::init_for_tests();
    let tmp = std::env::temp_dir().join(format!("sloppy-d1-wp7-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let alpha = tmp.join("alpha");
    std::fs::create_dir_all(alpha.join("sub")).unwrap();
    std::fs::create_dir_all(tmp.join("beta/.git")).unwrap();
    git(&alpha, &["init", "-q", "-b", "main"]);
    let tmp = tmp.canonicalize().unwrap();
    let alpha = tmp.join("alpha");
    let _roots = sloppy_core::env::override_var("REPO_ROOTS", Some(tmp.to_str().unwrap()));
    VALUE.with(|v| *v.borrow_mut() = alpha.to_string_lossy().into_owned());

    let h = Headless::new(AppState::default(), repo_view, (1200.0, 900.0));
    let b = Bridge::for_test(h.updates());
    BRIDGE.with(|x| *x.borrow_mut() = Some(b.clone()));
    let mut h = h.with_pending(move || b.pending());
    h.rt.update(|_, _| {});
    // loading: says it is looking before anything was found
    h.frame();
    assert!(h.find_text("Looking for git repositories…").is_some());
    h.settle();
    // the scan finishes off the UI thread: frames alone can lose the race under load, so wait (bounded)
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while h.find_text("Looking").is_some() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.settle();
        idle(&mut h);
    }
    assert!(h.find_text("Looking").is_none());
    assert!(h.find_text("alpha").is_some() && h.find_text("beta").is_some());
    assert!(h.find_text("main").is_some(), "the branch badge");
    assert!(h.find_text("2 found in").is_some());
    assert!(focused(&h, "repo-list/r/filter#field"));

    // filter: no match, a typed path, then ↵ opens it
    h.type_text("zzz");
    assert!(h.find_text("No repository matches").is_some());
    for _ in 0..3 {
        h.key("backspace");
    }
    h.type_text("/tmp/elsewhere");
    assert!(h.find_text("to open").is_some());
    h.key("enter");
    assert_eq!(log(), ["/tmp/elsewhere"]);
    for _ in 0.."/tmp/elsewhere".len() {
        h.key("backspace");
    }

    // ↓ ↵ picks the second repo; a click picks a row
    h.key("down");
    h.key("enter");
    let second = log().last().unwrap().clone();
    assert!(second.ends_with("/beta") || second.ends_with("/alpha"), "{second}");
    h.click("repo-list/r/list/0");
    assert_ne!(log().last().unwrap(), &second);

    // rescan: Scanning… until it lands
    h.click("repo-list/r/rescan");
    assert!(h.find_text("Scanning…").is_some());
    h.settle();
    assert!(h.find_text("Rescan").is_some());

    // choose folder: the native dialog, waiting while it shows
    h.click("repo-list/r/choose");
    let (_, opts) = h.rt.file_dialog().expect("a folder dialog");
    assert_eq!(opts.title, "Choose a git repository");
    assert!(h.find_text("Waiting for the dialog…").is_some());
    // cancelled: back to the button
    h.rt.resolve_file_dialog(None).unwrap();
    h.frame();
    h.frame();
    assert!(h.find_text("Choose folder…").is_some());
    // a folder inside a repo opens the whole repo
    h.click("repo-list/r/choose");
    h.rt.resolve_file_dialog(Some(alpha.join("sub"))).unwrap();
    h.frame();
    h.settle();
    assert_eq!(log().last().unwrap(), alpha.to_str().unwrap());
    // a folder outside any repo shows the problem
    h.click("repo-list/r/choose");
    let outside = std::env::temp_dir().canonicalize().unwrap();
    h.rt.resolve_file_dialog(Some(outside.clone())).unwrap();
    h.frame();
    h.settle();
    let problem = format!("{} is not inside a git repository", outside.display());
    assert!(h.find_text(&problem).is_some(), "{problem}");

    // RepoButton: the trigger names the repo; picking closes the popover
    assert!(h.find_text("alpha").is_some());
    h.click("repo-button/trigger");
    h.frame();
    assert!(h.find_key("repo-list/repo-button").is_some());
    h.settle();
    h.click("repo-list/repo-button/list/0");
    h.frame();
    assert!(h.find_key("repo-list/repo-button").is_none());

    let _ = std::fs::remove_dir_all(&tmp);
}
