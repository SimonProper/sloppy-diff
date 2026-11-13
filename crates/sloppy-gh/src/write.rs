//! owner: D7-WP3 — 70 §6.4 R30–R36: graphql(), mutations

use serde_json::{Value, json};
use sloppy_core::types::{CommentPlace, MergeOptions, PrChange, Side, Suggestion, VerdictEvent, same_sha};
use sloppy_core::{Error, Result};

use crate::cli::{gh, git};
use crate::commands::Added;

/// 70 §5.2: the viewer's pending review on a PR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReview {
    pub id: String,
    pub comments: Vec<PendingComment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingComment {
    pub path: String,
    pub body: String,
}

/// D7-R34.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftStep {
    Start,
    Add,
    Skip,
}

// ---- D7-R38 ----

/// ponytail: a pending review's first 100 comments are checked for one already there.
const PENDING: &str = "query($pr: ID!) {
  node(id: $pr) {
    ... on PullRequest {
      headRefOid
      reviews(states: PENDING, first: 1) {
        nodes { id comments(first: 100) { nodes { path body } } }
      }
    }
  }
}";
const START: &str = "mutation($pr: ID!, $commit: GitObjectID) {
  addPullRequestReview(input: { pullRequestId: $pr, commitOID: $commit }) { pullRequestReview { id } }
}";
const SUBMIT: &str = "mutation($review: ID!) {
  submitPullRequestReview(input: { pullRequestReviewId: $review, event: COMMENT }) { clientMutationId }
}";
const THREAD: &str = "mutation($input: AddPullRequestReviewThreadInput!) {
  addPullRequestReviewThread(input: $input) { thread { id } }
}";
const REPLY: &str = "mutation($input: AddPullRequestReviewThreadReplyInput!) {
  addPullRequestReviewThreadReply(input: $input) { comment { id } }
}";
const COMMENT: &str = "mutation($pr: ID!, $body: String!) {
  addComment(input: { subjectId: $pr, body: $body }) { clientMutationId }
}";
const SUBMIT_PENDING: &str = "mutation($review: ID!, $event: PullRequestReviewEvent!, $body: String) {
  submitPullRequestReview(input: { pullRequestReviewId: $review, event: $event, body: $body }) { clientMutationId }
}";
const REVIEW: &str = "mutation($pr: ID!, $event: PullRequestReviewEvent!, $body: String) {
  addPullRequestReview(input: { pullRequestId: $pr, event: $event, body: $body }) { clientMutationId }
}";
const UPDATE_BRANCH: &str = "mutation($pr: ID!, $head: GitObjectID!) {
  updatePullRequestBranch(input: { pullRequestId: $pr, expectedHeadOid: $head }) { clientMutationId }
}";
const MERGE: &str = "mutation($pr: ID!, $method: PullRequestMergeMethod!, $head: GitObjectID!, $headline: String, $body: String) {
  mergePullRequest(input: { pullRequestId: $pr, mergeMethod: $method, expectedHeadOid: $head, commitHeadline: $headline, commitBody: $body }) { clientMutationId }
}";
const DELETE_REF: &str = "mutation($ref: ID!) { deleteRef(input: { refId: $ref }) { clientMutationId } }";

fn delete(kind: CommentPlace) -> &'static str {
    match kind {
        CommentPlace::Issue => "mutation($id: ID!) { deleteIssueComment(input: { id: $id }) { clientMutationId } }",
        CommentPlace::Thread => {
            "mutation($id: ID!) { deletePullRequestReviewComment(input: { id: $id }) { clientMutationId } }"
        }
    }
}

fn update(kind: CommentPlace) -> &'static str {
    match kind {
        CommentPlace::Issue => {
            "mutation($id: ID!, $body: String!) { updateIssueComment(input: { id: $id, body: $body }) { clientMutationId } }"
        }
        CommentPlace::Thread => {
            "mutation($id: ID!, $body: String!) { updatePullRequestReviewComment(input: { pullRequestReviewCommentId: $id, body: $body }) { clientMutationId } }"
        }
    }
}

fn resolve(resolved: bool) -> &'static str {
    if resolved {
        "mutation($id: ID!) { resolveReviewThread(input: { threadId: $id }) { clientMutationId } }"
    } else {
        "mutation($id: ID!) { unresolveReviewThread(input: { threadId: $id }) { clientMutationId } }"
    }
}

fn change(change: PrChange) -> &'static str {
    match change {
        PrChange::Close => {
            "mutation($pr: ID!) { closePullRequest(input: { pullRequestId: $pr }) { clientMutationId } }"
        }
        PrChange::Reopen => {
            "mutation($pr: ID!) { reopenPullRequest(input: { pullRequestId: $pr }) { clientMutationId } }"
        }
        PrChange::Ready => {
            "mutation($pr: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $pr }) { clientMutationId } }"
        }
        PrChange::Draft => {
            "mutation($pr: ID!) { convertPullRequestToDraft(input: { pullRequestId: $pr }) { clientMutationId } }"
        }
    }
}

// ---- D7-R30, R31 ----

/// D7-R30: one GraphQL call through `gh api graphql --input -`; its `errors` joined, else `data`.
async fn graphql(root: &str, query: &str, variables: Value) -> Result<Value> {
    let input = json!({ "query": query, "variables": variables }).to_string();
    let mut out: Value = serde_json::from_str(&gh(root, &["api", "graphql", "--input", "-"], Some(&input)).await?)?;
    let messages: Vec<&str> = out["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| e["message"].as_str().unwrap_or_default())
        .collect();
    if !messages.is_empty() {
        return Err(Error::msg(messages.join(", ")));
    }
    Ok(out["data"].take())
}

const MAX_BODY: usize = 65_536;

fn node_id(s: &str) -> bool {
    (1..=100).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn sha(s: &str, full: bool) -> bool {
    let n = if full { 40..=40 } else { 7..=40 };
    n.contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// JS `.length`.
fn too_long(s: &str) -> bool {
    s.encode_utf16().count() > MAX_BODY
}

fn check_node(s: &str, what: &str) -> Result<()> {
    node_id(s)
        .then_some(())
        .ok_or_else(|| Error::bad(format!("Invalid {what}")))
}

fn check_full_sha(s: &str) -> Result<()> {
    sha(s, true)
        .then_some(())
        .ok_or_else(|| Error::bad(format!("Invalid commit: {s}")))
}

fn check_body(s: &str) -> Result<()> {
    if s.trim().is_empty() || too_long(s) {
        return Err(not_takeable());
    }
    Ok(())
}

fn not_takeable() -> Error {
    Error::bad("That comment is not one GitHub can take")
}

/// D7-R32.
pub(crate) fn check_suggestion(s: &Suggestion) -> Result<()> {
    let line_ok = |n: Option<u32>| n.is_none_or(|n| n >= 1);
    match s {
        Suggestion::Reply { thread, body } => {
            check_body(body)?;
            node_id(thread).then_some(()).ok_or_else(not_takeable)
        }
        Suggestion::Review {
            path,
            line,
            start_line,
            body,
            ..
        } => {
            check_body(body)?;
            let span_ok = match (line, start_line) {
                (_, None) => true,
                (Some(l), Some(s)) => s <= l,
                (None, Some(_)) => false,
            };
            (!path.is_empty() && line_ok(*line) && line_ok(*start_line) && span_ok)
                .then_some(())
                .ok_or_else(not_takeable)
        }
    }
}

/// D7-R33. Panics on a reply, which has no thread input.
pub(crate) fn thread_input(review_id: &str, s: &Suggestion) -> Value {
    let Suggestion::Review {
        path,
        side,
        line,
        start_line,
        body,
    } = s
    else {
        unreachable!("thread_input of a reply")
    };
    let mut o = json!({ "pullRequestReviewId": review_id, "path": path, "body": body });
    let Some(line) = line else {
        o["subjectType"] = "FILE".into();
        return o;
    };
    let side = if *side == Side::Old { "LEFT" } else { "RIGHT" };
    o["subjectType"] = "LINE".into();
    o["line"] = (*line).into();
    o["side"] = side.into();
    if let Some(start) = start_line.filter(|s| s < line) {
        o["startLine"] = start.into();
        o["startSide"] = side.into();
    }
    o
}

/// D7-R34.
pub(crate) fn draft_step(
    pending: Option<&PendingReview>,
    head: &str,
    commit: &str,
    s: &Suggestion,
    post: bool,
) -> Result<DraftStep> {
    if matches!(s, Suggestion::Review { .. }) && !same_sha(head, commit) {
        let at = head.get(..7).unwrap_or(head);
        return Err(Error::bad(format!(
            "The pull request has new commits since this page loaded (now at {at}), reload to comment on them"
        )));
    }
    let Some(pending) = pending else {
        return Ok(DraftStep::Start);
    };
    if post {
        return Err(Error::bad(
            "You have a review in progress, add this to it or finish it on GitHub first",
        ));
    }
    let (body, path) = match s {
        Suggestion::Review { path, body, .. } => (body, Some(path)),
        Suggestion::Reply { body, .. } => (body, None),
    };
    let same = pending
        .comments
        .iter()
        .any(|c| c.body.trim() == body.trim() && path.is_none_or(|p| *p == c.path));
    Ok(if same { DraftStep::Skip } else { DraftStep::Add })
}

/// `node.reviews.nodes[0]`
fn pending_review(data: &Value) -> Option<PendingReview> {
    let r = data.pointer("/node/reviews/nodes/0")?;
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    Some(PendingReview {
        id: text(r, "id"),
        comments: r
            .pointer("/comments/nodes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|c| PendingComment {
                path: text(c, "path"),
                body: text(c, "body"),
            })
            .collect(),
    })
}

/// ponytail: one global lock instead of one per PR; comments on different PRs queue behind each other.
static DRAFTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// D7-R35.
pub(crate) async fn add_review_comment(
    root: &str,
    pr: &str,
    commit: &str,
    s: &Suggestion,
    post: bool,
) -> Result<Added> {
    check_node(pr, "pull request")?;
    if !sha(commit, false) {
        return Err(Error::bad(format!("Invalid commit: {commit}")));
    }
    check_suggestion(s)?;
    // two at once would each find no pending review, and GitHub rejects the second
    let _lock = DRAFTING.lock().await;
    let data = graphql(root, PENDING, json!({ "pr": pr })).await?;
    let pending = pending_review(&data);
    let head = data
        .pointer("/node/headRefOid")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let review = match draft_step(pending.as_ref(), head, commit, s, post)? {
        DraftStep::Skip => return Ok(Added::Already),
        DraftStep::Add => pending.map(|p| p.id).unwrap_or_default(),
        DraftStep::Start => {
            let full = git(root, &["rev-parse", "--verify", &format!("{commit}^{{commit}}")]).await?;
            let started = graphql(root, START, json!({ "pr": pr, "commit": full.trim() })).await?;
            started
                .pointer("/addPullRequestReview/pullRequestReview/id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        }
    };
    match s {
        Suggestion::Reply { thread, body } => {
            let input = json!({ "pullRequestReviewId": review, "pullRequestReviewThreadId": thread, "body": body });
            graphql(root, REPLY, json!({ "input": input })).await?
        }
        Suggestion::Review { .. } => graphql(root, THREAD, json!({ "input": thread_input(&review, s) })).await?,
    };
    if post {
        graphql(root, SUBMIT, json!({ "review": review })).await?;
    }
    Ok(Added::Added)
}

// ---- D7-R36 ----

pub(crate) async fn add_pr_comment(root: &str, pr: &str, body: &str) -> Result<()> {
    check_node(pr, "pull request")?;
    check_body(body)?;
    graphql(root, COMMENT, json!({ "pr": pr, "body": body }))
        .await
        .map(drop)
}

pub(crate) async fn edit_comment(root: &str, id: &str, kind: CommentPlace, body: &str) -> Result<()> {
    check_node(id, "comment")?;
    check_body(body)?;
    graphql(root, update(kind), json!({ "id": id, "body": body }))
        .await
        .map(drop)
}

pub(crate) async fn delete_comment(root: &str, id: &str, kind: CommentPlace) -> Result<()> {
    check_node(id, "comment")?;
    graphql(root, delete(kind), json!({ "id": id })).await.map(drop)
}

pub(crate) async fn resolve_thread(root: &str, id: &str, resolved: bool) -> Result<()> {
    check_node(id, "thread")?;
    graphql(root, resolve(resolved), json!({ "id": id })).await.map(drop)
}

pub(crate) async fn submit_review(root: &str, pr: &str, event: VerdictEvent, body: &str) -> Result<()> {
    check_node(pr, "pull request")?;
    if too_long(body) {
        return Err(Error::bad("That review is too long"));
    }
    let data = graphql(root, PENDING, json!({ "pr": pr })).await?;
    let text = Some(body.trim()).filter(|t| !t.is_empty());
    match pending_review(&data) {
        Some(p) => {
            graphql(
                root,
                SUBMIT_PENDING,
                json!({ "review": p.id, "event": event, "body": text }),
            )
            .await
        }
        None => graphql(root, REVIEW, json!({ "pr": pr, "event": event, "body": text })).await,
    }
    .map(drop)
}

pub(crate) async fn change_pull_request(root: &str, pr: &str, to: PrChange) -> Result<()> {
    check_node(pr, "pull request")?;
    graphql(root, change(to), json!({ "pr": pr })).await.map(drop)
}

/// ponytail: merges the base in; GitHub's rebase update isn't offered.
pub(crate) async fn update_branch(root: &str, pr: &str, head: &str) -> Result<()> {
    check_node(pr, "pull request")?;
    check_full_sha(head)?;
    graphql(root, UPDATE_BRANCH, json!({ "pr": pr, "head": head }))
        .await
        .map(drop)
}

pub(crate) async fn merge_pull_request(root: &str, pr: &str, o: &MergeOptions) -> Result<()> {
    check_node(pr, "pull request")?;
    check_full_sha(&o.head)?;
    if o.delete_branch.as_deref().is_some_and(|b| !node_id(b)) {
        return Err(Error::bad("Invalid branch"));
    }
    fn text(x: &Option<String>) -> Result<Option<&str>> {
        match x {
            Some(x) if too_long(x) => Err(Error::bad("That commit message is too long")),
            Some(x) => Ok(Some(x.trim()).filter(|t| !t.is_empty())),
            None => Ok(None),
        }
    }
    let (headline, body) = (text(&o.headline)?, text(&o.body)?);
    let vars = json!({ "pr": pr, "method": o.method, "head": o.head, "headline": headline, "body": body });
    graphql(root, MERGE, vars).await?;
    if let Some(r) = &o.delete_branch {
        graphql(root, DELETE_REF, json!({ "ref": r }))
            .await
            .map_err(|e| Error::msg(format!("Merged, but the branch wasn't deleted: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
