//! owner: D1-WP0 (INT after W1) — 04 §4 backend fakes: load_page → Page, Diff, Fresh; no IO, no processes.
//! Built on the git/diff fakes, which the same fixture switch turns on.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::StreamExt;
use sloppy_core::types::{DiffMode, DiffPayload, PageData, ResolvedRange, Scope, Selection};
use sloppy_core::{Live, Result};

use crate::nav::{DiffRequest, PageLoadEvent};

static FILES_VERSION: AtomicU64 = AtomicU64::new(1);

pub fn load_page(req: DiffRequest) -> Live<PageLoadEvent> {
    async_stream::try_stream! {
        let repo = req.repo.clone();
        yield PageLoadEvent::Page(PageData {
            repo: repo.clone(),
            mode: req.mode,
            inputs: req.inputs.clone(),
            change_mode: req.change_mode,
            guides: sloppy_ai::list_guides().await,
            main: Some(repo.clone()),
            branch: sloppy_git::current_branch(&repo).await,
            default_base: sloppy_git::default_branch(&repo).await,
            branches: sloppy_git::list_branches(&repo).await.unwrap_or_default(),
            commits: sloppy_git::list_commits(&repo, "change", 200).await.unwrap_or_default(),
        });
        tokio::time::sleep(Duration::from_millis(120)).await;
        // the PR list (D1-R38): the fixture's summaries, no diff
        if req.mode == DiffMode::Pr && req.inputs.pr.is_empty() {
            let prs = sloppy_gh::list_pull_requests(&repo).await;
            let payload = DiffPayload { prs, ..DiffPayload::no_diff(None) };
            yield PageLoadEvent::Diff(payload.clone());
            yield PageLoadEvent::Fresh(payload);
            return;
        }
        // a PR (D1-R37): sloppy-gh's fixture PR (`tests/fixtures/pr.json`) under the asked number, over the fixture diff
        let pr = match req.mode {
            DiffMode::Pr => Some(sloppy_gh::read_pull_request(&repo, sloppy_gh::check_pr_number(&req.inputs.pr)?).await?.pr),
            _ => None,
        };
        let from = sloppy_git::resolve_commit(&repo, "main").await?;
        let to = sloppy_git::resolve_commit(&repo, "change").await?;
        let mut files = sloppy_diff::parse_diff(&sloppy_git::read_diff(&repo, &from, &to).await?);
        let changes = sloppy_diff::annotate_changes(&mut files, req.change_mode);
        // sloppy-ai's canned guide (`fake/guide.json`) for this range, as the real loader's `guide_for`
        let guide = sloppy_ai::load_guide(&repo, &from, &to).await.map(|g| sloppy_ai::prepare_guide(g, &files));
        // refs-svg: the chat fixture's thread, its refs and drawing over this diff
        let threads = sloppy_chat::prepare_threads(sloppy_chat::load_threads(&repo, &Scope::worktree()).await, &files);
        let payload = DiffPayload {
            selection: Some(Selection {
                from: from.clone(),
                to: to.clone(),
                range: Some(ResolvedRange { from, to }),
                branch: None,
                commit: None,
                on: None,
                pr,
            }),
            lane: None,
            files: Arc::new(files),
            files_version: FILES_VERSION.fetch_add(1, Ordering::Relaxed),
            changes: Some(changes),
            guide,
            scope: Some(Scope::worktree()),
            threads,
            prs: None,
            error: None,
            timing: String::new(),
        };
        yield PageLoadEvent::Diff(payload.clone());
        tokio::time::sleep(Duration::from_millis(120)).await;
        yield PageLoadEvent::Fresh(payload);
    }
    .boxed()
}

pub async fn repo_version(root: &str) -> Result<String> {
    Ok("0".into())
}
