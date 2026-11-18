//! owner: D7-WP7 — 70 §7.4–7.6, R60–R63: PrOverview, PrActions, MergePanel and freshness (Headless, on fixtures:
//! every write is the fake's, so nothing here reaches gh). Listed in `tests/fixtures.rs` only.

use std::cell::RefCell;

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::pr::actions::{Task, more_items};
use sloppy_app::ui::pr::merge::{blocked, defaults};
use sloppy_app::ui::pr::overview::{BranchTone, activity_total, branch_line, done_text, reviewing, took, verdicts};
use sloppy_app::ui::pr::pr_overview;
use sloppy_core::types::{
    Check, CheckOutcome, Checks, MergeMethod, MergeState, Mergeable, PrChange, PrState, PullRequest, ReviewerState,
    VerdictEvent,
};

fn fixture() -> PullRequest {
    sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone())
}

fn href() -> std::rc::Rc<dyn Fn(u64) -> sloppy_app::nav::Location> {
    std::rc::Rc::new(|n| {
        let mut l = sloppy_app::nav::Location::new(sloppy_app::nav::Route::Diff);
        l.set("pr", &n.to_string());
        l
    })
}

thread_local! {
    static PR: RefCell<Option<PullRequest>> = const { RefCell::new(None) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    PR.with_borrow(|pr| {
        let pr = pr.as_ref().expect("a PR");
        let mut root = rune::col().w(1000.0).child(pr_overview(s, cx, pr, &[], &href()));
        // the popover layer, as the window root mounts it
        for l in sloppy_app::ui::visual::primitives::popover::PopoverStack::layer() {
            root = root.child(l);
        }
        root
    })
}

fn boot(pr: PullRequest) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    PR.set(Some(pr));
    let mut h = Headless::new(AppState::default(), view, (1100.0, 1400.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    h.frame();
    h.frame();
    h
}

fn has(h: &Headless<AppState>, t: &str) -> bool {
    h.find_text(t).is_some()
}

fn exact(h: &Headless<AppState>, t: &str) -> bool {
    h.tree()["elements"].as_array().unwrap().iter().any(|e| e["text"] == t)
}

// ---------------------------------------------------------------- pure parts

#[test]
fn took_and_done() {
    assert_eq!(took(4.4), "4s");
    assert_eq!(took(59.6), "1m 0s");
    assert_eq!(took(125.0), "2m 5s");
    let c = Checks {
        failing: 0,
        running: 0,
        passed: 3,
        skipped: 1,
        runs: vec![],
    };
    assert_eq!(done_text(&c), "3 passed · 1 skipped");
    assert_eq!(done_text(&Checks { skipped: 0, ..c }), "3 passed");
}

#[test]
fn branch_lines() {
    let mut pr = fixture();
    pr.behind = None;
    assert_eq!(branch_line(&pr), None);
    pr.behind = Some(0);
    assert_eq!(branch_line(&pr).unwrap().1, BranchTone::Muted);
    pr.behind = Some(1);
    assert_eq!(
        branch_line(&pr).unwrap().0,
        format!("1 commit behind {}", pr.base_ref_name)
    );
    pr.behind = Some(3);
    assert_eq!(
        branch_line(&pr).unwrap(),
        (format!("3 commits behind {}", pr.base_ref_name), BranchTone::Mod)
    );
    pr.mergeable = Mergeable::Conflicting;
    assert_eq!(branch_line(&pr).unwrap().1, BranchTone::Del);
    pr.state = PrState::Merged;
    assert_eq!(branch_line(&pr), None);
}

#[test]
fn verdict_words_skip_dismissed() {
    let mut pr = fixture();
    let r = pr.reviewers[0].clone();
    pr.reviewers = [
        ReviewerState::Approved,
        ReviewerState::Approved,
        ReviewerState::Dismissed,
        ReviewerState::Requested,
    ]
    .into_iter()
    .map(|state| sloppy_core::types::Reviewer { state, ..r.clone() })
    .collect();
    assert_eq!(verdicts(&pr), "2 approved · 1 waiting");
}

#[test]
fn reviewing_buttons() {
    let mut pr = fixture();
    pr.mine = false;
    pr.pending_review_id = Some("PRR".into());
    let k = pr
        .threads
        .iter()
        .flat_map(|t| &t.comments)
        .filter(|c| c.pending)
        .count();
    let v = reviewing(&pr);
    assert_eq!(
        v.iter().map(|v| v.event).collect::<Vec<_>>(),
        [
            VerdictEvent::Comment,
            VerdictEvent::RequestChanges,
            VerdictEvent::Approve
        ]
    );
    if k > 0 {
        assert!(v[0].title.contains("with your "), "{}", v[0].title);
    }
    pr.mine = true;
    pr.pending_review_id = None;
    assert!(reviewing(&pr).is_empty());
    pr.mine = false;
    pr.state = PrState::Closed;
    assert!(reviewing(&pr).is_empty());
}

#[test]
fn more_menu_items() {
    let mut pr = fixture();
    pr.can_edit = true;
    pr.can_update_branch = true;
    pr.behind = Some(2);
    let labels = |pr: &PullRequest| more_items(pr).into_iter().map(|i| i.0).collect::<Vec<_>>();
    assert_eq!(labels(&pr), ["Update branch", "Convert to draft", "Close pull request"]);
    assert_eq!(more_items(&pr)[2].2, Task::Change(PrChange::Close));
    pr.state = PrState::Closed;
    assert_eq!(labels(&pr), ["Reopen pull request"]);
    pr.can_edit = false;
    assert!(labels(&pr).is_empty());
}

#[test]
fn merge_defaults_and_blocks() {
    let mut pr = fixture();
    pr.head_owner = "octo".into();
    assert_eq!(
        defaults(&pr, MergeMethod::Squash),
        (format!("{} (#{})", pr.title, pr.number), pr.body.clone())
    );
    assert_eq!(
        defaults(&pr, MergeMethod::Merge).0,
        format!("Merge pull request #{} from octo:{}", pr.number, pr.head_ref_name)
    );
    pr.head_owner.clear();
    assert_eq!(
        defaults(&pr, MergeMethod::Rebase),
        (
            format!("Merge pull request #{} from {}", pr.number, pr.head_ref_name),
            pr.title.clone()
        )
    );
    assert_eq!(
        blocked(MergeState::Blocked),
        Some("Required reviews or checks aren’t met yet")
    );
    assert_eq!(blocked(MergeState::Clean), None);
    assert_eq!(blocked(MergeState::Unstable), None);
}

// ---------------------------------------------------------------- views

#[test]
fn overview_shows_the_fixture() {
    let mut pr = fixture();
    pr.checks = Some(Checks {
        failing: 1,
        running: 0,
        passed: 2,
        skipped: 0,
        runs: vec![
            Check {
                name: "lint".into(),
                workflow: "CI".into(),
                outcome: CheckOutcome::Failing,
                url: String::new(),
                seconds: Some(75.0),
            },
            Check {
                name: "test".into(),
                workflow: String::new(),
                outcome: CheckOutcome::Passed,
                url: String::new(),
                seconds: None,
            },
            Check {
                name: "build".into(),
                workflow: String::new(),
                outcome: CheckOutcome::Passed,
                url: String::new(),
                seconds: None,
            },
        ],
    });
    let total = activity_total(&pr);
    let words = verdicts(&pr);
    let mut h = boot(pr.clone());
    assert!(has(&h, &format!("{} #{}", pr.title, pr.number)));
    assert!(has(&h, "Open"));
    if !words.is_empty() {
        assert!(has(&h, &words), "{words}");
    }
    assert!(has(&h, "1 failing"));
    assert!(has(&h, "CI / lint") && has(&h, "1m 15s"));
    // settled checks fold away behind their count
    assert!(has(&h, "2 passed") && !exact(&h, "test"));
    h.click("pr-checks-done");
    h.frame();
    assert!(exact(&h, "test") && exact(&h, "build"));
    assert!(has(&h, &format!("Closes #{}", pr.issues[0].number)));
    let tree = h.tree().to_string();
    assert!(tree.contains(&format!("\"text\":\"{total}\"")), "Activity {total}");
}

#[test]
fn more_menu_runs_a_change_and_shows_busy() {
    let mut pr = fixture();
    pr.can_edit = true;
    let mut h = boot(pr);
    h.click("pr-more/trigger");
    h.frame();
    assert!(has(&h, "Close pull request"), "{}", h.tree());
    h.click("pr-more/Close pull request");
    assert_eq!(h.state().pr.actions.busy, Some("Closing…"));
    assert!(!h.state().pr.actions.menu);
    assert!(has(&h, "Closing…"));
    h.settle();
    assert_eq!(h.state().pr.actions.busy, None);
    assert_eq!(h.state().pr.actions.failure, "");
}

#[test]
fn merge_panel_opens_types_and_merges() {
    let mut pr = fixture();
    pr.can_merge = true;
    pr.merge_methods = vec![MergeMethod::Squash, MergeMethod::Rebase];
    pr.merge_state = MergeState::Clean;
    pr.branch_to_delete = Some(pr.head_ref_name.clone());
    let mut h = boot(pr.clone());
    h.click("pr-merge");
    // the sections below slide down as the panel opens
    for _ in 0..60 {
        h.frame();
    }
    assert!(has(&h, "Squash and merge"));
    let headline = h.state().pr.merge.form.as_ref().unwrap().headline.text.clone();
    assert_eq!(headline, format!("{} (#{})", pr.title, pr.number));
    // rebase has no fields, and its own words
    h.rt.update(|s, _| s.pr.merge.form.as_mut().unwrap().method = MergeMethod::Rebase);
    h.frame();
    h.frame();
    assert!(has(&h, "Rebase and merge") && has(&h, "without a merge commit"));
    h.click("pr-merge-delete");
    assert!(!h.state().pr.merge.form.as_ref().unwrap().delete_branch);
    h.click("pr-merge-go");
    assert_eq!(h.state().pr.merge.form.as_ref().unwrap().busy, Some("Merging…"));
    h.settle();
    assert!(h.state().pr.merge.form.is_none(), "closed after the merge");
}

#[test]
fn a_blocked_merge_says_why_and_is_off() {
    let mut pr = fixture();
    pr.can_merge = true;
    pr.merge_methods = vec![MergeMethod::Merge];
    pr.merge_state = MergeState::Behind;
    pr.can_update_branch = true;
    let mut h = boot(pr);
    h.click("pr-merge");
    // the sections below slide down as the panel opens
    for _ in 0..60 {
        h.frame();
    }
    assert!(has(&h, "The base has moved on, update the branch first"));
    assert!(has(&h, "Update branch"));
    assert!(h.find_key("pr-merge-go").is_some());
    h.click("pr-merge-go");
    assert!(h.state().pr.merge.form.as_ref().unwrap().busy.is_none(), "disabled");
    h.click("pr-merge-cancel");
    assert!(h.state().pr.merge.form.is_none());
}

// ---------------------------------------------------------------- freshness (R60–R62)

#[test]
fn ticks_wait_five_seconds_and_one_at_a_time() {
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use sloppy_app::ui::pr::fresh::{self, ShellEvent};

    static ALSO: AtomicUsize = AtomicUsize::new(0);
    let mut h = boot(fixture());
    h.rt.update(|s, tx| {
        fresh::keep_fresh(
            s,
            tx,
            true,
            Rc::new(|_, _| {
                ALSO.fetch_add(1, Ordering::SeqCst);
            }),
        )
    });
    assert!(h.state().pr.fresh.fresh_enabled && h.state().pr.fresh.poll);
    let event = |h: &mut Headless<AppState>| {
        h.rt.update(|s, _| {
            let b = s.shell.bridge().clone();
            fresh::on_event(s, &b, ShellEvent::FocusGained);
        })
    };
    // focusing the window as it lands isn't a reason to reload
    event(&mut h);
    assert_eq!(ALSO.load(Ordering::SeqCst), 0);
    assert!(!h.state().pr.fresh.busy);
    // later, a focus reloads once; a second one while busy does nothing
    h.state_mut().pr.fresh.last = Some(Instant::now() - Duration::from_secs(10));
    event(&mut h);
    assert_eq!(ALSO.load(Ordering::SeqCst), 1);
    assert!(h.state().pr.fresh.busy);
    h.state_mut().pr.fresh.last = Some(Instant::now() - Duration::from_secs(10));
    event(&mut h);
    assert_eq!(ALSO.load(Ordering::SeqCst), 1);
    h.settle();
    assert!(!h.state().pr.fresh.busy);
    // a write's refresh counts as the last reload
    h.state_mut().pr.fresh.last = Some(Instant::now() - Duration::from_secs(10));
    h.rt.update(|s, _| {
        let b = s.shell.bridge().clone();
        drop(fresh::refresh(s, &b));
    });
    event(&mut h);
    assert_eq!(ALSO.load(Ordering::SeqCst), 1);
    // off the Main route nothing ticks
    h.state_mut().pr.fresh.fresh_enabled = false;
    h.state_mut().pr.fresh.last = None;
    event(&mut h);
    assert_eq!(ALSO.load(Ordering::SeqCst), 1);
}

/// A layer of a gh stack: the stack listed in the header card, this layer marked, a title too long for the row cut
/// short of the number at the row's end, and no Merge (GitHub refuses the plain merge for a stacked one).
#[test]
fn a_stacked_pull_request_lists_its_stack_and_doesnt_merge() {
    use sloppy_core::types::{Stack, StackLayer};
    let mut pr = fixture();
    pr.can_merge = true;
    pr.merge_methods = vec![MergeMethod::Squash];
    pr.merge_state = MergeState::Clean;
    pr.title = "feat: a redirect written for one function is checked against every other route ".repeat(4);
    let layer = |number, head: &str, state| StackLayer {
        number,
        head_ref_name: head.into(),
        state,
        is_draft: false,
    };
    pr.stack = Some(Stack {
        number: 4,
        base_ref_name: "main".into(),
        layers: vec![
            layer(17052, "netlify-route-config", PrState::Merged),
            layer(pr.number, "this", PrState::Open),
            layer(17080, "bump-vite", PrState::Open),
        ],
    });
    let h = boot(pr.clone());
    assert!(has(&h, "layer 2 of 3, lands on main"));
    // a layer the open list hasn't (merged, or not loaded) goes by its branch
    assert!(exact(&h, "netlify-route-config") && exact(&h, "bump-vite"));
    let rect = |e: &serde_json::Value| -> Vec<f64> { (0..4).map(|i| e["rect"][i].as_f64().unwrap()).collect() };
    let section = rect(&h.find_key("pr-stack").expect("the stack section"));
    let row = rect(
        &h.find_key(&format!("pr-stack/{}", pr.number))
            .expect("this layer's row"),
    );
    let tree = h.tree();
    let number = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["text"] == format!("#{}", pr.number))
        .map(rect)
        .find(|r| r[1] >= row[1] && r[1] < row[1] + row[3])
        .expect("the row's number");
    assert!(
        number[0] + number[2] <= row[0] + row[2] + 0.5 && row[0] + row[2] <= section[0] + section[2] + 0.5,
        "the long title gives way to the number: {number:?} in {row:?} in {section:?}"
    );
    // one line each: the three rows are one height
    let other = rect(&h.find_key("pr-stack/17080").expect("the top layer's row"));
    assert!((row[3] - other[3]).abs() < 0.5, "{row:?} {other:?}");
    assert!(h.find_key("pr-merge").is_none() && h.find_key("pr-merge-stacked").is_some());
}
