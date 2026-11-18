//! gh stacks (GitHub's stacked pull requests, a preview): which stack a pull request is a layer of, read from
//! the Stacks REST API (github/gh-stack, docs "REST API"). Read only: a stack merges through its own async
//! merge API, which nothing here calls yet.

use serde::Deserialize;
use sloppy_core::types::{PrState, Stack, StackLayer};

use crate::cli::gh;

#[derive(Deserialize)]
struct RawRef {
    #[serde(rename = "ref")]
    name: String,
}

#[derive(Deserialize)]
struct RawLayer {
    number: u64,
    /// `open` or `closed`
    state: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    merged_at: Option<String>,
    head: RawRef,
}

#[derive(Deserialize)]
struct RawStack {
    number: u64,
    base: RawRef,
    /// bottom to top
    pull_requests: Vec<RawLayer>,
}

/// The repo's stacks, or with `pr` the one that pull request is in. Any failure is no stacks: the repo hasn't
/// the feature (404), an older GitHub Enterprise, a changed preview. A pull request still loads without it.
/// `ponytail:` the newest 100 stacks, no paging: a list row in an older one loses its marker.
pub(crate) async fn stacks(root: &str, pr: Option<u64>) -> Vec<Stack> {
    // gh fills {owner} and {repo} in from the repo's remotes
    let mut path = "repos/{owner}/{repo}/stacks?per_page=100".to_string();
    if let Some(n) = pr {
        path += &format!("&pull_request={n}");
    }
    let Ok(out) = gh(root, &["api", &path], None).await else {
        return Vec::new();
    };
    parse(&out)
}

fn parse(json: &str) -> Vec<Stack> {
    let raw: Vec<RawStack> = serde_json::from_str(json).unwrap_or_default();
    raw.into_iter()
        .map(|s| Stack {
            number: s.number,
            base_ref_name: s.base.name,
            layers: s
                .pull_requests
                .into_iter()
                .map(|l| StackLayer {
                    number: l.number,
                    head_ref_name: l.head.name,
                    state: match (l.merged_at, l.state.as_str()) {
                        (Some(_), _) => PrState::Merged,
                        (None, "open") => PrState::Open,
                        _ => PrState::Closed,
                    },
                    is_draft: l.draft,
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The docs' example, its bottom layer merged.
    pub(crate) const STACKS: &str = r#"[{"id":9876543,"number":42,"node_id":"S_kw","url":"https://api.github.com/x",
        "base":{"ref":"main"},"open":true,"created_at":"2026-04-15T10:00:00Z","pull_requests":[
        {"number":101,"state":"closed","draft":false,"merged_at":"2026-04-16T10:00:00Z","head":{"ref":"user-model","sha":"a"}},
        {"number":7,"state":"open","draft":true,"merged_at":null,"head":{"ref":"perf/blame","sha":"b"}}]}]"#;

    #[test]
    fn parses_the_stacks_api() {
        let s = parse(STACKS);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].number, s[0].base_ref_name.as_str()), (42, "main"));
        assert_eq!(s[0].position(7), Some(2));
        assert_eq!(s[0].position(8), None);
        let states: Vec<_> = s[0].layers.iter().map(|l| (l.state, l.is_draft)).collect();
        assert_eq!(states, [(PrState::Merged, false), (PrState::Open, true)]);
        // anything else GitHub says (a 404's body, a changed preview) is no stacks
        assert!(parse(r#"{"message":"Not Found"}"#).is_empty());
        assert!(parse("").is_empty());
    }
}
