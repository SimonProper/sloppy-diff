//! owner: D4-WP4 — 40 §3: get_branch, get_range, generate_guide, follow_guide, cancel_guide, delete_saved_guide
//! Every underlying error becomes `Error::BadRequest(error_message(e))` (40 §6.9).

use futures::stream::Stream;
use sloppy_core::types::{BranchInfo, Commit};
use sloppy_core::{Error, Result, error_message};
use sloppy_git::{commits_in_range, default_branch, describe_branch, repo_root, resolve_commit, resolve_start};
use tokio_util::sync::CancellationToken;

use super::store::{delete_guide, load_guide};
use super::{GuideProgress, apply_guide_event, cancel_job, get_job, start_guide, start_progress};
use crate::jobs::watch_job;
use crate::provider::get_agent_provider;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchStatus {
    Ready(BranchInfo),
    NoUnpushedCommits { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeInfo {
    pub start: String,
    pub stop: String,
    pub commits: Vec<Commit>,
    pub has_guide: bool,
    pub running: bool,
}

/// The repo root plus the resolved range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideRange {
    pub repo: String,
    pub start: String,
    pub stop: String,
}

/// Old `badRequestOnError`: whatever goes wrong is the request's fault; 400s and 404s pass through.
fn bad_request<T>(r: Result<T>) -> Result<T> {
    r.map_err(|e| match e {
        Error::BadRequest(_) | Error::NotFound(_) => e,
        e => Error::BadRequest(error_message(&e)),
    })
}

/// The root and the resolved start and stop.
async fn resolve(repo: &str, start: &str, stop: &str) -> Result<(String, String, String)> {
    let root = repo_root(repo).await?;
    let (s, t) = futures::try_join!(resolve_start(&root, start), resolve_commit(&root, stop))?;
    Ok((root, s, t))
}

/// D4-R50.
pub async fn get_branch(repo: &str, branch: &str) -> Result<BranchStatus> {
    bad_request(
        async {
            let root = repo_root(repo).await?;
            match describe_branch(&root, branch, default_branch(&root).await.as_deref()).await {
                Ok(info) => Ok(BranchStatus::Ready(info)),
                Err(Error::NoUnpushedCommits(_)) => Ok(BranchStatus::NoUnpushedCommits { name: branch.into() }),
                Err(e) => Err(e),
            }
        }
        .await,
    )
}

/// D4-R51.
pub async fn get_range(repo: &str, start: &str, stop: &str) -> Result<RangeInfo> {
    bad_request(
        async {
            let (root, s, t) = resolve(repo, start, stop).await?;
            let (commits, guide) = futures::try_join!(commits_in_range(&root, &s, &t), async {
                Ok(load_guide(&root, &s, &t).await)
            })?;
            let running = get_job(&root, &s, &t).is_some_and(|j| !j.finished());
            Ok(RangeInfo {
                start: s,
                stop: t,
                commits,
                has_guide: guide.is_some(),
                running,
            })
        }
        .await,
    )
}

/// Reads the provider with `get_agent_provider()`; returns without waiting for the job (D4-R52).
pub async fn generate_guide(
    repo: &str,
    start: &str,
    stop: &str,
    pr: Option<u64>,
    previous: Option<(String, String)>,
) -> Result<GuideRange> {
    bad_request(
        async {
            let (root, s, t) = resolve(repo, start, stop).await?;
            start_guide(&root, &s, &t, pr, previous, get_agent_provider()?);
            Ok(GuideRange {
                repo: root,
                start: s,
                stop: t,
            })
        }
        .await,
    )
}

/// `repo` is the root; no job → `NotFound("No guide is being generated for this range")` (D4-R53).
pub fn follow_guide(
    repo: &str,
    start: &str,
    stop: &str,
    cancel: CancellationToken,
) -> Result<impl Stream<Item = GuideProgress> + Send + 'static + use<>> {
    let job =
        get_job(repo, start, stop).ok_or_else(|| Error::not_found("No guide is being generated for this range"))?;
    Ok(watch_job(job, apply_guide_event, start_progress(), cancel))
}

/// D4-R54.
pub fn cancel_guide(repo: &str, start: &str, stop: &str) {
    cancel_job(repo, start, stop);
}

/// D4-R54: against the repo the guide was saved for, which may no longer exist.
pub async fn delete_saved_guide(repo: &str, start: &str, stop: &str) -> Result<()> {
    bad_request(delete_guide(repo, start, stop).await)
}
