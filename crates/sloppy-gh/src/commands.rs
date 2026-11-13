//! owner: D7-WP3 — 70 §6.5 R37–R41: get_pull_requests + the 9 commands
//! Every command takes `repo` (any worktree path) and `number` (the PR on screen), wrapped by `write()` (D7-R40).

use std::path::Path;

use sloppy_core::Result;
use sloppy_core::cache::forget_pr;
use sloppy_core::types::{CommentPlace, MergeOptions, PrChange, PrSummary, Suggestion, VerdictEvent};
use sloppy_git::{main_checkout, repo_root};

use crate::write;

/// D7-R41: what `comment_on_review` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    Added,
    /// the same comment is in the pending review already
    Already,
}

/// D7-R40: `run` in the repo's root; after a success the PR is read afresh and the list is stale.
async fn write<T>(repo: &Path, number: u64, run: impl AsyncFnOnce(&str) -> Result<T>) -> Result<T> {
    let root = repo_root(&repo.to_string_lossy()).await?;
    let result = run(&root).await;
    if result.is_ok() {
        let main = main_checkout(&root).await.unwrap_or_else(|_| root.clone());
        forget_pr(&root, number, &main);
    }
    result
}

/// D7-R23: `recent_pull_requests(main_checkout(repo_root(repo)), false).now`, errors → None.
pub async fn get_pull_requests(repo: &Path) -> Option<Vec<PrSummary>> {
    let root = repo_root(&repo.to_string_lossy()).await.ok()?;
    let main = main_checkout(&root).await.ok()?;
    crate::list::recent_pull_requests(&main, false).now.await.ok().flatten()
}

pub async fn comment_on_review(
    repo: &Path,
    number: u64,
    pr: &str,
    commit: &str,
    suggestion: Suggestion,
    post: bool,
) -> Result<Added> {
    write(repo, number, async |root| {
        write::add_review_comment(root, pr, commit, &suggestion, post).await
    })
    .await
}

pub async fn remove_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace) -> Result<()> {
    write(repo, number, async |root| write::delete_comment(root, id, kind).await).await
}

pub async fn update_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace, body: &str) -> Result<()> {
    write(repo, number, async |root| {
        write::edit_comment(root, id, kind, body).await
    })
    .await
}

pub async fn add_comment(repo: &Path, number: u64, pr: &str, body: &str) -> Result<()> {
    write(repo, number, async |root| write::add_pr_comment(root, pr, body).await).await
}

pub async fn set_resolved(repo: &Path, number: u64, thread: &str, resolved: bool) -> Result<()> {
    write(repo, number, async |root| {
        write::resolve_thread(root, thread, resolved).await
    })
    .await
}

pub async fn finish_review(repo: &Path, number: u64, pr: &str, event: VerdictEvent, body: &str) -> Result<()> {
    write(repo, number, async |root| {
        write::submit_review(root, pr, event, body).await
    })
    .await
}

pub async fn change_pr(repo: &Path, number: u64, pr: &str, change: PrChange) -> Result<()> {
    write(repo, number, async |root| {
        write::change_pull_request(root, pr, change).await
    })
    .await
}

pub async fn update_pr_branch(repo: &Path, number: u64, pr: &str, head: &str) -> Result<()> {
    write(repo, number, async |root| write::update_branch(root, pr, head).await).await
}

pub async fn merge_pr(repo: &Path, number: u64, pr: &str, options: MergeOptions) -> Result<()> {
    write(repo, number, async |root| {
        write::merge_pull_request(root, pr, &options).await
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures::FutureExt;
    use serde_json::json;
    use sloppy_core::cache::{pr_key, revalidate_pr};
    use sloppy_git::testing::TestRepo;

    use super::*;
    use crate::cli::stub;

    /// Counts how often `key` is computed.
    async fn computes(key: &str, count: &Arc<AtomicUsize>) {
        let c = count.clone();
        let read = revalidate_pr(
            key.to_string(),
            move || {
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    Ok(1)
                }
                .boxed()
            },
            false,
        );
        read.now.await.unwrap();
    }

    #[tokio::test]
    async fn a_write_forgets_the_pr_only_when_it_worked() {
        let repo = TestRepo::new("gh-write");
        repo.git(&["init", "-q"]);
        let root = repo.root().to_string();
        let fail = Arc::new(AtomicUsize::new(1));
        let f = fail.clone();
        stub::set(&root, move |_| {
            if f.load(Ordering::SeqCst) == 1 {
                return Err(sloppy_core::Error::msg("boom"));
            }
            Ok(json!({"data": {}}).to_string())
        });
        let (count, key) = (Arc::new(AtomicUsize::new(0)), pr_key(&root, 7));
        computes(&key, &count).await;
        computes(&key, &count).await;
        assert_eq!(count.load(Ordering::SeqCst), 1);

        let e = set_resolved(Path::new(&root), 7, "PRRT_1", true).await.unwrap_err();
        assert_eq!(e.to_string(), "boom");
        computes(&key, &count).await;
        assert_eq!(count.load(Ordering::SeqCst), 1);

        fail.store(0, Ordering::SeqCst);
        set_resolved(Path::new(&root), 7, "PRRT_1", true).await.unwrap();
        computes(&key, &count).await;
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn get_pull_requests_is_none_off_a_repo() {
        let dir = std::env::temp_dir().join("sloppy-gh-no-repo-never-created");
        assert_eq!(get_pull_requests(&dir).await, None);
    }
}
