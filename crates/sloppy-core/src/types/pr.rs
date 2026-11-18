//! owner: C-WP4 — 02 §3.5 (behaviour D7)

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::chats::Side;
use crate::Error;
use crate::serde_util::js_opt_f64;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrIssue {
    pub number: u64,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub id: String,
    pub number: u64,
    pub title: String,
    /// raw Markdown as written
    pub body: String,
    /// sanitised Markdown = github_markdown(body, bodyHTML); what the UI renders ("" = nothing said)
    pub body_md: String,
    pub url: String,
    pub author: String,
    pub avatar: String,
    pub state: PrState,
    pub is_draft: bool,
    pub mergeable: Mergeable,
    pub behind: Option<u32>,
    pub reviewers: Vec<Reviewer>,
    pub checks: Option<Checks>,
    pub issues: Vec<PrIssue>,
    pub base_ref_name: String,
    pub head_ref_name: String,
    pub base_ref_oid: String,
    pub head_ref_oid: String,
    pub comments: Vec<PrComment>,
    pub threads: Vec<ReviewThread>,
    pub pending_review_id: Option<String>,
    pub mine: bool,
    pub merge_state: MergeState,
    pub can_edit: bool,
    pub can_merge: bool,
    pub can_update_branch: bool,
    pub merge_methods: Vec<MergeMethod>,
    pub head_owner: String,
    pub branch_to_delete: Option<String>,
    pub viewer_avatar: String,
    /// the gh stack it's a layer of
    #[serde(default)]
    pub stack: Option<Stack>,
}

/// A gh stack (GitHub's stacked pull requests): a chain of PRs, each based on the one below.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stack {
    /// the stack's own number in the repo, not a PR's
    pub number: u64,
    /// the branch the whole stack lands on
    pub base_ref_name: String,
    /// bottom (merges first) to top
    pub layers: Vec<StackLayer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackLayer {
    pub number: u64,
    pub head_ref_name: String,
    pub state: PrState,
    pub is_draft: bool,
}

impl Stack {
    /// 1 for the bottom layer.
    pub fn position(&self, pr: u64) -> Option<usize> {
        self.layers.iter().position(|l| l.number == pr).map(|i| i + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PrState {
    Open,
    Closed,
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Mergeable {
    Mergeable,
    Conflicting,
    Unknown,
}

/// removeComment/updateComment `kind`; FromStr error "Invalid comment".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommentPlace {
    Issue,
    Thread,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrComment {
    pub id: String,
    pub author: String,
    pub avatar: String,
    /// raw Markdown
    pub body: String,
    pub created_at: String,
    pub url: String,
    pub pending: bool,
    /// sanitised Markdown = github_markdown(body, bodyHTML)
    pub body_md: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threads: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletable: Option<CommentPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub editable: Option<CommentPlace>,
}

/// FromStr error "Invalid merge method".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MergeState {
    Clean,
    HasHooks,
    Unstable,
    Behind,
    Blocked,
    Dirty,
    Draft,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewerState {
    Approved,
    ChangesRequested,
    Commented,
    Dismissed,
    Requested,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reviewer {
    pub name: String,
    pub avatar: String,
    pub state: ReviewerState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub failing: u32,
    pub running: u32,
    pub passed: u32,
    pub skipped: u32,
    /// failing first
    pub runs: Vec<Check>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckOutcome {
    Failing,
    Running,
    Passed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    pub workflow: String,
    pub outcome: CheckOutcome,
    pub url: String,
    #[serde(serialize_with = "js_opt_f64")]
    pub seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewThread {
    pub id: String,
    pub path: String,
    pub file: bool,
    pub line: Option<u32>,
    pub start_line: Option<u32>,
    pub side: Side,
    pub is_resolved: bool,
    pub is_outdated: bool,
    pub can_resolve: bool,
    pub diff_hunk: String,
    pub comments: Vec<PrComment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrView {
    #[default]
    All,
    Review,
    Mine,
}

pub const PR_VIEWS: [PrView; 3] = [PrView::All, PrView::Review, PrView::Mine];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MyReview {
    Approved,
    ChangesRequested,
    Commented,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrSummary {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub is_draft: bool,
    pub updated_at: String,
    pub review_decision: Option<ReviewDecision>,
    pub mine: bool,
    pub requested: bool,
    pub reviewed: Option<MyReview>,
    #[serde(default)]
    pub stack: Option<Stack>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOptions {
    pub method: MergeMethod,
    /// full 40-hex head the page showed
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// ref node id
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_branch: Option<String>,
}

/// FromStr error "Invalid review".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerdictEvent {
    Comment,
    Approve,
    RequestChanges,
}

pub const VERDICT_EVENTS: [VerdictEvent; 3] = [
    VerdictEvent::Comment,
    VerdictEvent::Approve,
    VerdictEvent::RequestChanges,
];

/// FromStr error "Invalid change".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrChange {
    Close,
    Reopen,
    Ready,
    Draft,
}

/// TS Replying = {pending, send(thread, body, post)}: data in Rust (D7 note 2).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replying {
    pub pending: bool,
    pub target: ReviewTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewTarget {
    pub repo: String,
    pub number: u64,
    /// node id
    pub pr: String,
    pub commit: String,
    pub avatar: String,
}

// D7-R37: exactly the wire strings; anything else is Error::BadRequest.

/// Parses `s` as the serde wire name of a unit variant, else `Error::BadRequest(msg)`.
pub(crate) fn from_wire<T: serde::de::DeserializeOwned>(s: &str, msg: &str) -> Result<T, Error> {
    use serde::de::IntoDeserializer;
    T::deserialize(s.into_deserializer()).map_err(|_: serde::de::value::Error| Error::bad(msg))
}

impl FromStr for VerdictEvent {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        from_wire(s, "Invalid review")
    }
}

impl FromStr for PrChange {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        from_wire(s, "Invalid change")
    }
}

impl FromStr for MergeMethod {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        from_wire(s, "Invalid merge method")
    }
}

impl FromStr for CommentPlace {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        from_wire(s, "Invalid comment")
    }
}
