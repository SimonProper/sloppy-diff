//! owner: D7-WP1 — 70 §6.3: list_pull_requests, recent_pull_requests

use futures::FutureExt;
use futures::future::try_join;
use serde::Deserialize;
use sloppy_core::cache::{Revalidated, prs_key, recent_read, revalidate_pr};
use sloppy_core::types::{MyReview, PrSummary, ReviewDecision};

use crate::cli::{gh, viewer};
use crate::read::RawLogin;

/// `gh pr list --json …` (70 §5.1). Unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSummary {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub author: Option<RawLogin>,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub is_draft: bool,
    pub updated_at: String,
    /// "" when none
    #[serde(default)]
    pub review_decision: String,
    #[serde(default)]
    pub review_requests: Vec<RawSummaryRequest>,
    #[serde(default)]
    pub latest_reviews: Vec<RawSummaryReview>,
}

/// A team has a slug/name instead of a login; those are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawSummaryRequest {
    #[serde(default)]
    pub login: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RawSummaryReview {
    #[serde(default)]
    pub author: Option<RawLogin>,
    pub state: String,
}

const FIELDS: &str =
    "number,title,author,headRefName,baseRefName,isDraft,updatedAt,reviewDecision,reviewRequests,latestReviews";

/// D7-R20: open PRs, first 100; any error → None (gh missing, not signed in, not on GitHub, bad JSON).
pub async fn list_pull_requests(root: &str) -> Option<Vec<PrSummary>> {
    let (listed, stacks) = futures::join!(
        try_join(
            gh(root, &["pr", "list", "--limit", "100", "--json", FIELDS], None),
            viewer(root),
        ),
        crate::stack::stacks(root, None),
    );
    let (out, me) = listed.ok()?;
    let raw: Vec<RawSummary> = serde_json::from_str(&out).ok()?;
    let mut prs: Vec<PrSummary> = raw.into_iter().map(|p| to_pr_summary(p, &me)).collect();
    for p in &mut prs {
        p.stack = stacks.iter().find(|s| s.position(p.number).is_some()).cloned();
    }
    Some(prs)
}

/// D7-R22: the cached list, kept for the repo's main checkout. Reads asked within 10 s share one.
pub fn recent_pull_requests(root: &str, force: bool) -> Revalidated<Option<Vec<PrSummary>>> {
    let key = prs_key(root);
    let (read, root) = (format!("{key}\0read"), root.to_string());
    revalidate_pr(
        key,
        move || {
            recent_read(
                read,
                move || async move { Ok(list_pull_requests(&root).await) }.boxed(),
                force,
            )
            .boxed()
        },
        force,
    )
}

/// D7-R21.
pub fn to_pr_summary(raw: RawSummary, me: &str) -> PrSummary {
    let author = raw.author.map_or_else(|| "ghost".to_string(), |a| a.login);
    let review = raw
        .latest_reviews
        .iter()
        .find(|r| r.author.as_ref().is_some_and(|a| a.login == me))
        .map(|r| r.state.as_str());
    PrSummary {
        number: raw.number,
        title: raw.title,
        mine: author == me,
        author,
        head_ref_name: raw.head_ref_name,
        base_ref_name: raw.base_ref_name,
        is_draft: raw.is_draft,
        updated_at: raw.updated_at,
        review_decision: match raw.review_decision.as_str() {
            "APPROVED" => Some(ReviewDecision::Approved),
            "CHANGES_REQUESTED" => Some(ReviewDecision::ChangesRequested),
            "REVIEW_REQUIRED" => Some(ReviewDecision::ReviewRequired),
            _ => None,
        },
        // ponytail: only requests to you by name, team membership isn't in this data. A second
        // `gh pr list --search review-requested:@me` would add your teams'
        requested: raw.review_requests.iter().any(|r| r.login.as_deref() == Some(me)),
        reviewed: match review {
            Some("APPROVED") => Some(MyReview::Approved),
            Some("CHANGES_REQUESTED") => Some(MyReview::ChangesRequested),
            Some("COMMENTED") => Some(MyReview::Commented),
            _ => None,
        },
        // list_pull_requests fills it in from the Stacks API
        stack: None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use sloppy_core::Error;

    use super::*;
    use crate::cli::stub;

    const LIST: &str = r#"[{"number":7,"title":"Speed up blame","author":{"login":"bob"},"headRefName":"perf/blame",
        "baseRefName":"main","isDraft":false,"updatedAt":"2026-10-01T00:00:00Z","reviewDecision":"",
        "reviewRequests":[{"login":"me"},{"slug":"core","name":"Core"}],
        "latestReviews":[{"author":{"login":"me"},"state":"COMMENTED"}]}]"#;

    /// The one test that signs in: the viewer login is process-wide (D7-R6).
    #[tokio::test]
    async fn lists_with_the_viewer_asked_until_signed_in() {
        let logins = Arc::new(AtomicUsize::new(0));
        let asked = logins.clone();
        stub::set("/stub/list", move |c| match c.args[0].as_str() {
            "api" if c.args[1].starts_with("repos/") => {
                assert_eq!(c.args[1], "repos/{owner}/{repo}/stacks?per_page=100");
                Ok(crate::stack::tests::STACKS.into())
            }
            "api" => match asked.fetch_add(1, Ordering::SeqCst) {
                0 => Err(Error::msg("To get started with GitHub CLI, please run:  gh auth login")),
                _ => Ok("me\n".into()),
            },
            _ => {
                assert_eq!(
                    c.args,
                    ["pr", "list", "--limit", "100", "--json", FIELDS].map(String::from)
                );
                Ok(LIST.into())
            }
        });
        // not signed in: no list, and the failure isn't kept
        assert_eq!(list_pull_requests("/stub/list").await, None);
        let (first, second) = futures::join!(list_pull_requests("/stub/list"), list_pull_requests("/stub/list"));
        let prs = first.unwrap();
        assert_eq!(second.unwrap(), prs);
        assert_eq!(prs.len(), 1);
        assert!(prs[0].requested);
        assert_eq!(prs[0].reviewed, Some(MyReview::Commented));
        // #7 is the second layer of the stubbed stack
        let stack = prs[0].stack.as_ref().unwrap();
        assert_eq!((stack.number, stack.position(7)), (42, Some(2)));
        // signed in: asked once
        list_pull_requests("/stub/list").await.unwrap();
        assert_eq!(logins.load(Ordering::SeqCst), 2);

        stub::set("/stub/list-bad", |c| match c.args[0].as_str() {
            "api" if c.args[1].starts_with("repos/") => Err(Error::msg("HTTP 404")),
            "api" => Ok("me".into()),
            _ => Ok("not json".into()),
        });
        assert_eq!(list_pull_requests("/stub/list-bad").await, None);

        // the cached list: asked again only when forced
        let reads = Arc::new(AtomicUsize::new(0));
        let n = reads.clone();
        stub::set("/stub/recent", move |c| match c.args[0].as_str() {
            // no stacks API here: the list still comes
            "api" if c.args[1].starts_with("repos/") => Err(Error::msg("HTTP 404")),
            "api" => Ok("me".into()),
            _ => {
                n.fetch_add(1, Ordering::SeqCst);
                Ok(LIST.into())
            }
        });
        let first = recent_pull_requests("/stub/recent", false);
        assert_eq!(first.now.await.unwrap().unwrap().len(), 1);
        let again = recent_pull_requests("/stub/recent", false);
        assert!(again.fresh.is_none());
        again.now.await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        let forced = recent_pull_requests("/stub/recent", true);
        forced.fresh.unwrap().await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }
}
