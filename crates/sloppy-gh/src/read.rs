//! owner: D7-WP1 — 70 §6.2: QUERY, to_pull_request, load/read/checkout_pull_request

use std::path::Path;

use futures::future::{join, try_join};
use indexmap::IndexMap;
use serde::Deserialize;
use sloppy_core::js::js_trim;
use sloppy_core::types::{
    Check, CheckOutcome, Checks, CommentPlace, MergeMethod, MergeState, Mergeable, PrComment, PrIssue, PrState,
    PullRequest, ReviewState, ReviewThread, Reviewer, ReviewerState, Side,
};
use sloppy_core::{Error, Result};
use sloppy_git::{merge_base, resolve_commit};

use crate::cli::{check_pr_number, gh, git, git_fetch};

/// What the page shows for `?pr=n`: the PR and the range `from..to` (D7-R15).
#[derive(Debug, Clone, PartialEq)]
pub struct PrRead {
    pub pr: PullRequest,
    pub from: String,
    pub to: String,
}

// ---- raw GraphQL (70 §5.1): gh.ts RawPullRequest / RawComment / RawCheck, same field names ----

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawAuthor {
    pub login: String,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawId {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawLogin {
    pub login: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawNodes<T> {
    pub nodes: Vec<T>,
}

impl<T> Default for RawNodes<T> {
    fn default() -> Self {
        RawNodes { nodes: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawComment {
    pub id: String,
    /// null for a deleted account
    #[serde(default)]
    pub author: Option<RawAuthor>,
    pub body: String,
    #[serde(rename = "bodyHTML")]
    pub body_html: String,
    pub created_at: String,
    pub url: String,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub diff_hunk: Option<String>,
    /// the review a line comment was made in
    #[serde(default)]
    pub pull_request_review: Option<RawId>,
    #[serde(default)]
    pub viewer_can_delete: Option<bool>,
    #[serde(default)]
    pub viewer_can_update: Option<bool>,
}

/// `submitted.nodes[]`: RawComment minus createdAt/diffHunk, plus state and submittedAt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawReview {
    pub id: String,
    #[serde(default)]
    pub author: Option<RawAuthor>,
    pub body: String,
    #[serde(rename = "bodyHTML")]
    pub body_html: String,
    pub url: String,
    pub state: ReviewState,
    pub submitted_at: String,
    #[serde(default)]
    pub pull_request_review: Option<RawId>,
    #[serde(default)]
    pub viewer_can_delete: Option<bool>,
    #[serde(default)]
    pub viewer_can_update: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawBaseRepository {
    pub url: String,
    pub ssh_url: String,
    #[serde(default)]
    pub viewer_permission: Option<String>,
    #[serde(default)]
    pub merge_commit_allowed: Option<bool>,
    #[serde(default)]
    pub squash_merge_allowed: Option<bool>,
    #[serde(default)]
    pub rebase_merge_allowed: Option<bool>,
    #[serde(default)]
    pub delete_branch_on_merge: Option<bool>,
}

/// A team has a name instead of a login.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawRequested {
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawReviewRequest {
    /// null for a reviewer that's gone
    #[serde(default)]
    pub requested_reviewer: Option<RawRequested>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawLatestReview {
    #[serde(default)]
    pub author: Option<RawAuthor>,
    pub state: ReviewState,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawWorkflow {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawWorkflowRun {
    pub workflow: RawWorkflow,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawCheckSuite {
    #[serde(default)]
    pub workflow_run: Option<RawWorkflowRun>,
}

/// A check run or a commit status, whichever fields its kind has.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawCheck {
    pub name: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub details_url: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub check_suite: Option<RawCheckSuite>,
    pub context: Option<String>,
    pub state: Option<String>,
    pub target_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawRollup {
    pub contexts: RawNodes<RawCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawCommit {
    #[serde(default)]
    pub status_check_rollup: Option<RawRollup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawCommitNode {
    pub commit: RawCommit,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawThread {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub start_line: Option<u32>,
    /// "LEFT" | "RIGHT"
    pub diff_side: String,
    /// "LINE" | "FILE"
    pub subject_type: String,
    pub is_resolved: bool,
    pub is_outdated: bool,
    #[serde(default)]
    pub viewer_can_resolve: Option<bool>,
    #[serde(default)]
    pub viewer_can_unresolve: Option<bool>,
    pub comments: RawNodes<RawComment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawPullRequest {
    /// not in the JSON: fetch_raw copies it from `data.viewer.avatarUrl`
    #[serde(default)]
    pub viewer_avatar: Option<String>,
    /// not in the JSON: fetch_raw asks the Stacks API beside the query
    #[serde(skip)]
    pub stack: Option<sloppy_core::types::Stack>,
    pub id: String,
    pub number: u64,
    pub title: String,
    pub body: String,
    #[serde(rename = "bodyHTML")]
    pub body_html: String,
    pub url: String,
    pub state: PrState,
    pub is_draft: bool,
    pub mergeable: Mergeable,
    #[serde(default)]
    pub merge_state_status: Option<MergeState>,
    #[serde(default)]
    pub viewer_did_author: Option<bool>,
    #[serde(default)]
    pub viewer_can_update: Option<bool>,
    #[serde(default)]
    pub viewer_can_update_branch: Option<bool>,
    /// the branch, null once it's deleted
    #[serde(default)]
    pub head_ref: Option<RawId>,
    /// null once the fork is deleted
    #[serde(default)]
    pub head_repository_owner: Option<RawLogin>,
    #[serde(default)]
    pub author: Option<RawAuthor>,
    pub base_ref_name: String,
    pub head_ref_name: String,
    pub base_ref_oid: String,
    pub head_ref_oid: String,
    pub base_repository: RawBaseRepository,
    #[serde(default)]
    pub review_requests: RawNodes<RawReviewRequest>,
    #[serde(default)]
    pub latest_reviews: RawNodes<RawLatestReview>,
    #[serde(default)]
    pub commits: RawNodes<RawCommitNode>,
    #[serde(default)]
    pub closing_issues_references: RawNodes<PrIssue>,
    #[serde(default)]
    pub comments: RawNodes<RawComment>,
    #[serde(default)]
    pub reviews: RawNodes<RawId>,
    #[serde(default)]
    pub submitted: RawNodes<RawReview>,
    #[serde(default)]
    pub review_threads: RawNodes<RawThread>,
}

// ---- API ----

/// gh.ts QUERY (70 §8.1). `ponytail:` the first 100 of each, no paging: a PR with more loses the rest.
const QUERY: &str = include_str!("../assets/pull_request.graphql");

/// D7-R10: the pull request as GitHub's GraphQL has it, with the viewer's avatar.
async fn fetch_raw(root: &str, number: u64) -> Result<RawPullRequest> {
    let (number_arg, query_arg) = (format!("number={number}"), format!("query={QUERY}"));
    let args = [
        "api",
        "graphql",
        // gh fills these in from the repo's remotes
        "-F",
        "owner={owner}",
        "-F",
        "repo={repo}",
        "-F",
        &number_arg,
        "-f",
        &query_arg,
    ];
    let (out, mut stacks) = futures::join!(gh(root, &args, None), crate::stack::stacks(root, Some(number)));
    let mut json: serde_json::Value = serde_json::from_str(&out?)?;
    let viewer = json
        .pointer("/data/viewer/avatarUrl")
        .and_then(|v| v.as_str())
        .map(String::from);
    let pr = match json.pointer_mut("/data/repository/pullRequest") {
        Some(pr) if !pr.is_null() => pr.take(),
        _ => return Err(Error::msg(format!("No pull request #{number}"))),
    };
    let mut raw: RawPullRequest = serde_json::from_value(pr)?;
    raw.viewer_avatar = viewer;
    raw.stack = stacks.pop();
    Ok(raw)
}

/// D7-R5: `gh pr checkout <n>` in `cwd` (D8 addPrWorktree).
pub async fn checkout_pull_request(cwd: &Path, number: u64) -> Result<()> {
    let n = check_pr_number(&number.to_string())?.to_string();
    gh(&cwd.to_string_lossy(), &["pr", "checkout", &n], None).await?;
    Ok(())
}

/// D7-R14: `to_pull_request(fetch_raw(root, n))`, no git work (D5 prContextOf).
pub async fn load_pull_request(root: &str, number: u64) -> Result<PullRequest> {
    let n = check_pr_number(&number.to_string())?;
    Ok(to_pull_request(fetch_raw(root, n).await?))
}

/// D7-R15: the page's PR selection (D1 page load, mode = pr).
pub async fn read_pull_request(root: &str, number: u64) -> Result<PrRead> {
    let n = check_pr_number(&number.to_string())?;
    let raw = fetch_raw(root, n).await?;
    let (ssh_url, https_url) = (raw.base_repository.ssh_url.clone(), raw.base_repository.url.clone());
    let mut pr = to_pull_request(raw);
    let (head, base) = (pr.head_ref_oid.as_str(), pr.base_ref_oid.as_str());
    let have = |sha: &str| {
        let sha = sha.to_string();
        async move { resolve_commit(root, &sha).await.is_ok() }
    };
    let (have_head, have_base) = join(have(head), have(base)).await;
    if !have_head || !have_base {
        let proto = gh(root, &["config", "get", "git_protocol"], None)
            .await
            .unwrap_or_default();
        let url = if proto.trim() == "ssh" { &ssh_url } else { &https_url };
        // into FETCH_HEAD only, no refs of the repo change
        if !have_head {
            git_fetch(root, &["--quiet", url, &format!("refs/pull/{n}/head")]).await?;
        }
        // the base by its commit: its branch may be gone since, GitHub still serves the commit
        if !have_base {
            let _ = git_fetch(root, &["--quiet", url, base]).await;
        }
    }
    if !have(base).await {
        return Err(Error::msg(format!(
            "The base of #{n}, {}, can't be fetched from GitHub",
            pr.base_ref_name
        )));
    }
    let (from, to) = try_join(merge_base(root, base, head), resolve_commit(root, head)).await?;
    let Some(from) = from else {
        return Err(Error::msg(format!("#{n} shares no history with {}", pr.base_ref_name)));
    };
    // the commits on the base since the PR split off it
    let behind = git(root, &["rev-list", "--count", &format!("{from}..{base}")]).await?;
    let behind = behind
        .trim()
        .parse()
        .map_err(|_| Error::msg(format!("Not a count: {behind}")))?;
    pr.behind = Some(behind);
    Ok(PrRead { pr, from, to })
}

/// The comment mapper of D7-R11: `kind` only says how where GitHub lets the viewer.
fn comment(c: &RawComment, kind: Option<CommentPlace>) -> PrComment {
    PrComment {
        id: c.id.clone(),
        // a deleted account has no author
        author: login(&c.author),
        avatar: avatar(&c.author),
        body: c.body.clone(),
        created_at: c.created_at.clone(),
        url: c.url.clone(),
        pending: c.state.as_deref() == Some("PENDING"),
        body_md: crate::markdown::github_markdown(&c.body, &c.body_html),
        review: None,
        threads: None,
        deletable: kind.filter(|_| c.viewer_can_delete == Some(true)),
        editable: kind.filter(|_| c.viewer_can_update == Some(true)),
    }
}

fn login(a: &Option<RawAuthor>) -> String {
    a.as_ref().map_or("ghost", |a| &a.login).to_string()
}

fn avatar(a: &Option<RawAuthor>) -> String {
    a.as_ref().map_or("", |a| &a.avatar_url).to_string()
}

/// D7-R11.
pub fn to_pull_request(raw: RawPullRequest) -> PullRequest {
    let threads: Vec<ReviewThread> = raw
        .review_threads
        .nodes
        .iter()
        .map(|t| ReviewThread {
            id: t.id.clone(),
            path: t.path.clone(),
            file: t.subject_type == "FILE",
            line: t.line,
            start_line: t.start_line,
            side: if t.diff_side == "LEFT" { Side::Old } else { Side::New },
            is_resolved: t.is_resolved,
            is_outdated: t.is_outdated,
            can_resolve: if t.is_resolved {
                t.viewer_can_unresolve
            } else {
                t.viewer_can_resolve
            } == Some(true),
            diff_hunk: t
                .comments
                .nodes
                .first()
                .and_then(|c| c.diff_hunk.clone())
                .unwrap_or_default(),
            comments: t
                .comments
                .nodes
                .iter()
                .map(|c| comment(c, Some(CommentPlace::Thread)))
                .collect(),
        })
        .collect();
    // a thread belongs to the review that started it, replies and all
    let mut started: IndexMap<&str, Vec<String>> = IndexMap::new();
    for t in &raw.review_threads.nodes {
        if let Some(review) = t.comments.nodes.first().and_then(|c| c.pull_request_review.as_ref()) {
            started.entry(&review.id).or_default().push(t.id.clone());
        }
    }
    let reviews = raw
        .submitted
        .nodes
        .iter()
        .filter(|r| {
            !js_trim(&r.body).is_empty()
                || matches!(r.state, ReviewState::Approved | ReviewState::ChangesRequested)
                || started.contains_key(r.id.as_str())
        })
        .map(|r| {
            let c = RawComment {
                id: r.id.clone(),
                author: r.author.clone(),
                body: r.body.clone(),
                body_html: r.body_html.clone(),
                created_at: r.submitted_at.clone(),
                url: r.url.clone(),
                state: None,
                diff_hunk: None,
                pull_request_review: None,
                viewer_can_delete: None,
                viewer_can_update: None,
            };
            PrComment {
                review: Some(r.state),
                threads: Some(started.get(r.id.as_str()).cloned().unwrap_or_default()),
                // no kind: a review is never deletable or editable
                ..comment(&c, None)
            }
        });
    // newest activity last: a fresh reply brings its review along
    let activity = |c: &PrComment| -> String {
        c.threads.iter().flatten().fold(c.created_at.clone(), |at, id| {
            let last = threads
                .iter()
                .find(|t| &t.id == id)
                .and_then(|t| t.comments.last())
                .map_or("", |c| c.created_at.as_str());
            if last > at.as_str() { last.to_string() } else { at }
        })
    };
    let mut comments: Vec<PrComment> = raw
        .comments
        .nodes
        .iter()
        .map(|c| comment(c, Some(CommentPlace::Issue)))
        .chain(reviews)
        .collect();
    // stable; plain compare equals localeCompare on ISO-8601
    comments.sort_by_cached_key(activity);
    let repo = &raw.base_repository;
    PullRequest {
        id: raw.id.clone(),
        number: raw.number,
        title: raw.title.clone(),
        body: raw.body.clone(),
        body_md: crate::markdown::github_markdown(&raw.body, &raw.body_html),
        url: raw.url.clone(),
        author: login(&raw.author),
        avatar: avatar(&raw.author),
        state: raw.state,
        is_draft: raw.is_draft,
        mergeable: raw.mergeable,
        // filled in once the base is here to count against
        behind: None,
        reviewers: to_reviewers(&raw),
        checks: to_checks(
            raw.commits
                .nodes
                .first()
                .and_then(|n| n.commit.status_check_rollup.as_ref())
                .map(|r| r.contexts.nodes.as_slice()),
        ),
        issues: raw.closing_issues_references.nodes.clone(),
        base_ref_name: raw.base_ref_name.clone(),
        head_ref_name: raw.head_ref_name.clone(),
        base_ref_oid: raw.base_ref_oid.clone(),
        head_ref_oid: raw.head_ref_oid.clone(),
        comments,
        threads,
        pending_review_id: raw.reviews.nodes.first().map(|r| r.id.clone()),
        mine: raw.viewer_did_author == Some(true),
        merge_state: raw.merge_state_status.unwrap_or(MergeState::Unknown),
        can_edit: raw.viewer_can_update == Some(true),
        can_merge: matches!(repo.viewer_permission.as_deref(), Some("ADMIN" | "MAINTAIN" | "WRITE")),
        can_update_branch: raw.viewer_can_update_branch == Some(true),
        // the way most repos settle on first
        merge_methods: [
            (MergeMethod::Squash, repo.squash_merge_allowed),
            (MergeMethod::Merge, repo.merge_commit_allowed),
            (MergeMethod::Rebase, repo.rebase_merge_allowed),
        ]
        .into_iter()
        .filter(|(_, allowed)| *allowed == Some(true))
        .map(|(m, _)| m)
        .collect(),
        head_owner: raw
            .head_repository_owner
            .as_ref()
            .map(|o| o.login.clone())
            .unwrap_or_default(),
        // GitHub deletes it itself where the repo says so
        branch_to_delete: match repo.delete_branch_on_merge {
            Some(true) => None,
            _ => raw.head_ref.as_ref().map(|r| r.id.clone()),
        },
        viewer_avatar: raw.viewer_avatar.clone().unwrap_or_default(),
        stack: raw.stack.clone(),
    }
}

/// D7-R12: who reviewed, with their latest verdict, then who's asked to and hasn't since.
fn to_reviewers(raw: &RawPullRequest) -> Vec<Reviewer> {
    let requested: Vec<Reviewer> = raw
        .review_requests
        .nodes
        .iter()
        // a reviewer that's gone isn't one
        .filter_map(|n| n.requested_reviewer.as_ref())
        .map(|r| Reviewer {
            name: r.login.clone().or_else(|| r.name.clone()).unwrap_or_default(),
            avatar: r.avatar_url.clone(),
            state: ReviewerState::Requested,
        })
        .collect();
    let reviewed: Vec<Reviewer> = raw
        .latest_reviews
        .nodes
        .iter()
        .filter_map(|r| Some((r.author.as_ref()?, r.state)))
        // asked again, they owe a new review
        .filter(|(a, _)| !requested.iter().any(|q| q.name == a.login))
        .map(|(a, state)| Reviewer {
            name: a.login.clone(),
            avatar: a.avatar_url.clone(),
            state: match state {
                ReviewState::Approved => ReviewerState::Approved,
                ReviewState::ChangesRequested => ReviewerState::ChangesRequested,
                ReviewState::Commented => ReviewerState::Commented,
                ReviewState::Dismissed => ReviewerState::Dismissed,
            },
        })
        .collect();
    [reviewed, requested].concat()
}

/// D7-R13.
pub fn to_checks(contexts: Option<&[RawCheck]>) -> Option<Checks> {
    let contexts = contexts.filter(|c| !c.is_empty())?;
    let mut checks = Checks {
        failing: 0,
        running: 0,
        passed: 0,
        skipped: 0,
        runs: Vec::new(),
    };
    for c in latest_runs(contexts) {
        // a check run says how it ended once it's done, a commit status has a state
        let state = match &c.state {
            Some(s) => Some(s.as_str()),
            None if c.status.as_deref() == Some("COMPLETED") => c.conclusion.as_deref(),
            None => Some("PENDING"),
        };
        let (outcome, count) = match state {
            Some("SUCCESS") => (CheckOutcome::Passed, &mut checks.passed),
            Some("SKIPPED" | "NEUTRAL") => (CheckOutcome::Skipped, &mut checks.skipped),
            Some("PENDING" | "EXPECTED") => (CheckOutcome::Running, &mut checks.running),
            _ => (CheckOutcome::Failing, &mut checks.failing),
        };
        *count += 1;
        let seconds = match (c.started_at.as_deref(), c.completed_at.as_deref()) {
            (Some(start), Some(end)) => iso_ms(end).zip(iso_ms(start)).map(|(e, s)| (e - s) as f64 / 1000.0),
            _ => None,
        };
        checks.runs.push(Check {
            name: c.name.clone().or_else(|| c.context.clone()).unwrap_or_default(),
            workflow: c
                .check_suite
                .as_ref()
                .and_then(|s| s.workflow_run.as_ref())
                .map(|w| w.workflow.name.clone())
                .unwrap_or_default(),
            outcome,
            url: c
                .details_url
                .clone()
                .or_else(|| c.target_url.clone())
                .unwrap_or_default(),
            seconds,
        });
    }
    // failing first, otherwise as GitHub lists them (a stable sort; the enum is in that order)
    checks.runs.sort_by_key(|r| r.outcome as u8);
    Some(checks)
}

/// Each check once, its latest run: by (workflow, name) for a check run, by `context` for a commit status. A
/// re-run workflow leaves its earlier runs in the rollup. The newest `startedAt` wins, one not started yet
/// (queued, pending) newest of all; on a tie the later listed. In the order of the runs kept.
// deviation (refs-svg): upstream's toChecks listed every run
fn latest_runs(contexts: &[RawCheck]) -> Vec<&RawCheck> {
    let key = |c: &RawCheck| match (&c.name, &c.context) {
        (None, Some(context)) => (None, context.clone()),
        _ => {
            let workflow = c
                .check_suite
                .as_ref()
                .and_then(|s| s.workflow_run.as_ref())
                .map(|w| w.workflow.name.clone());
            (Some(workflow.unwrap_or_default()), c.name.clone().unwrap_or_default())
        }
    };
    let started = |c: &RawCheck| c.started_at.as_deref().map_or(Some(i64::MAX), iso_ms);
    let mut kept: Vec<&RawCheck> = Vec::new();
    for c in contexts {
        match kept.iter().position(|k| key(k) == key(c)) {
            Some(i) if started(c) >= started(kept[i]) => {
                kept.remove(i);
                kept.push(c);
            }
            Some(_) => {}
            None => kept.push(c),
        }
    }
    kept
}

/// `Date.parse` of GitHub's `YYYY-MM-DDTHH:MM:SS[.fff]Z`, in ms since the epoch.
/// ponytail: UTC `Z` only, which is all GitHub sends; any other shape is None (JS's NaN, null in JSON).
fn iso_ms(s: &str) -> Option<i64> {
    let (date, time) = s.strip_suffix('Z')?.split_once('T')?;
    let num = |p: &str| p.parse::<i64>().ok();
    let mut d = date.splitn(3, '-').map(num);
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (hms, frac) = time.split_once('.').unwrap_or((time, "0"));
    let mut t = hms.splitn(3, ':').map(num);
    let (h, min, sec) = (t.next()??, t.next()??, t.next()??);
    let ms = num(format!("{frac:0<3}").get(..3)?)?;
    // days from civil (H. Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(((days * 24 + h) * 60 + min) * 60_000 + sec * 1000 + ms)
}

#[cfg(test)]
mod tests;
