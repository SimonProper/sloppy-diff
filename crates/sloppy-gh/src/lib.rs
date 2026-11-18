//! owner: P0 (frozen wiring; D7-WP0 adds the API switch in W1, INT after) — 70 §2
//! GitHub PR review via gh + GraphQL, GitHub markdown sanitising; also `pr_context*` / `untrusted` / `cut`
//! (D5-owned, crate-cycle break, 04 §10 G1).
//! Types and pure fns are always exported; the API calls `fake` while fixtures are on (04 §2.5, gaps/INT-fixtures.md).

mod cli;
mod commands;
mod comment;
mod list;
mod markdown;
mod marks;
mod pr_context;
mod read;
#[path = "images.rs"]
mod real_images;
mod stack;
mod write;

pub mod fake;

use std::path::Path;

use sloppy_core::Result;
use sloppy_core::cache::Revalidated;
use sloppy_core::types::{
    DiffFile, Hunk, Layout, LineSpan, MergeOptions, PrChange, PrSummary, PullRequest, ReviewThread, Suggestion,
    VerdictEvent,
};

/// `sloppy_gh::images::{from_github, fetch_image}`
pub mod images {
    use sloppy_core::Result;

    sloppy_core::io_fns! { crate::real_images, crate::fake::images;
        pub fn from_github(src: &str) -> bool;
        pub async fn fetch_image(url: &str) -> Result<Vec<u8>>;
    }
}

pub use crate::commands::Added;
pub use crate::comment::About;
pub use crate::list::{RawSummary, RawSummaryRequest, RawSummaryReview};
pub use crate::marks::{Placed, ReviewMark};
pub use crate::read::{
    PrRead, RawAuthor, RawBaseRepository, RawCheck, RawCheckSuite, RawComment, RawCommit, RawCommitNode, RawId,
    RawLatestReview, RawLogin, RawNodes, RawPullRequest, RawRequested, RawReview, RawReviewRequest, RawRollup,
    RawThread, RawWorkflow, RawWorkflowRun,
};
pub use sloppy_core::types::CommentPlace;

// pure (INT, 07 §6.2): real under fixtures too
pub use crate::{
    cli::check_pr_number,
    list::to_pr_summary,
    markdown::github_markdown,
    pr_context::{cut, pr_context, untrusted},
    read::{to_checks, to_pull_request},
};

sloppy_core::io_fns! { commands, fake;
    pub async fn add_comment(repo: &Path, number: u64, pr: &str, body: &str) -> Result<()>;
    pub async fn change_pr(repo: &Path, number: u64, pr: &str, change: PrChange) -> Result<()>;
    pub async fn comment_on_review(repo: &Path, number: u64, pr: &str, commit: &str, suggestion: Suggestion, post: bool)
        -> Result<Added>;
    pub async fn finish_review(repo: &Path, number: u64, pr: &str, event: VerdictEvent, body: &str) -> Result<()>;
    pub async fn get_pull_requests(repo: &Path) -> Option<Vec<PrSummary>>;
    pub async fn merge_pr(repo: &Path, number: u64, pr: &str, options: MergeOptions) -> Result<()>;
    pub async fn remove_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace) -> Result<()>;
    pub async fn set_resolved(repo: &Path, number: u64, thread: &str, resolved: bool) -> Result<()>;
    pub async fn update_comment(repo: &Path, number: u64, id: &str, kind: CommentPlace, body: &str) -> Result<()>;
    pub async fn update_pr_branch(repo: &Path, number: u64, pr: &str, head: &str) -> Result<()>;
}

// pure, but faked since D7-WP0; kept switched so fixtures behave as before
sloppy_core::io_fns! { comment, fake;
    pub fn comment_on(files: &[DiffFile], about: &About, body: &str) -> Option<Suggestion>;
    pub fn suggestion_for(files: &[DiffFile], span: &LineSpan) -> Option<String>;
}

sloppy_core::io_fns! { list, fake;
    pub async fn list_pull_requests(root: &str) -> Option<Vec<PrSummary>>;
    pub fn recent_pull_requests(root: &str, force: bool) -> Revalidated<Option<Vec<PrSummary>>>;
}

sloppy_core::io_fns! { marks, fake;
    pub fn place_threads(file: &DiffFile, hunks: &[Hunk], threads: &[ReviewThread], layout: Layout) -> Placed;
    pub fn where_(t: &ReviewThread) -> String;
}

sloppy_core::io_fns! { pr_context, fake;
    pub async fn pr_context_of(root: &str, number: u64) -> String;
}

sloppy_core::io_fns! { read, fake;
    pub async fn checkout_pull_request(cwd: &Path, number: u64) -> Result<()>;
    pub async fn load_pull_request(root: &str, number: u64) -> Result<PullRequest>;
    pub async fn read_pull_request(root: &str, number: u64) -> Result<PrRead>;
}
