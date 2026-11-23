//! owner: D4-WP6 — 40 §6.10 R55–R59 GuideJob, §7.1–7.4 AgentPicker, GuideDialog, GuideRunning, SavedGuides (Headless)
//! States driven by the backend are `fixture_only!` (no IO, `tests/fixtures.rs`); seeded states run in both binaries.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, Tx, col, el};
use serde_json::Value;
fixture_only! { use sloppy_ai::GuideRange; }
use sloppy_ai::{BranchStatus, GuideProgress, RangeInfo};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::guide::dialog::DialogView;
use sloppy_app::ui::guide::{
    Action, DialogInitial, GuideDialogProps, GuideTab, OnRange, SavedGuidesProps, agent_picker, guide_dialog,
    guide_running, open_if_still, saved_guides,
};
fixture_only! { use sloppy_app::ui::guide::{GuideRequest, Resolved}; }
use sloppy_app::ui::visual::{PopoverStack, begin_frame, t};
use sloppy_core::types::{BranchInfo, Commit, GuideListing};

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Dialog,
    Running,
    Saved,
    Picker,
}

#[derive(Clone)]
struct Cfg {
    which: Which,
    initial: DialogInitial,
    guides: Vec<GuideListing>,
    can_generate: bool,
    onscreen: bool,
    show: bool,
}

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static BRIDGE: RefCell<Option<Bridge<AppState>>> = const { RefCell::new(None) };
    static CFG: RefCell<Option<Cfg>> = const { RefCell::new(None) };
}

fn log(s: impl Into<String>) {
    LOG.with(|l| l.borrow_mut().push(s.into()));
}

fn logged() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn on_open() -> OnRange {
    Arc::new(|_, _, a, b| log(format!("open {a} {b}")))
}

fn on_close() -> Action {
    Rc::new(|_, _| {
        log("close");
        CFG.with(|c| c.borrow_mut().as_mut().unwrap().show = false);
    })
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    s.actions.begin_frame();
    let Some(b) = BRIDGE.with(|b| b.borrow().clone()) else {
        return el();
    };
    let cfg = CFG.with(|c| c.borrow().clone()).unwrap();
    let child: Vec<El> = match cfg.which {
        Which::Dialog if !cfg.show => vec![],
        Which::Dialog => guide_dialog(
            s,
            &b,
            GuideDialogProps {
                repo: "/r",
                initial: cfg.initial.clone(),
                guides: &cfg.guides,
                branches: &[],
                commits: &[],
                can_generate: cfg.can_generate,
                onscreen: cfg.onscreen,
                pr: None,
                previous: None,
                on_open: on_open(),
                on_close: on_close(),
            },
        )
        .into(),
        Which::Running => vec![guide_running(s, t().canvas)],
        Which::Saved => vec![saved_guides(
            s,
            &b,
            SavedGuidesProps {
                guides: &cfg.guides,
                repo: "/r",
                on_navigate: Rc::new(|_, _| log("navigated")),
            },
        )],
        Which::Picker => vec![agent_picker(s, &b)],
    };
    col()
        .key("root")
        .w_full()
        .h_full()
        .children(child)
        .children(PopoverStack::layer())
}

fn cfg(which: Which) -> Cfg {
    Cfg {
        which,
        initial: DialogInitial::default(),
        guides: vec![],
        can_generate: false,
        onscreen: false,
        show: true,
    }
}

fn setup_with(cfg: Cfg, seed: impl FnOnce(&mut AppState)) -> (Headless<AppState>, Bridge<AppState>) {
    sloppy_core::init_for_tests();
    // in `tests/fixtures.rs` only: the backend is the fakes (gaps/INT-fixtures.md)
    fixture_only! { sloppy_core::fixtures::enable(); }
    LOG.with(|l| l.borrow_mut().clear());
    CFG.with(|c| *c.borrow_mut() = Some(cfg));
    let mut s = AppState::default();
    seed(&mut s);
    let h = Headless::new(s, view, (1200.0, 900.0));
    let b = Bridge::for_test(h.updates());
    BRIDGE.with(|c| *c.borrow_mut() = Some(b.clone()));
    let p = b.clone();
    let mut h = h.with_pending(move || p.pending());
    redraw(&mut h);
    for _ in 0..2 {
        h.frame();
    }
    (h, b)
}

fn setup(cfg: Cfg) -> (Headless<AppState>, Bridge<AppState>) {
    setup_with(cfg, |_| {})
}

/// After editing the state directly: the view runs again.
fn redraw(h: &mut Headless<AppState>) {
    h.rt.invalidate();
    h.frame();
}

fn hover(h: &mut Headless<AppState>, key: &str) {
    let (x, y) = center(&h.find_key(key).unwrap_or_else(|| panic!("no {key}")));
    h.rt.pointer_move(x, y);
    h.frame();
}

fn has(h: &Headless<AppState>, text: &str) -> bool {
    h.find_text(text).is_some()
}

fn center(e: &Value) -> (f32, f32) {
    let r = &e["rect"];
    let f = |i: usize| r[i].as_f64().unwrap() as f32;
    (f(0) + f(2) / 2.0, f(1) + f(3) / 2.0)
}

fn press_text(h: &mut Headless<AppState>, text: &str) {
    let e = h.find_text(text).unwrap_or_else(|| panic!("no text {text:?}"));
    let (x, y) = center(&e);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

fn commit(sha: &str, subject: &str) -> Commit {
    Commit {
        sha: sha.into(),
        subject: subject.into(),
        author: "a".into(),
        date: "2026-01-01T00:00:00+00:00".into(),
        refs: vec![],
        parents: vec![],
    }
}

fn listing(repo: &str, title: &str, start: &str, stop: &str) -> GuideListing {
    GuideListing {
        repo: repo.into(),
        title: title.into(),
        start: start.into(),
        stop: stop.into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        sections: 3,
    }
}

fn ready(branch: &str, commits: Vec<Commit>) -> BranchStatus {
    BranchStatus::Ready(BranchInfo {
        name: branch.into(),
        base: "main".into(),
        merge_base: "1111111aaaa".into(),
        merged: false,
        tip: "2222222bbbb".into(),
        commits,
    })
}

fn branch_initial(branch: &str) -> DialogInitial {
    DialogInitial {
        tab: GuideTab::Branch,
        branch: branch.into(),
        ..DialogInitial::default()
    }
}

/// A dialog already set up (`open`), so no effect reaches the backend.
fn seeded(f: impl FnOnce(&mut sloppy_app::ui::guide::dialog::DialogState)) -> impl FnOnce(&mut AppState) {
    move |s| {
        let d = &mut s.guide.dialog;
        d.open = true;
        f(d);
    }
}

// ---------------------------------------------------------------- GuideJob (D4-R55–R59)

#[test]
fn covers_compares_the_repo_and_both_ends_by_same_sha() {
    let (mut h, _) = setup(cfg(Which::Running));
    let job = &mut h.state_mut().guide.job;
    job.repo = "/r".into();
    job.start = "abcdef1234".into();
    job.stop = "1234567890".into();
    assert!(job.covers("/r", "abcdef1", "1234567890"));
    assert!(job.covers("/r", "abcdef1234", "1234567"));
    assert!(!job.covers("/other", "abcdef1", "1234567"));
    assert!(
        !job.covers("/r", "abcdef", "1234567"),
        "under 7 chars is no prefix match"
    );
}

#[test]
fn open_if_still_opens_only_while_the_location_is_unchanged() {
    let (mut h, b) = setup(cfg(Which::Running));
    let s = h.state_mut();
    let open = open_if_still(s, &b, on_open());
    open(s, &mut Tx::default(), "a", "b");
    assert_eq!(logged(), ["open a b"]);
    let stale = open_if_still(s, &b, on_open());
    let theme = sloppy_app::nav::Location::new(sloppy_app::nav::Route::Theme);
    s.shell
        .navigate(theme, sloppy_app::ui::shell::Nav::default(), &b, &mut Tx::default());
    stale(s, &mut Tx::default(), "c", "d");
    assert_eq!(
        logged(),
        ["open a b"],
        "left the page: the guide only joins the saved list"
    );
}

fixture_only! {
    #[test]
    fn generate_follows_the_run_to_done_then_calls_ondone() {
        let (mut h, b) = setup(cfg(Which::Running));
        let ondone: OnRange = Arc::new(|_, _, a, b| log(format!("done {a} {b}")));
        let req = GuideRequest {
            repo: "/r".into(),
            start: "a".into(),
            stop: "b".into(),
            pr: None,
            previous: None,
        };
        let resolved = Resolved {
            start: "a".into(),
            stop: "b".into(),
            commits: 2,
        };
        h.state_mut().guide.job.generate(&b, req, resolved, ondone);
        let job = &h.state().guide.job;
        assert!(job.running && !job.done);
        assert_eq!((job.repo.as_str(), job.commits), ("/r", 2));
        h.settle();
        let job = &h.state().guide.job;
        assert!(job.done && !job.running);
        assert_eq!(job.failure, "");
        assert_eq!(job.progress.as_ref().unwrap().tools.len(), 2);
        assert_eq!(logged(), ["done a b"]);
    }
}

fixture_only! {
    #[test]
    fn a_later_follow_takes_over() {
        let (mut h, b) = setup(cfg(Which::Running));
        let range = |a: &str, z: &str| GuideRange {
            repo: "/r".into(),
            start: a.into(),
            stop: z.into(),
        };
        let first: OnRange = Arc::new(|_, _, a, b| log(format!("first {a} {b}")));
        let second: OnRange = Arc::new(|_, _, a, b| log(format!("second {a} {b}")));
        let job = &mut h.state_mut().guide.job;
        job.follow(&b, range("a", "b"), 1, first);
        job.follow(&b, range("c", "d"), 3, second);
        h.settle();
        assert_eq!(logged(), ["second c d"]);
        let job = &h.state().guide.job;
        assert_eq!((job.start.as_str(), job.commits, job.running), ("c", 3, false));
    }
}

// ---------------------------------------------------------------- GuideRunning (40 §7.3)

#[test]
fn running_shows_status_range_and_the_last_six_tools() {
    let (mut h, _) = setup_with(cfg(Which::Running), |s| {
        let job = &mut s.guide.job;
        job.start = "abcdef1234".into();
        job.stop = "1234567890".into();
        job.commits = 1;
        job.running = true;
    });
    assert!(has(&h, "Starting the agent…"));
    assert!(has(&h, "abcdef1..1234567 · 1 commit"));
    h.state_mut().guide.job.progress = Some(GuideProgress {
        status: Some("Reading the commits".into()),
        tools: (0..8).map(|i| format!("Tool {i}")).collect(),
        ..GuideProgress::default()
    });
    h.state_mut().guide.job.commits = 4;
    redraw(&mut h);
    assert!(has(&h, "Reading the commits"));
    assert!(has(&h, "· 4 commits"));
    assert!(!has(&h, "Tool 1"), "only the last six");
    assert!((2..8).all(|i| has(&h, &format!("Tool {i}"))));
}

// ---------------------------------------------------------------- GuideDialog (40 §7.2)

#[test]
fn target_follows_the_tab_and_the_branch_span() {
    use sloppy_app::ui::guide::dialog::DialogState;
    let mut d = DialogState::default();
    d.tab = GuideTab::Range;
    (d.start, d.stop, d.branch) = ("s".into(), "t".into(), "change".into());
    assert_eq!(d.target(), Some(("s".into(), "t".into())));
    d.tab = GuideTab::Branch;
    assert_eq!(d.target(), None, "no branch info yet");
    d.info = Some(ready("other", vec![]));
    assert_eq!(d.target(), None, "an old branch's info");
    let commits = vec![commit("c1", "one"), commit("c2", "two"), commit("c3", "three")];
    d.info = Some(ready("change", commits));
    assert_eq!(d.target(), Some(("1111111aaaa".into(), "2222222bbbb".into())));
    (d.first, d.last) = (Some("c3".into()), Some("c1".into()));
    assert_eq!(d.target(), Some(("c1^".into(), "c3".into())), "ordered by index");
    (d.first, d.last) = (Some("c2".into()), Some("gone".into()));
    assert_eq!(d.target(), Some(("gone^".into(), "c2".into())), "a missing one is -1");
    (d.first, d.last) = (Some("c2".into()), None);
    assert_eq!(d.target(), Some(("1111111aaaa".into(), "2222222bbbb".into())));
    assert!(!d.branch_needs_range());
    d.info = Some(BranchStatus::NoUnpushedCommits { name: "change".into() });
    assert!(d.branch_needs_range());
    assert_eq!(d.target(), None);
}

#[test]
fn without_history_the_dialog_offers_saved_guides_and_escape_closes() {
    let (mut h, _) = setup(cfg(Which::Dialog));
    assert!(h.state().actions.covered(), "a layer over the page while open");
    assert_eq!(h.state().guide.dialog.view, DialogView::Saved);
    assert!(has(&h, "No saved guides yet."));
    press_text(&mut h, "New guide");
    assert!(has(
        &h,
        "This repo has no commit history to guide yet. Open a repo with commits to generate a guide."
    ));
    h.key("escape");
    assert_eq!(logged(), ["close"]);
    assert!(!h.state().actions.covered());
    for _ in 0..30 {
        h.frame();
    }
    assert!(!has(&h, "New guide"), "unmounted once its exit fade ends");
}

#[test]
fn saved_view_lists_guides_with_a_count_and_close_closes() {
    let mut c = cfg(Which::Dialog);
    c.guides = vec![listing("/r", "Rename the helper", "aaaaaaa1", "bbbbbbb2")];
    let (mut h, _) = setup(c);
    assert!(has(&h, "Rename the helper"));
    assert!(h.find_text("1").is_some(), "the count after Saved");
    press_text(&mut h, "New guide");
    assert!(has(&h, ", or open a saved one."));
    h.click("guide-dialog/close");
    assert_eq!(logged(), ["close"]);
    assert!(!h.state().actions.covered());
}

#[test]
fn branch_without_unpushed_commits_offers_a_commit_range() {
    let mut c = cfg(Which::Dialog);
    c.can_generate = true;
    c.initial = branch_initial("change");
    let (mut h, _) = setup_with(
        c,
        seeded(|d| {
            d.branch = "change".into();
            d.info = Some(BranchStatus::NoUnpushedCommits { name: "change".into() });
        }),
    );
    assert!(has(&h, "No unpushed commits on change"));
    assert!(has(
        &h,
        "Choose a commit range to create a guide from changes already in this branch’s history."
    ));
    assert!(!has(&h, "Generate guide"));
    h.click("guide-dialog/choose-range");
    let d = &h.state().guide.dialog;
    assert_eq!(
        (d.tab, d.start.as_str(), d.stop.as_str()),
        (GuideTab::Range, "change^", "change")
    );
}

#[test]
fn errors_show_in_their_boxes() {
    let mut c = cfg(Which::Dialog);
    c.can_generate = true;
    c.initial = branch_initial("change");
    let (mut h, _) = setup_with(
        c,
        seeded(|d| {
            d.branch = "change".into();
            d.info_error = "unknown revision change".into();
            d.range_error = "bad range".into();
        }),
    );
    assert!(has(&h, "unknown revision change"));
    assert!(
        has(&h, "bad range"),
        "the Branch tab shows the range error below the box"
    );
    h.state_mut().guide.dialog.tab = GuideTab::Range;
    h.state_mut().guide.job.failure = "Claude Code stopped without a guide".into();
    redraw(&mut h);
    assert!(has(&h, "bad range"));
    assert!(has(&h, "Claude Code stopped without a guide"));
}

#[test]
fn an_empty_range_cannot_be_generated() {
    let mut c = cfg(Which::Dialog);
    c.can_generate = true;
    let (mut h, _) = setup_with(
        c,
        seeded(|d| {
            d.tab = GuideTab::Range;
            (d.start, d.stop) = ("aaaaaaa1".into(), "bbbbbbb2".into());
            d.range = Some(RangeInfo {
                start: "aaaaaaa1".into(),
                stop: "bbbbbbb2".into(),
                commits: vec![],
                has_guide: false,
                running: false,
            });
        }),
    );
    assert!(has(&h, "0 commits in range"));
    assert!(has(&h, "aaaaaaa..bbbbbbb"));
    assert!(has(
        &h,
        "No commits between these two points. Is start an ancestor of stop?"
    ));
    assert!(!has(&h, "Open existing guide"));
    h.click("guide-dialog/generate");
    assert!(logged().is_empty(), "Generate guide is disabled");
    assert!(!h.state().guide.job.running);
}

fn rect(h: &Headless<AppState>, key: &str) -> [f32; 4] {
    let r = &h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"];
    std::array::from_fn(|i| r[i].as_f64().unwrap() as f32)
}

/// The review dialog (onscreen) grows with its commit list, as the old GuideDialog: the list sits inside the card,
/// the footer's button below it.
#[test]
fn review_dialog_card_holds_its_commit_list() {
    let mut c = cfg(Which::Dialog);
    c.can_generate = true;
    c.onscreen = true;
    let (h, _) = setup_with(
        c,
        seeded(|d| {
            d.tab = GuideTab::Range;
            (d.start, d.stop) = ("aaaaaaa1".into(), "bbbbbbb2".into());
            d.range = Some(RangeInfo {
                start: "aaaaaaa1".into(),
                stop: "bbbbbbb2".into(),
                commits: (0..5)
                    .map(|i| commit(&format!("{i}{i}{i}{i}{i}{i}{i}"), "a change"))
                    .collect(),
                has_guide: false,
                running: false,
            });
        }),
    );
    let (card, list, go) = (
        rect(&h, "guide-dialog"),
        rect(&h, "guide-dialog/commits"),
        rect(&h, "guide-dialog/generate"),
    );
    assert!(
        list[1] >= card[1] && list[1] + list[3] <= card[1] + card[3] + 0.5,
        "list {list:?} in card {card:?}"
    );
    assert!(go[1] >= list[1] + list[3], "button {go:?} below the list {list:?}");
    assert!(
        go[1] + go[3] <= card[1] + card[3] + 0.5,
        "button {go:?} in card {card:?}"
    );
}

#[test]
fn while_running_the_dialog_shows_progress_and_cancel() {
    let mut c = cfg(Which::Dialog);
    c.can_generate = true;
    let (mut h, _) = setup_with(c, |s| {
        s.guide.dialog.open = true;
        let job = &mut s.guide.job;
        job.running = true;
        (job.repo, job.start, job.stop, job.commits) = ("/r".into(), "aaaaaaa1".into(), "bbbbbbb2".into(), 2);
    });
    assert!(has(&h, "Starting the agent…"));
    assert!(has(&h, "Closing keeps it running in the background."));
    h.click("guide-dialog/cancel");
    assert!(h.state().guide.job.running, "cancel doesn't wait for the run to stop");
}

fixture_only! {
    #[test]
    fn branch_tab_loads_commits_then_generates_and_opens_when_done() {
        let mut c = cfg(Which::Dialog);
        c.can_generate = true;
        c.initial = branch_initial("change");
        let (mut h, _) = setup(c);
        h.settle();
        assert!(has(&h, "from"));
        assert!(has(&h, "1111111"), "the merge base, cut to 7");
        let range = h
            .state()
            .guide
            .dialog
            .range
            .clone()
            .expect("range loaded for the branch's target");
        assert_eq!(
            (range.start.as_str(), range.stop.as_str()),
            ("111111111111", "222222222222")
        );
        assert!(has(&h, "Open existing guide"));
        assert!(has(&h, "Regenerate"));
        h.click("guide-dialog/generate");
        assert_eq!(logged(), ["close"]);
        assert!(!h.state().actions.covered());
        assert!(h.state().guide.job.running);
        h.settle();
        let job = &h.state().guide.job;
        assert!(job.done && !job.running);
        assert_eq!(logged(), ["close", "open 111111111111 222222222222"]);
    }
}

fixture_only! {
    #[test]
    fn onscreen_reviews_the_range_and_opens_the_existing_guide() {
        let mut c = cfg(Which::Dialog);
        c.can_generate = true;
        c.onscreen = true;
        c.initial = DialogInitial {
            start: "aaaaaaa1".into(),
            stop: "bbbbbbb2".into(),
            ..branch_initial("change")
        };
        let (mut h, _) = setup(c);
        h.settle();
        assert!(has(&h, "Review guide"));
        assert_eq!(h.state().guide.dialog.tab, GuideTab::Range);
        assert!(has(&h, "1 commit in range"));
        assert!(has(&h, "after"));
        h.click("guide-dialog/open");
        assert_eq!(logged(), ["close", "open aaaaaaa1 bbbbbbb2"]);
    }
}

// ---------------------------------------------------------------- SavedGuides (40 §7.4)

fn row_y(h: &Headless<AppState>, key: &str) -> f64 {
    h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"][1]
        .as_f64()
        .unwrap()
}

#[test]
fn saved_puts_this_repo_first_and_names_other_repos() {
    let mut c = cfg(Which::Saved);
    c.guides = vec![
        listing("/x/other", "Elsewhere", "1234567aa", "7654321bb"),
        listing("/r", "Here", "aaaaaaa1", "bbbbbbb2"),
    ];
    let (h, _) = setup(c);
    let here = "saved-guide//r/aaaaaaa1..bbbbbbb2/link";
    let there = "saved-guide//x/other/1234567aa..7654321bb/link";
    assert!(row_y(&h, here) < row_y(&h, there));
    assert!(has(&h, "other · 1234567..7654321 · 3 sections"));
    assert!(has(&h, "aaaaaaa..bbbbbbb · 3 sections"));
    assert!(!has(&h, "r · aaaaaaa"), "this repo's name is left out");
}

#[test]
fn saved_link_navigates_to_the_guide() {
    let mut c = cfg(Which::Saved);
    c.guides = vec![listing("/x/other", "Elsewhere", "1234567aa", "7654321bb")];
    let (mut h, _) = setup(c);
    h.click("saved-guide//x/other/1234567aa..7654321bb/link");
    assert_eq!(logged(), ["navigated"]);
    let shell = &h.state().shell;
    let to = shell.navigating_to().unwrap_or(shell.location());
    assert_eq!(
        to.to_href(),
        "/?repo=%2Fx%2Fother&from=1234567aa&to=7654321bb&view=guide"
    );
}

#[test]
fn saved_failure_shows_under_the_list() {
    let mut c = cfg(Which::Saved);
    c.guides = vec![listing("/r", "Here", "aaaaaaa1", "bbbbbbb2")];
    let (h, _) = setup_with(c, |s| s.guide.saved.failure = "EACCES: permission denied".into());
    assert!(has(&h, "EACCES: permission denied"));
}

fixture_only! {
    #[test]
    fn delete_takes_a_second_press_on_the_armed_row() {
        let mut c = cfg(Which::Saved);
        c.guides = vec![listing("/r", "Here", "aaaaaaa1", "bbbbbbb2")];
        let (mut h, _) = setup(c);
        let del = "saved-guide//r/aaaaaaa1..bbbbbbb2/delete";
        assert_eq!(h.find_key(del).unwrap()["label"], "Delete Here");
        // the button shows (and takes presses) while the row is hovered
        hover(&mut h, del);
        h.click(del);
        assert_eq!(
            h.state().guide.saved.confirming.as_deref(),
            Some("/r\0aaaaaaa1\0bbbbbbb2")
        );
        assert_eq!(h.find_key(del).unwrap()["label"], "Confirm deleting Here");
        assert!(has(&h, "Delete"));
        h.rt.pointer_move(5.0, 800.0);
        h.frame();
        assert_eq!(h.state().guide.saved.confirming, None, "leaving the row disarms");
        hover(&mut h, del);
        h.click(del);
        h.click(del);
        assert_eq!(
            h.state().guide.saved.deleting.as_deref(),
            Some("/r\0aaaaaaa1\0bbbbbbb2")
        );
        h.settle();
        let saved = &h.state().guide.saved;
        assert_eq!((saved.deleting.as_deref(), saved.confirming.as_deref()), (None, None));
        assert_eq!(saved.failure, "");
    }
}

// ---------------------------------------------------------------- AgentPicker (40 §7.1)

#[test]
fn picker_loads_the_provider_on_mount() {
    let (h, _) = setup(cfg(Which::Picker));
    let p = &h.state().guide.picker;
    assert!(p.loaded);
    assert!(p.selected.is_some() || !p.failure.is_empty());
    assert!(has(&h, "AI"));
    assert!(has(&h, "Claude Code") || has(&h, "Codex") || has(&h, "Could not load the AI provider: "));
}

#[test]
fn picker_failure_offers_dismiss_and_try_again() {
    let (mut h, _) = setup_with(cfg(Which::Picker), |s| {
        let p = &mut s.guide.picker;
        p.loaded = true;
        p.failure = "Could not save the AI provider: disk full".into();
    });
    assert!(has(&h, "Could not save the AI provider: disk full"));
    h.click("agent-picker/dismiss");
    assert_eq!(h.state().guide.picker.failure, "");
    h.state_mut().guide.picker.failure = "Could not load the AI provider: bad".into();
    redraw(&mut h);
    h.click("agent-picker/retry");
    let p = &h.state().guide.picker;
    assert!(p.failure.is_empty() || p.failure.starts_with("Could not load the AI provider: "));
}

#[test]
fn picker_saving_shows_the_status_and_ignores_changes() {
    let (mut h, b) = setup_with(cfg(Which::Picker), |s| {
        let p = &mut s.guide.picker;
        p.loaded = true;
        p.selected = Some(sloppy_core::types::AgentProvider::Claude);
        p.saving = true;
    });
    assert!(has(&h, "Saving AI provider…"));
    sloppy_app::ui::guide::agent_picker::save(h.state_mut(), &b, sloppy_core::types::AgentProvider::Codex);
    assert_eq!(
        h.state().guide.picker.selected,
        Some(sloppy_core::types::AgentProvider::Claude),
        "a save while saving is ignored"
    );
}

fixture_only! {
    #[test]
    fn picker_saves_optimistically() {
        use sloppy_core::types::AgentProvider;
        let (mut h, b) = setup(cfg(Which::Picker));
        sloppy_app::ui::guide::agent_picker::save(h.state_mut(), &b, AgentProvider::Codex);
        let p = &h.state().guide.picker;
        assert_eq!((p.selected, p.saving), (Some(AgentProvider::Codex), true));
        h.settle();
        let p = &h.state().guide.picker;
        assert_eq!((p.selected, p.saving), (Some(AgentProvider::Codex), false));
        assert!(has(&h, "Codex"));
        sloppy_app::ui::guide::agent_picker::save(h.state_mut(), &b, AgentProvider::Claude);
        h.settle();
    }
}

/// UI round item 3: the backdrop's blur came about a second after its dim. Opening and closing, every frame: the
/// backdrop is drawn in no fading layer (a backdrop blur inside one blurs only what the layer drew, nothing), and
/// it fades in step with the dialog.
#[test]
fn the_backdrop_blurs_from_the_first_frame_and_fades_with_the_dialog() {
    let mut c = cfg(Which::Dialog);
    c.show = false;
    let (mut h, _) = setup(c);
    // (the backdrop's opacity, whether something it is drawn in fades, the dialog's opacity)
    let at = |h: &Headless<AppState>| {
        let els = h.rt.elements();
        let i = els
            .iter()
            .position(|e| e.key.as_deref() == Some("guide-dialog/backdrop"))?;
        let mut fading = false;
        let mut p = els[i].parent;
        while let Some(j) = p {
            fading |= els[j].opacity < 1.0;
            p = els[j].parent;
        }
        let dialog = els
            .iter()
            .find(|e| e.key.as_deref() == Some("guide-dialog"))
            .map(|e| e.opacity);
        Some((els[i].opacity, fading, dialog))
    };
    let step = |h: &mut Headless<AppState>, what: &str| {
        let mut seen = Vec::new();
        for i in 0..40 {
            h.frame();
            let Some((o, fading, dialog)) = at(h) else { break };
            assert!(!fading, "{what}, frame {i}: the backdrop is drawn in a fading layer");
            assert_eq!(
                Some(o),
                dialog,
                "{what}, frame {i}: the backdrop and the dialog fade together"
            );
            seen.push(o);
        }
        seen
    };
    for _ in 0..40 {
        h.frame();
    }
    CFG.with(|c| c.borrow_mut().as_mut().unwrap().show = true);
    h.rt.invalidate();
    let seen = step(&mut h, "opening");
    assert!(seen[0] < 0.5 && *seen.last().unwrap() > 0.999, "it fades in: {seen:?}");
    assert!(seen.windows(2).all(|w| w[1] >= w[0]), "{seen:?}");
    h.key("escape");
    let seen = step(&mut h, "closing");
    assert!(
        seen.len() > 3 && seen.windows(2).all(|w| w[1] <= w[0]),
        "it fades out: {seen:?}"
    );
    assert!(at(&h).is_none(), "gone once faded");
}
