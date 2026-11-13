use std::str::FromStr;
use std::sync::{Arc, Mutex};

use sloppy_core::types::MergeMethod;
use sloppy_git::testing::TestRepo;

use super::*;
use crate::cli::stub;

const HEAD: &str = "4c57bd392961ff1cadc7225396536274c92dc6dc";

fn review(line: Option<u32>, start_line: Option<u32>, side: Side) -> Suggestion {
    Suggestion::Review {
        path: "a.ts".into(),
        side,
        line,
        start_line,
        body: "hm".into(),
    }
}

fn reply(thread: &str, body: &str) -> Suggestion {
    Suggestion::Reply {
        thread: thread.into(),
        body: body.into(),
    }
}

/// A stubbed root whose every gh call is recorded (stdin as JSON) and answered by `answer`.
fn record(root: &str, answer: impl Fn(&Value) -> Result<String> + Send + Sync + 'static) -> Arc<Mutex<Vec<Value>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    stub::set(root, move |c| {
        assert_eq!(c.args, ["api", "graphql", "--input", "-"]);
        let input: Value = serde_json::from_str(c.input.as_deref().unwrap()).unwrap();
        log.lock().unwrap().push(input.clone());
        answer(&input)
    });
    seen
}

fn no_gh(root: &str) -> Arc<Mutex<Vec<Value>>> {
    record(root, |_| Err(Error::msg("gh was asked")))
}

fn rejected<T>(r: Result<T>, seen: &Arc<Mutex<Vec<Value>>>) {
    let e = r.err().expect("rejected");
    assert_ne!(e.to_string(), "gh was asked");
    assert!(seen.lock().unwrap().is_empty());
}

// ---- 9.3 ----

#[tokio::test]
async fn rejected_before_gh_is_spawned() {
    let root = "/stub/validate";
    let seen = no_gh(root);
    let (x, big) = ("x".repeat(65_537), "x".repeat(65_537));
    rejected(delete_comment(root, "IC_1;rm", CommentPlace::Issue).await, &seen);
    rejected(edit_comment(root, "IC_1;rm", CommentPlace::Issue, "hi").await, &seen);
    rejected(edit_comment(root, "IC_1", CommentPlace::Issue, "  ").await, &seen);
    rejected(add_pr_comment(root, "PR_1;rm", "hi").await, &seen);
    rejected(add_pr_comment(root, "PR_1", "  ").await, &seen);
    rejected(add_pr_comment(root, "PR_1", &x).await, &seen);
    rejected(resolve_thread(root, "PRRT_1;rm", true).await, &seen);
    rejected(submit_review(root, "PR_1;rm", VerdictEvent::Approve, "").await, &seen);
    rejected(submit_review(root, "PR_1", VerdictEvent::Comment, &big).await, &seen);
    rejected(change_pull_request(root, "PR_1;rm", PrChange::Close).await, &seen);
    rejected(update_branch(root, "PR_1", "abc1234").await, &seen);
    let merge = |head: &str, delete_branch: Option<&str>, body: Option<&str>| MergeOptions {
        method: MergeMethod::Squash,
        head: head.into(),
        headline: None,
        body: body.map(String::from),
        delete_branch: delete_branch.map(String::from),
    };
    let full = "a".repeat(40);
    rejected(
        merge_pull_request(root, "PR_1", &merge("HEAD", None, None)).await,
        &seen,
    );
    rejected(
        merge_pull_request(root, "PR_1", &merge(&full, Some("R;rm"), None)).await,
        &seen,
    );
    rejected(
        merge_pull_request(root, "PR_1", &merge(&full, None, Some(&big))).await,
        &seen,
    );
    rejected(
        add_review_comment(root, "PR_1", "HEAD", &review(Some(1), None, Side::New), false).await,
        &seen,
    );
    rejected(
        add_review_comment(root, "PR_1;x", HEAD, &review(Some(1), None, Side::New), false).await,
        &seen,
    );
}

#[test]
fn enums_parse_only_their_wire_names() {
    assert!(CommentPlace::from_str("review").is_err());
    assert!(VerdictEvent::from_str("MERGE").is_err());
    assert!(PrChange::from_str("merge").is_err());
    assert!(PrChange::from_str("__proto__").is_err());
    assert!(MergeMethod::from_str("FAST").is_err());
    assert_eq!(
        VerdictEvent::from_str("REQUEST_CHANGES").unwrap(),
        VerdictEvent::RequestChanges
    );
}

// ---- 9.4 ----

#[test]
fn thread_input_shapes() {
    let at = |side, line, start| thread_input("R", &review(line, start, side));
    assert_eq!(
        at(Side::New, Some(12), Some(10)),
        json!({"pullRequestReviewId": "R", "path": "a.ts", "body": "hm", "subjectType": "LINE",
               "line": 12, "side": "RIGHT", "startLine": 10, "startSide": "RIGHT"})
    );
    let old = at(Side::Old, Some(3), Some(3));
    assert_eq!((&old["line"], &old["side"]), (&json!(3), &json!("LEFT")));
    assert!(old.get("startLine").is_none());
    assert!(at(Side::Old, Some(3), None).get("startLine").is_none());
    assert_eq!(
        at(Side::New, None, None),
        json!({"pullRequestReviewId": "R", "path": "a.ts", "body": "hm", "subjectType": "FILE"})
    );
}

#[test]
fn check_suggestion_table() {
    let ok = |f: &dyn Fn(&mut Suggestion)| {
        let mut s = review(Some(2), None, Side::New);
        f(&mut s);
        check_suggestion(&s)
    };
    let set = |body: Option<&str>, line: Option<Option<u32>>, start: Option<u32>| {
        let (body, line, start) = (body.map(String::from), line, start);
        move |s: &mut Suggestion| {
            let Suggestion::Review {
                body: b,
                line: l,
                start_line,
                ..
            } = s
            else {
                unreachable!()
            };
            *b = body.clone().unwrap_or(b.clone());
            *l = line.unwrap_or(*l);
            *start_line = start;
        }
    };
    assert!(ok(&set(None, None, None)).is_ok());
    assert!(ok(&set(Some(" "), None, None)).is_err());
    assert!(ok(&set(None, Some(Some(0)), None)).is_err());
    assert!(ok(&set(None, None, Some(5))).is_err());
    assert!(ok(&set(None, Some(None), Some(1))).is_err());
    assert!(ok(&set(Some(&"x".repeat(70_000)), None, None)).is_err());
    assert!(check_suggestion(&reply("PRRT_1", "x")).is_ok());
    assert!(check_suggestion(&reply("a b", "x")).is_err());
    // a parse failure at the boundary
    assert!(
        serde_json::from_value::<Suggestion>(json!({"kind": "review", "path": "a", "side": "up", "body": "x"}))
            .is_err()
    );
    assert!(serde_json::from_value::<Suggestion>(json!({"kind": "reply", "body": "x"})).is_err());
}

#[test]
fn body_length_counts_utf16_units() {
    // 32 769 astral chars are 65 538 units
    assert!(check_body(&"😀".repeat(32_768)).is_ok());
    assert!(check_body(&"😀".repeat(32_769)).is_err());
}

// ---- 9.5 ----

#[test]
fn draft_step_table() {
    let pending = |c: &[(&str, &str)]| {
        Some(PendingReview {
            id: "PRR_1".into(),
            comments: c
                .iter()
                .map(|(p, b)| PendingComment {
                    path: (*p).into(),
                    body: (*b).into(),
                })
                .collect(),
        })
    };
    let rename = || Suggestion::Review {
        path: "a.ts".into(),
        side: Side::New,
        line: Some(2),
        start_line: None,
        body: "Rename this".into(),
    };
    let step =
        |p: Option<PendingReview>, commit: &str, s: &Suggestion, post| draft_step(p.as_ref(), HEAD, commit, s, post);
    assert_eq!(step(None, &HEAD[..12], &rename(), false).unwrap(), DraftStep::Start);
    assert_eq!(
        step(pending(&[]), &HEAD[..12], &rename(), false).unwrap(),
        DraftStep::Add
    );
    let same = || pending(&[("a.ts", "Rename this\n")]);
    assert_eq!(step(same(), HEAD, &rename(), false).unwrap(), DraftStep::Skip);
    let other = Suggestion::Review {
        path: "b.ts".into(),
        side: Side::New,
        line: Some(2),
        start_line: None,
        body: "Rename this".into(),
    };
    assert_eq!(step(same(), HEAD, &other, false).unwrap(), DraftStep::Add);
    assert_eq!(
        step(same(), HEAD, &reply("PRRT_1", "Rename this"), false).unwrap(),
        DraftStep::Skip
    );
    let e = step(pending(&[]), "1962666bb7fa", &rename(), false).unwrap_err();
    assert!(
        e.to_string().contains("new commits") && e.to_string().contains("(now at 4c57bd3)"),
        "{e}"
    );
    assert_eq!(
        step(pending(&[]), "1962666bb7fa", &reply("PRRT_1", "Yes"), false).unwrap(),
        DraftStep::Add
    );
    assert_eq!(step(None, HEAD, &rename(), true).unwrap(), DraftStep::Start);
    let e = step(pending(&[]), HEAD, &rename(), true).unwrap_err();
    assert!(e.to_string().contains("review in progress"));
}

// ---- flows ----

fn queries(seen: &Arc<Mutex<Vec<Value>>>) -> Vec<(String, Value)> {
    let first_word = |q: &str| {
        q.lines()
            .nth(1)
            .unwrap_or(q)
            .trim()
            .split(['(', ' '])
            .next()
            .unwrap()
            .to_string()
    };
    seen.lock()
        .unwrap()
        .iter()
        .map(|c| (first_word(c["query"].as_str().unwrap()), c["variables"].clone()))
        .collect()
}

#[tokio::test]
async fn graphql_joins_errors() {
    stub::set("/stub/errors", |_| {
        Ok(json!({"errors": [{"message": "a"}, {"message": "b"}], "data": null}).to_string())
    });
    let e = graphql("/stub/errors", "q", json!({})).await.unwrap_err();
    assert_eq!(e.to_string(), "a, b");
    stub::set("/stub/data", |_| Ok(json!({"data": {"x": 1}}).to_string()));
    assert_eq!(graphql("/stub/data", "q", json!({})).await.unwrap(), json!({"x": 1}));
}

#[tokio::test]
async fn review_comment_starts_a_review_and_posts_at_once() {
    let repo = TestRepo::new("gh-start");
    repo.git(&["init", "-q"]);
    repo.commit("c");
    let full = repo.git(&["rev-parse", "HEAD"]);
    let head = full.clone();
    let root = repo.root().to_string();
    let seen = record(&root, move |c| {
        let q = c["query"].as_str().unwrap();
        Ok(if q.starts_with("query") {
            json!({"data": {"node": {"headRefOid": head, "reviews": {"nodes": []}}}})
        } else if q.contains("addPullRequestReview(") {
            json!({"data": {"addPullRequestReview": {"pullRequestReview": {"id": "PRR_new"}}}})
        } else {
            json!({"data": {}})
        }
        .to_string())
    });
    let s = review(Some(4), Some(2), Side::New);
    let added = add_review_comment(&root, "PR_1", &full[..12], &s, true).await.unwrap();
    assert_eq!(added, Added::Added);
    let calls = queries(&seen);
    let names: Vec<&str> = calls.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "node",
            "addPullRequestReview",
            "addPullRequestReviewThread",
            "submitPullRequestReview"
        ]
    );
    assert_eq!(calls[1].1, json!({"pr": "PR_1", "commit": full}));
    assert_eq!(calls[2].1["input"]["pullRequestReviewId"], "PRR_new");
    assert_eq!(calls[3].1, json!({"review": "PRR_new"}));
}

#[tokio::test]
async fn review_comment_adds_to_the_pending_one_or_skips() {
    let head = HEAD.to_string();
    let root = "/stub/pending";
    let seen = record(root, move |c| {
        let q = c["query"].as_str().unwrap();
        Ok(if q.starts_with("query") {
            json!({"data": {"node": {"headRefOid": head, "reviews": {"nodes": [
                {"id": "PRR_1", "comments": {"nodes": [{"path": "a.ts", "body": "hm"}]}}]}}}})
        } else {
            json!({"data": {}})
        }
        .to_string())
    });
    // already there
    let s = review(Some(4), None, Side::New);
    assert_eq!(
        add_review_comment(root, "PR_1", HEAD, &s, false).await.unwrap(),
        Added::Already
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
    // a reply joins the pending review
    let r = reply("PRRT_9", "new words");
    assert_eq!(
        add_review_comment(root, "PR_1", HEAD, &r, false).await.unwrap(),
        Added::Added
    );
    let calls = queries(&seen);
    assert_eq!(calls[2].0, "addPullRequestReviewThreadReply");
    assert_eq!(
        calls[2].1,
        json!({"input": {"pullRequestReviewId": "PRR_1", "pullRequestReviewThreadId": "PRRT_9", "body": "new words"}})
    );
}

#[tokio::test]
async fn submit_review_finishes_the_pending_one_or_makes_one() {
    let pending = Arc::new(Mutex::new(true));
    let on = pending.clone();
    let root = "/stub/submit";
    let seen = record(root, move |c| {
        let q = c["query"].as_str().unwrap();
        let nodes = if *on.lock().unwrap() {
            json!([{"id": "PRR_1", "comments": {"nodes": []}}])
        } else {
            json!([])
        };
        Ok(if q.starts_with("query") {
            json!({"data": {"node": {"reviews": {"nodes": nodes}}}})
        } else {
            json!({"data": {}})
        }
        .to_string())
    });
    submit_review(root, "PR_1", VerdictEvent::RequestChanges, "  fix it \n")
        .await
        .unwrap();
    assert_eq!(
        seen.lock().unwrap()[1]["variables"],
        json!({"review": "PRR_1", "event": "REQUEST_CHANGES", "body": "fix it"})
    );
    *pending.lock().unwrap() = false;
    submit_review(root, "PR_1", VerdictEvent::Approve, "").await.unwrap();
    assert_eq!(
        seen.lock().unwrap()[3]["variables"],
        json!({"pr": "PR_1", "event": "APPROVE", "body": null})
    );
}

#[tokio::test]
async fn merge_then_branch_delete_failure_is_named() {
    let root = "/stub/merge";
    let seen = record(root, |c| {
        if c["query"].as_str().unwrap().contains("deleteRef") {
            return Ok(json!({"errors": [{"message": "nope"}]}).to_string());
        }
        Ok(json!({"data": {}}).to_string())
    });
    let o = MergeOptions {
        method: MergeMethod::Squash,
        head: "a".repeat(40),
        headline: Some(" Title ".into()),
        body: Some("  ".into()),
        delete_branch: Some("REF_1".into()),
    };
    let e = merge_pull_request(root, "PR_1", &o).await.unwrap_err();
    assert_eq!(e.to_string(), "Merged, but the branch wasn't deleted: nope");
    let calls = queries(&seen);
    assert_eq!(
        calls[0].1,
        json!({"pr": "PR_1", "method": "SQUASH", "head": "a".repeat(40), "headline": "Title", "body": null})
    );
    assert_eq!(calls[1].1, json!({"ref": "REF_1"}));
}
