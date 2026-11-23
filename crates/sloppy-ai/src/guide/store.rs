//! owner: D4-WP4 — 40 §6.8: load/save/delete_guide, guide_ending_at, list_guides, reconcile, prepare_guide

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};
use sloppy_core::js::locale_cmp;
use sloppy_core::json::to_json_tabs;
use sloppy_core::paths::{guides_dir, repo_dir};
use sloppy_core::types::{DiffFile, Guide, GuideDraft, GuideDraftSection, GuideListing, GuideSection, SectionKind};
use sloppy_core::{Error, Result};

fn guide_path(root: &str, start: &str, stop: &str) -> PathBuf {
    repo_dir(root).join(format!("{start}..{stop}.json"))
}

/// Any error is `None`; no validation (D4-R41).
pub async fn load_guide(root: &str, start: &str, stop: &str) -> Option<Guide> {
    let text = tokio::fs::read_to_string(guide_path(root, start, stop)).await.ok()?;
    serde_json::from_str(&text).ok()
}

/// Tab JSON, no trailing newline, not atomic (D4-R42).
pub async fn save_guide(g: &Guide) -> Result<()> {
    write_guide(g, &[]).await
}

/// The order a draft section's keys came in, per section (`run` keeps the model's order, as Node's spread did).
pub(crate) fn draft_keys(structured: Option<&Value>) -> Vec<Vec<String>> {
    let sections = structured.and_then(|v| v.get("sections")).and_then(Value::as_array);
    sections.map_or_else(Vec::new, |s| {
        s.iter()
            .map(|s| s.as_object().map_or_else(Vec::new, |o| o.keys().cloned().collect()))
            .collect()
    })
}

/// `save_guide` with Node's key order per section: `{...draft, id, hunks, notes, commits}` for `s<n>` (the draft's
/// own keys first, schema order when unknown), and the literal `{id, title, …}` for "other".
pub(crate) async fn write_guide(g: &Guide, keys: &[Vec<String>]) -> Result<()> {
    const DRAFT: [&str; 6] = ["title", "kind", "rationale", "commits", "hunks", "notes"];
    const OTHER: [&str; 7] = ["id", "title", "kind", "rationale", "commits", "hunks", "notes"];
    let mut v = serde_json::to_value(g)?;
    if let Some(sections) = v.get_mut("sections").and_then(Value::as_array_mut) {
        for s in sections {
            let Value::Object(fields) = s.take() else { continue };
            let id = fields.get("id").and_then(Value::as_str).unwrap_or_default();
            let order: Vec<&str> = match id.strip_prefix('s').and_then(|n| n.parse::<usize>().ok()) {
                Some(n) => keys
                    .get(n.wrapping_sub(1))
                    .map_or(DRAFT.to_vec(), |k| k.iter().map(String::as_str).collect())
                    .into_iter()
                    .chain(["id", "hunks", "notes", "commits"])
                    .collect(),
                None => OTHER.to_vec(),
            };
            let mut out = Map::new();
            for k in order {
                if let Some(x) = fields.get(k).filter(|_| !out.contains_key(k)) {
                    out.insert(k.into(), x.clone());
                }
            }
            *s = Value::Object(out);
        }
    }
    tokio::fs::create_dir_all(repo_dir(&g.repo)).await?;
    tokio::fs::write(guide_path(&g.repo, &g.start, &g.stop), to_json_tabs(&v)?).await?;
    Ok(())
}

/// Both shas must look like one, so the range can only name a guide file (D4-R43).
pub async fn delete_guide(root: &str, start: &str, stop: &str) -> Result<()> {
    static SHA: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[0-9a-f]{4,64}$").unwrap());
    for sha in [start, stop] {
        if !SHA.is_match(sha) {
            return Err(Error::msg(format!("Invalid commit: {sha}")));
        }
    }
    match tokio::fs::remove_file(guide_path(root, start, stop)).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// The names in `dir`, sorted (Node's readdir order on APFS); a missing dir is empty.
async fn names(dir: PathBuf) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            out.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

/// The saved guide whose stop is one of `tips` (dir names sorted, 40 note 11).
pub async fn guide_ending_at(root: &str, tips: &[String]) -> Option<Guide> {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9a-f]+)\.\.([0-9a-f]+)\.json$").unwrap());
    let names = names(repo_dir(root)).await;
    let ranges: Vec<(&str, &str)> = names
        .iter()
        .filter_map(|n| RANGE.captures(n))
        .map(|c| (c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
        .collect();
    for tip in tips {
        if let Some((start, stop)) = ranges.iter().find(|(_, stop)| tip.starts_with(stop)) {
            return load_guide(root, start, stop).await;
        }
    }
    None
}

/// The newest saved guide written for pull request `pr`: the one a push left behind.
pub async fn guide_of_pr(root: &str, pr: u64) -> Option<Guide> {
    let dir = repo_dir(root);
    let mut newest: Option<Guide> = None;
    for name in names(dir.clone()).await.into_iter().filter(|n| n.ends_with(".json")) {
        let Ok(text) = tokio::fs::read_to_string(dir.join(name)).await else {
            continue;
        };
        let Ok(g) = serde_json::from_str::<Guide>(&text) else {
            continue;
        };
        if g.pr == Some(pr) && newest.as_ref().is_none_or(|n| n.created_at < g.created_at) {
            newest = Some(g);
        }
    }
    newest
}

/// Every repo's saved guides, newest first (D4-R45).
pub async fn list_guides() -> Vec<GuideListing> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Saved {
        repo: String,
        title: String,
        start: String,
        stop: String,
        created_at: String,
        sections: Vec<serde::de::IgnoredAny>,
    }
    let root = guides_dir();
    let mut out = Vec::new();
    for repo in names(root.clone()).await {
        for name in names(root.join(&repo))
            .await
            .into_iter()
            .filter(|n| n.ends_with(".json"))
        {
            let Ok(text) = tokio::fs::read_to_string(root.join(&repo).join(name)).await else {
                continue;
            };
            if let Ok(g) = serde_json::from_str::<Saved>(&text) {
                out.push(GuideListing {
                    repo: g.repo,
                    title: g.title,
                    start: g.start,
                    stop: g.stop,
                    created_at: g.created_at,
                    sections: g.sections.len() as u32,
                });
            }
        }
    }
    out.sort_by(|a, b| locale_cmp(&b.created_at, &a.created_at, false));
    out
}

/// The draft covering the diff exactly once: unknown ids dropped, a hunk claimed twice stays with its first
/// section, the rest lands in a trailing "Other changes" (D4-R46).
pub fn reconcile(draft: &GuideDraft, files: &[DiffFile]) -> Vec<GuideSection> {
    let all: Vec<&str> = files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| h.id.as_str()))
        .collect();
    let known: HashSet<&str> = all.iter().copied().collect();
    let mut claimed: HashSet<String> = HashSet::new();
    let mut sections: Vec<GuideSection> = Vec::new();
    for (i, s) in draft.sections.iter().enumerate() {
        // filtered against `claimed` as it was before this section, as Node's filter-then-add did
        let hunks: Vec<String> = s
            .hunks
            .iter()
            .filter(|id| known.contains(id.as_str()) && !claimed.contains(*id))
            .cloned()
            .collect();
        claimed.extend(hunks.iter().cloned());
        if hunks.is_empty() {
            continue;
        }
        sections.push(GuideSection {
            id: format!("s{}", i + 1),
            title: s.title.clone(),
            kind: s.kind,
            rationale: s.rationale.clone(),
            commits: s.commits.clone(),
            notes: s.notes.iter().filter(|n| hunks.contains(&n.hunk)).cloned().collect(),
            hunks,
            changed: false,
        });
    }
    let rest: Vec<String> = all
        .into_iter()
        .filter(|id| !claimed.contains(*id))
        .map(String::from)
        .collect();
    if !rest.is_empty() {
        sections.push(GuideSection {
            id: "other".into(),
            title: "Other changes".into(),
            kind: SectionKind::Chore,
            rationale: "Changes the guide did not place in a section.".into(),
            commits: vec![],
            hunks: rest,
            notes: vec![],
            changed: false,
        });
    }
    sections
}

/// The position in the draft of a section `reconcile` numbered; none for "other".
fn position(id: &str) -> Option<usize> {
    id.strip_prefix('s')?.parse::<usize>().ok()?.checked_sub(1)
}

/// The `id` each section of an update's draft came with: the step of the previous guide it continues.
pub(crate) fn draft_ids(structured: Option<&Value>) -> Vec<Option<String>> {
    let sections = structured.and_then(|v| v.get("sections")).and_then(Value::as_array);
    sections.map_or_else(Vec::new, |s| {
        s.iter()
            .map(|s| s.get("id").and_then(Value::as_str).map(String::from))
            .collect()
    })
}

/// An update's sections under the ids the reader's marks are kept by: a section continuing a step of
/// `previous` (as `prepare_guide` gave it) takes that step's id, once; any other, "other" included, gets a
/// number past the previous guide's.
pub(crate) fn keep_ids(sections: &mut [GuideSection], claimed: &[Option<String>], previous: &[GuideSection]) {
    let known: HashSet<&str> = previous
        .iter()
        .map(|s| s.id.as_str())
        .filter(|id| *id != "other")
        .collect();
    let mut next = previous
        .iter()
        .filter_map(|s| position(&s.id))
        .max()
        .map_or(1, |n| n + 2);
    let mut used: HashSet<String> = HashSet::new();
    for s in sections {
        let kept = position(&s.id)
            .and_then(|i| claimed.get(i)?.clone())
            .filter(|id| known.contains(id.as_str()) && !used.contains(id));
        s.id = kept.unwrap_or_else(|| {
            next += 1;
            format!("s{}", next - 1)
        });
        used.insert(s.id.clone());
    }
}

/// The id each stored section is read by: its position, dropped ones counted; an update's keep their own.
fn read_ids(g: &Guide) -> Vec<String> {
    g.sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if g.version >= 2 {
                s.id.clone()
            } else {
                format!("s{}", i + 1)
            }
        })
        .collect()
}

/// A stored guide for the agent to update: `prepare_guide`, with a step that lost every hunk still there, empty,
/// so what was written about it isn't lost with them.
pub(crate) fn previous_guide(g: Guide, files: &[DiffFile]) -> Guide {
    let ids = read_ids(&g);
    let prepared = prepare_guide(g.clone(), files);
    let found = |id: &str| prepared.sections.iter().find(|p| p.id == id).cloned();
    let mut sections: Vec<GuideSection> = g
        .sections
        .into_iter()
        .zip(ids)
        .map(|(s, id)| {
            found(&id).unwrap_or(GuideSection {
                id,
                hunks: vec![],
                notes: vec![],
                changed: true,
                ..s
            })
        })
        .collect();
    sections.extend(found("other"));
    Guide { sections, ..prepared }
}

/// Re-checks a stored guide against the current diff: a step that lost hunks, or new ones left over, is
/// `changed` (D4-R47). The markdown is rendered by the UI, not here.
pub fn prepare_guide(g: Guide, files: &[DiffFile]) -> Guide {
    let ids = read_ids(&g);
    let stored: Vec<(String, String)> = ids
        .iter()
        .cloned()
        .zip(g.sections.iter().map(|s| s.hunks.join(" ")))
        .collect();
    let draft = GuideDraft {
        title: g.title.clone(),
        summary: g.summary.clone(),
        sections: g
            .sections
            .iter()
            .map(|s| GuideDraftSection {
                title: s.title.clone(),
                kind: s.kind,
                rationale: s.rationale.clone(),
                commits: s.commits.clone(),
                hunks: s.hunks.clone(),
                notes: s.notes.clone(),
            })
            .collect(),
    };
    let mut sections = reconcile(&draft, files);
    for s in &mut sections {
        if let Some(id) = position(&s.id).and_then(|i| ids.get(i)) {
            s.id = id.clone();
        }
    }
    let kept: HashMap<&str, String> = sections.iter().map(|s| (s.id.as_str(), s.hunks.join(" "))).collect();
    let changed = stored
        .iter()
        .filter(|(id, hunks)| kept.get(id.as_str()) != Some(hunks))
        .count() as u32;
    let stored: HashMap<String, String> = stored.into_iter().collect();
    for s in &mut sections {
        s.changed = stored.get(&s.id) != Some(&s.hunks.join(" "));
    }
    Guide { sections, changed, ..g }
}

#[cfg(test)]
mod tests {
    use sloppy_core::env::{override_var, test_lock};
    use sloppy_core::types::AgentProvider;

    use super::*;

    fn block_on<T>(f: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    /// generate.ts's `JSON.stringify(guide, null, '\t')` for this draft, run with Node: a full draft section, one
    /// lacking commits and notes (its keys come first, then `id, hunks, notes, commits`), and "other".
    const NODE: &str = "{\n\t\"version\": 1,\n\t\"repo\": \"/r\",\n\t\"start\": \"aaaa\",\n\t\"stop\": \"bbbb\",\n\t\"createdAt\": \"2026-11-07T14:48:00.123Z\",\n\t\"model\": \"m\",\n\t\"provider\": \"codex\",\n\t\"title\": \"T é \\\"q\\\"\",\n\t\"summary\": \"S\\n\\tline\\u0001\",\n\t\"sections\": [\n\t\t{\n\t\t\t\"title\": \"A\",\n\t\t\t\"kind\": \"core\",\n\t\t\t\"rationale\": \"r\",\n\t\t\t\"commits\": [\n\t\t\t\t\"abc\"\n\t\t\t],\n\t\t\t\"hunks\": [\n\t\t\t\t\"h1\"\n\t\t\t],\n\t\t\t\"notes\": [\n\t\t\t\t{\n\t\t\t\t\t\"hunk\": \"h1\",\n\t\t\t\t\t\"text\": \"n\"\n\t\t\t\t}\n\t\t\t],\n\t\t\t\"id\": \"s1\"\n\t\t},\n\t\t{\n\t\t\t\"title\": \"B\",\n\t\t\t\"kind\": \"supporting\",\n\t\t\t\"rationale\": \"r2\",\n\t\t\t\"hunks\": [\n\t\t\t\t\"h2\"\n\t\t\t],\n\t\t\t\"id\": \"s2\",\n\t\t\t\"notes\": [],\n\t\t\t\"commits\": []\n\t\t},\n\t\t{\n\t\t\t\"id\": \"other\",\n\t\t\t\"title\": \"Other changes\",\n\t\t\t\"kind\": \"chore\",\n\t\t\t\"rationale\": \"Changes the guide did not place in a section.\",\n\t\t\t\"commits\": [],\n\t\t\t\"hunks\": [\n\t\t\t\t\"h3\"\n\t\t\t],\n\t\t\t\"notes\": []\n\t\t}\n\t]\n}";

    #[test]
    fn written_byte_for_byte_like_node() {
        let _lock = test_lock();
        block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let _g = override_var("GUIDES_DIR", Some(dir.path().to_str().unwrap()));
            let structured = serde_json::json!({"title": "T é \"q\"", "summary": "S\n\tline\u{1}", "sections": [
                {"title": "A", "kind": "core", "rationale": "r", "commits": ["abc"], "hunks": ["h1"], "notes": [{"hunk": "h1", "text": "n"}]},
                {"title": "B", "kind": "supporting", "rationale": "r2", "hunks": ["h2"]}
            ]});
            let keys = draft_keys(Some(&structured));
            let draft: GuideDraft = serde_json::from_value(structured).unwrap();
            let files = sloppy_diff::parse_diff(
                "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-1\n+2\n@@ -9 +9 @@\n-1\n+2\n@@ -20 +20 @@\n-1\n+2\n",
            );
            let ids: Vec<String> = files[0].hunks.iter().map(|h| h.id.clone()).collect();
            // the draft names the real ids h1..h3 stand for
            let draft = GuideDraft {
                sections: draft
                    .sections
                    .into_iter()
                    .map(|mut s| {
                        s.hunks = s
                            .hunks
                            .iter()
                            .map(|h| ids[h[1..].parse::<usize>().unwrap() - 1].clone())
                            .collect();
                        s.notes.iter_mut().for_each(|n| n.hunk = ids[0].clone());
                        s
                    })
                    .collect(),
                ..draft
            };
            let g = Guide {
                version: 1,
                repo: "/r".into(),
                start: "aaaa".into(),
                stop: "bbbb".into(),
                created_at: "2026-11-07T14:48:00.123Z".into(),
                model: "m".into(),
                provider: Some(AgentProvider::Codex),
                pr: None,
                review_key: None,
                sections: reconcile(&draft, &files),
                title: draft.title,
                summary: draft.summary,
                earlier: false,
                changed: 0,
            };
            write_guide(&g, &keys).await.unwrap();
            let mut text = std::fs::read_to_string(dir.path().join("-r/aaaa..bbbb.json")).unwrap();
            for (i, id) in ids.iter().enumerate().rev() {
                text = text.replace(id.as_str(), &format!("h{}", i + 1));
            }
            assert_eq!(text, NODE);
        });
    }
}
