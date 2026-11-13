//! owner: D7-WP1 — 70 §9.1, §9.2, §9.6, §9.3 `check_pr_number` (port of gh.test.ts)

use serde_json::{Value, json};
use sloppy_core::types::{
    CheckOutcome, CommentPlace, MergeMethod, MergeState, Mergeable, MyReview, PrIssue, PrState, PullRequest,
    ReviewDecision, ReviewState, ReviewerState, Side,
};
use sloppy_gh::{RawPullRequest, RawSummary, check_pr_number, to_pr_summary, to_pull_request};

/// `F.data.repository.pullRequest`
fn fixture() -> Value {
    let json: Value = serde_json::from_str(include_str!("fixtures/pr.json")).unwrap();
    json.pointer("/data/repository/pullRequest").unwrap().clone()
}

fn map(raw: Value) -> PullRequest {
    to_pull_request(serde_json::from_value::<RawPullRequest>(raw).unwrap())
}

/// `Object.assign(at, with)`
fn assign(raw: &mut Value, at: &str, with: Value) {
    let target = raw.pointer_mut(at).unwrap().as_object_mut().unwrap();
    for (k, v) in with.as_object().unwrap() {
        target.insert(k.clone(), v.clone());
    }
}

// ---- 9.1 ----

#[test]
fn maps_the_graphql_response() {
    let pr = map(fixture());
    assert_eq!(pr.number, 17066);
    assert_eq!(pr.author, "teemingc");
    assert_eq!(pr.state, PrState::Open);
    assert!(!pr.is_draft);
    assert_eq!(pr.base_ref_oid, "1962666bb7fa32831b21287c031efc599720cfe7");
    assert_eq!(pr.head_ref_oid, "4c57bd392961ff1cadc7225396536274c92dc6dc");
    assert_eq!(pr.pending_review_id.as_deref(), Some("PRR_pending"));
    assert_eq!(pr.mergeable, Mergeable::Mergeable);
    assert_eq!(pr.behind, None);
    assert_eq!(
        pr.issues,
        [PrIssue {
            number: 17000,
            title: "Netlify per-route config".into(),
            url: "https://github.com/sveltejs/kit/issues/17000".into(),
        }]
    );

    // one of each outcome, a commit status among the check runs
    let checks = pr.checks.as_ref().unwrap();
    assert_eq!(
        (checks.failing, checks.running, checks.passed, checks.skipped),
        (1, 1, 2, 1)
    );
    // failing first, otherwise as GitHub lists them. A commit status names itself by its context
    let runs: Vec<_> = checks
        .runs
        .iter()
        .map(|r| (r.workflow.as_str(), r.name.as_str(), r.outcome, r.seconds))
        .collect();
    assert_eq!(
        runs,
        [
            ("CI", "test (ubuntu)", CheckOutcome::Failing, Some(270.0)),
            ("CI", "test (windows)", CheckOutcome::Running, None),
            ("CI", "lint", CheckOutcome::Passed, Some(72.0)),
            ("", "Vercel", CheckOutcome::Passed, None),
            ("", "changeset", CheckOutcome::Skipped, None),
        ]
    );
    let urls: Vec<_> = checks.runs[3..].iter().map(|r| r.url.as_str()).collect();
    assert_eq!(urls, ["https://vercel.com/sveltejs/kit/abc", ""]);

    // asked again after approving, benmccann owes a new review. A reviewer that's gone isn't one
    let reviewers: Vec<_> = pr.reviewers.iter().map(|r| (r.name.as_str(), r.state)).collect();
    assert_eq!(
        reviewers,
        [
            ("teemingc", ReviewerState::ChangesRequested),
            ("benmccann", ReviewerState::Requested),
            ("maintainers", ReviewerState::Requested),
        ]
    );

    // comments and the reviews that say something or started threads, by latest activity
    let comments: Vec<_> = pr
        .comments
        .iter()
        .map(|c| (c.author.as_str(), c.review, c.threads.clone()))
        .collect();
    assert_eq!(
        comments,
        [
            ("ghost", None, None),
            ("pkg-svelte-dev", None, None),
            ("teemingc", Some(ReviewState::ChangesRequested), Some(vec![])),
            (
                "vercel",
                Some(ReviewState::Commented),
                Some(vec!["PRRT_kwDOEiPr8c6gUYvj".to_string()])
            ),
            ("benmccann", Some(ReviewState::Approved), Some(vec![])),
        ]
    );
    // a deleted account has no picture either
    let avatars: Vec<_> = pr.comments[..2].iter().map(|c| c.avatar.as_str()).collect();
    assert_eq!(
        avatars,
        ["", "https://avatars.githubusercontent.com/u/pkg-svelte-dev?s=40"]
    );
    assert_eq!(pr.comments[2].body_md, "The redirects need a test.");

    let (placed, outdated) = (&pr.threads[0], &pr.threads[1]);
    assert_eq!(placed.id, "PRRT_kwDOEiPr8c6gUYvj");
    assert_eq!(placed.path, "packages/adapter-netlify/index.js");
    assert!(!placed.file);
    assert_eq!((placed.line, placed.start_line), (Some(281), Some(281)));
    assert_eq!(placed.side, Side::New);
    assert!(placed.is_resolved);
    assert!(!placed.is_outdated);
    assert!(placed.diff_hunk.contains("route_groups.length === 0"));
    assert_eq!(placed.comments.len(), 2);
    assert!(outdated.file);
    assert_eq!(outdated.line, None);
    assert_eq!(outdated.side, Side::Old);
    assert!(outdated.is_outdated);
    assert_eq!(outdated.comments[0].author, "teemingc");
    assert!(outdated.comments[0].pending);
}

// ---- 9.2 ----

#[test]
fn a_comment_github_lets_you_delete_says_how_a_review_never_does() {
    let mut raw = fixture();
    assign(&mut raw, "/comments/nodes/0", json!({"viewerCanDelete": true}));
    assign(
        &mut raw,
        "/reviewThreads/nodes/0/comments/nodes/0",
        json!({"viewerCanDelete": true}),
    );
    let id = raw["comments"]["nodes"][0]["id"].as_str().unwrap().to_string();
    let pr = map(raw);
    let c = pr.comments.iter().find(|c| c.id == id).unwrap();
    assert_eq!(c.deletable, Some(CommentPlace::Issue));
    assert_eq!(pr.threads[0].comments[0].deletable, Some(CommentPlace::Thread));
    assert_eq!(pr.threads[0].comments[1].deletable, None);
    assert!(
        !pr.comments
            .iter()
            .filter(|c| c.review.is_some())
            .any(|c| c.deletable.is_some())
    );
}

#[test]
fn a_comment_github_lets_you_edit_says_how() {
    let mut raw = fixture();
    assign(&mut raw, "/comments/nodes/0", json!({"viewerCanUpdate": true}));
    assign(
        &mut raw,
        "/reviewThreads/nodes/0/comments/nodes/0",
        json!({"viewerCanUpdate": true}),
    );
    let id = raw["comments"]["nodes"][0]["id"].as_str().unwrap().to_string();
    let pr = map(raw);
    let c = pr.comments.iter().find(|c| c.id == id).unwrap();
    assert_eq!(c.editable, Some(CommentPlace::Issue));
    assert_eq!(pr.threads[0].comments[0].editable, Some(CommentPlace::Thread));
    assert_eq!(pr.threads[0].comments[1].editable, None);
    assert!(
        !pr.comments
            .iter()
            .filter(|c| c.review.is_some())
            .any(|c| c.editable.is_some())
    );
}

#[test]
fn resolve_follows_the_thread_state() {
    let mut raw = fixture();
    assign(
        &mut raw,
        "/reviewThreads/nodes/0",
        json!({"viewerCanResolve": true, "viewerCanUnresolve": false}),
    );
    assign(&mut raw, "/reviewThreads/nodes/1", json!({"viewerCanResolve": true}));
    assign(&mut raw, "", json!({"viewerDidAuthor": true}));
    let pr = map(raw);
    let can: Vec<_> = pr.threads.iter().map(|t| t.can_resolve).collect();
    assert_eq!(can, [false, true]);
    assert!(pr.mine);
}

#[test]
fn merge_defaults_are_nothing_you_may_do() {
    let pr = map(fixture());
    assert_eq!(pr.merge_state, MergeState::Unknown);
    assert!(!pr.can_edit);
    assert!(!pr.can_merge);
    assert_eq!(pr.merge_methods, []);
    assert_eq!(pr.branch_to_delete, None);
}

#[test]
fn merge_open() {
    let mut raw = fixture();
    assign(
        &mut raw,
        "",
        json!({
            "mergeStateStatus": "CLEAN",
            "viewerCanUpdate": true,
            "headRef": {"id": "REF_1"},
            "headRepositoryOwner": {"login": "teemingc"}
        }),
    );
    assign(
        &mut raw,
        "/baseRepository",
        json!({
            "viewerPermission": "WRITE",
            "mergeCommitAllowed": true,
            "rebaseMergeAllowed": true,
            "squashMergeAllowed": true
        }),
    );
    let pr = map(raw);
    assert_eq!(pr.merge_state, MergeState::Clean);
    assert!(pr.can_edit);
    assert!(pr.can_merge);
    assert_eq!(pr.branch_to_delete.as_deref(), Some("REF_1"));
    assert_eq!(pr.head_owner, "teemingc");
    assert_eq!(
        pr.merge_methods,
        [MergeMethod::Squash, MergeMethod::Merge, MergeMethod::Rebase]
    );
}

#[test]
fn merge_triage() {
    let mut raw = fixture();
    assign(&mut raw, "", json!({"headRef": {"id": "REF_1"}}));
    assign(
        &mut raw,
        "/baseRepository",
        json!({"viewerPermission": "TRIAGE", "deleteBranchOnMerge": true}),
    );
    let pr = map(raw);
    assert!(!pr.can_merge);
    assert_eq!(pr.branch_to_delete, None);
}

// ---- 9.3 check_pr_number ----

#[test]
fn only_takes_a_positive_whole_number() {
    assert_eq!(check_pr_number("42").unwrap(), 42);
    for bad in ["0", "-1", "1.5", "01", "", "1;rm", "--help", "99999999999"] {
        assert!(check_pr_number(bad).is_err(), "{bad}");
    }
}

// ---- 9.6 ----

fn summary() -> Value {
    json!({
        "number": 7,
        "title": "Speed up blame",
        "author": {"login": "bob"},
        "headRefName": "perf/blame",
        "baseRefName": "main",
        "isDraft": false,
        "updatedAt": "2026-10-01T00:00:00Z",
        "reviewDecision": "",
        "reviewRequests": [{"login": "me"}, {"slug": "core"}],
        "latestReviews": [
            {"author": {"login": "alice"}, "state": "APPROVED"},
            {"author": {"login": "me"}, "state": "COMMENTED"}
        ]
    })
}

fn raw_summary(v: Value) -> RawSummary {
    serde_json::from_value(v).unwrap()
}

#[test]
fn summary_for_a_reviewer() {
    let s = to_pr_summary(raw_summary(summary()), "me");
    assert_eq!(s.number, 7);
    assert_eq!(s.title, "Speed up blame");
    assert_eq!(s.author, "bob");
    assert_eq!(s.head_ref_name, "perf/blame");
    assert_eq!(s.base_ref_name, "main");
    assert!(!s.is_draft);
    assert_eq!(s.updated_at, "2026-10-01T00:00:00Z");
    assert_eq!(s.review_decision, None);
    assert!(!s.mine);
    assert!(s.requested);
    assert_eq!(s.reviewed, Some(MyReview::Commented));
}

#[test]
fn summary_with_a_ghost_and_a_dismissed_review() {
    let mut v = summary();
    v["author"] = Value::Null;
    v["reviewDecision"] = json!("APPROVED");
    v["latestReviews"] = json!([{"author": {"login": "me"}, "state": "DISMISSED"}]);
    let s = to_pr_summary(raw_summary(v), "me");
    assert_eq!(s.author, "ghost");
    assert_eq!(s.review_decision, Some(ReviewDecision::Approved));
    assert!(s.requested);
    assert_eq!(s.reviewed, None);
}

#[test]
fn summary_for_its_author() {
    let s = to_pr_summary(raw_summary(summary()), "bob");
    assert!(s.mine);
    assert!(!s.requested);
    assert_eq!(s.reviewed, None);
}
