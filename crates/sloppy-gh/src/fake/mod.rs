//! owner: D7-WP0 (skeleton; INT after W1) — 04 §4 backend fakes
//! The real API's names and signatures with no IO and no processes: the PR is `tests/fixtures/pr.json`, every
//! write succeeds after a short sleep, and GitHub markdown passes through unsanitised.
//! `images` is `sloppy_gh::images`'s fake.

pub mod images;

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use futures::FutureExt;
use sloppy_core::Result;
use sloppy_core::cache::Revalidated;
use sloppy_core::types::{
    CommentPlace, DiffFile, Hunk, Layout, LineSpan, MergeOptions, MyReview, PrChange, PrState, PrSummary, PullRequest,
    ReviewDecision, ReviewThread, Side, Stack, StackLayer, Suggestion, VerdictEvent,
};

use crate::commands::Added;
use crate::comment::About;
use crate::marks::Placed;
// INT (07 §6.2): the pure fns are always the real ones
#[cfg(test)]
use crate::cli::check_pr_number;
use crate::read::to_pull_request;
use crate::read::{PrRead, RawPullRequest};

/// `data.repository.pullRequest` of the fixture, with a viewer avatar.
pub static RAW: LazyLock<RawPullRequest> = LazyLock::new(|| {
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/pr.json")).expect("pr.json is JSON");
    let pr = json
        .pointer_mut("/data/repository/pullRequest")
        .expect("pr.json has a pullRequest")
        .take();
    let mut raw: RawPullRequest = serde_json::from_value(pr).expect("pr.json is a RawPullRequest");
    raw.viewer_avatar = Some("https://avatars.githubusercontent.com/u/teemingc?s=40".into());
    raw
});

/// The fixture's gh stack, `middle` its second layer of three: under it one that's merged and no longer listed,
/// over it the list's draft.
fn stack(middle: u64, head: &str) -> Stack {
    let layer = |number: u64, head: &str, state, is_draft| StackLayer {
        number,
        head_ref_name: head.into(),
        state,
        is_draft,
    };
    Stack {
        number: 4,
        base_ref_name: "main".into(),
        layers: vec![
            // the fixture PR's own base: the layer under it
            layer(17052, &RAW.base_ref_name, PrState::Merged, false),
            layer(middle, head, PrState::Open, false),
            layer(17080, "bump-vite", PrState::Open, true),
        ],
    }
}

/// What a gh round trip would cost, so busy states show.
const LATENCY: Duration = Duration::from_millis(200);

// ---- reads ----

pub async fn checkout_pull_request(cwd: &Path, number: u64) -> Result<()> {
    Ok(())
}

/// Any number gives the fixture PR, renumbered.
pub async fn load_pull_request(root: &str, number: u64) -> Result<PullRequest> {
    tokio::time::sleep(LATENCY).await;
    Ok(pull_request(number))
}

/// The fixture PR as `load_pull_request` gives it, at once (the playground's stories).
pub fn pull_request(number: u64) -> PullRequest {
    let mut pr = to_pull_request(RAW.clone());
    pr.number = number;
    pr.stack = Some(stack(number, &pr.head_ref_name));
    // the first thread on a line of the fixture diff (`src/cart.ts`), so the diff has a review mark to open the
    // card from, and its first comment long enough to clamp: the stills (scripts/snap.sh) show what real ones do
    if let Some(t) = pr.threads.first_mut() {
        t.path = "src/cart.ts".into();
        t.line = Some(10);
        t.start_line = None;
        if let Some(c) = t.comments.first_mut() {
            let more = "\n\nEach route's config is read when the adapter builds, so a redirect written for one \
                        function has to be checked against every other route that could match the same path."
                .repeat(24);
            c.body += &more;
            c.body_md += &more;
        }
    }
    pr
}

pub async fn read_pull_request(root: &str, number: u64) -> Result<PrRead> {
    let mut pr = load_pull_request(root, number).await?;
    pr.behind = Some(2);
    let (from, to) = (pr.base_ref_oid[..12].to_string(), pr.head_ref_oid[..12].to_string());
    Ok(PrRead { pr, from, to })
}

pub async fn list_pull_requests(root: &str) -> Option<Vec<PrSummary>> {
    Some(SUMMARIES.clone())
}

pub fn recent_pull_requests(root: &str, force: bool) -> Revalidated<Option<Vec<PrSummary>>> {
    Revalidated {
        now: futures::future::ready(Ok(Some(SUMMARIES.clone()))).boxed().shared(),
        fresh: None,
    }
}

static SUMMARIES: LazyLock<Vec<PrSummary>> = LazyLock::new(|| {
    let pr = |number: u64, title: &str, author: &str, head: &str, is_draft: bool| PrSummary {
        number,
        title: title.into(),
        author: author.into(),
        head_ref_name: head.into(),
        base_ref_name: "main".into(),
        is_draft,
        updated_at: "2026-09-10T10:00:00Z".into(),
        review_decision: None,
        mine: author == "teemingc",
        requested: false,
        reviewed: None,
        stack: None,
    };
    vec![
        PrSummary {
            review_decision: Some(ReviewDecision::ChangesRequested),
            requested: true,
            reviewed: Some(MyReview::ChangesRequested),
            stack: Some(stack(17066, &RAW.head_ref_name)),
            ..pr(17066, &RAW.title, "teemingc", &RAW.head_ref_name, false)
        },
        pr(
            17071,
            "fix: keep scroll position on reload",
            "benmccann",
            "scroll-restore",
            false,
        ),
        PrSummary {
            base_ref_name: RAW.head_ref_name.clone(),
            stack: Some(stack(17066, &RAW.head_ref_name)),
            ..pr(17080, "chore: bump vite", "teemingc", "bump-vite", true)
        },
    ]
});

// ---- commands: each succeeds after LATENCY ----

pub async fn get_pull_requests(repo: &Path) -> Option<Vec<PrSummary>> {
    Some(SUMMARIES.clone())
}

pub async fn comment_on_review(
    repo: &Path,
    number: u64,
    pr: &str,
    commit: &str,
    suggestion: Suggestion,
    post: bool,
) -> Result<Added> {
    tokio::time::sleep(LATENCY).await;
    Ok(Added::Added)
}

pub async fn remove_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn update_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace, body: &str) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn add_comment(repo: &Path, number: u64, pr: &str, body: &str) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn set_resolved(repo: &Path, number: u64, thread: &str, resolved: bool) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn finish_review(repo: &Path, number: u64, pr: &str, event: VerdictEvent, body: &str) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn change_pr(repo: &Path, number: u64, pr: &str, change: PrChange) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn update_pr_branch(repo: &Path, number: u64, pr: &str, head: &str) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

pub async fn merge_pr(repo: &Path, number: u64, pr: &str, options: MergeOptions) -> Result<()> {
    tokio::time::sleep(LATENCY).await;
    Ok(())
}

// ---- pure helpers ----

/// Whole-file comments only.
pub fn comment_on(files: &[DiffFile], about: &About, body: &str) -> Option<Suggestion> {
    let path = about.path.clone().filter(|_| about.span.is_none())?;
    Some(Suggestion::Review {
        path,
        side: Side::New,
        line: None,
        start_line: None,
        body: body.to_string(),
    })
}

pub fn suggestion_for(files: &[DiffFile], span: &LineSpan) -> Option<String> {
    None
}

/// The real placement: it's pure, and the fixture's first thread sits on a line of the fixture diff.
pub fn place_threads(file: &DiffFile, hunks: &[Hunk], threads: &[ReviewThread], layout: Layout) -> Placed {
    crate::marks::place_threads(file, hunks, threads, layout)
}

pub fn where_(t: &ReviewThread) -> String {
    let name = t.path.rsplit('/').next().unwrap_or_default();
    match t.line.filter(|_| !t.file) {
        Some(line) => format!("{name}:{line}"),
        None => name.to_string(),
    }
}

// ---- pr_context (D5's, here for the crate cycle) ----

pub async fn pr_context_of(root: &str, number: u64) -> String {
    match load_pull_request(root, number).await {
        Ok(pr) => crate::pr_context::pr_context(&pr),
        Err(_) => format!("The change is GitHub pull request #{number}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_maps() {
        let pr = to_pull_request(RAW.clone());
        assert_eq!(pr.number, 17066);
        assert_eq!(pr.threads.len(), 2);
        // the real D7-R11 mapping (review filter) and sanitiser, as in d7_wp1_reads
        assert_eq!(pr.comments.len(), 5);
        assert_eq!(
            pr.checks.as_ref().map(|c| (c.failing, c.running, c.passed, c.skipped)),
            Some((1, 1, 2, 1))
        );
        assert_eq!(where_(&pr.threads[0]), "index.js:281");
        assert_eq!(where_(&pr.threads[1]), "80-adapter-netlify.md");
        assert!(check_pr_number("17066").is_ok() && check_pr_number("017").is_err());
    }
}
