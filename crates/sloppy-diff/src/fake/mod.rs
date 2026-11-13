//! owner: P0 (frozen wiring; INT after W1) — 04 §4 backend fakes, 04 §2.5
//! The real API's names and signatures with no IO: a hand-written `Vec<DiffFile>` (2 files, 3 hunks, tokens on).

use std::sync::LazyLock;

use sloppy_core::Result;
use sloppy_core::types::{DiffFile, Hunk, Language, LineKind, LineToken, TokenType, WholeFile};

use crate::highlight::{HighlightError, Sources};
use crate::split::SplitRow;
use crate::tree::TreeNode;
use crate::whole::Gaps;

// fake/path.rs is loaded by lib.rs as `crate::path` under this feature.

pub static FILES: LazyLock<Vec<DiffFile>> =
    LazyLock::new(|| serde_json::from_str(include_str!("files.json")).expect("fake/files.json is a Vec<DiffFile>"));

/// Ignores the patch: always the fake files.
pub fn parse_diff(patch: &str) -> Vec<DiffFile> {
    FILES.clone()
}

/// The fake files already carry tokens.
pub async fn highlight_files(root: &str, from: &str, to: &str, files: &mut [DiffFile]) {}

pub fn highlight_file(file: &mut DiffFile, sources: Option<&Sources>) {}

pub fn highlight_text(path: &str, lines: &[String]) -> Vec<Vec<LineToken>> {
    vec![Vec::new(); lines.len()]
}

pub fn highlight_block(lang: Language, text: &str) -> Option<Vec<(usize, usize, TokenType)>> {
    None
}

pub fn token_ranges(lang: Language, text: &str) -> Result<Vec<(usize, usize, TokenType)>, HighlightError> {
    Ok(Vec::new())
}

pub fn detect_language(path: &str) -> Option<Language> {
    path.ends_with(".ts").then_some(Language::Typescript)
}

pub fn fence_language(name: &str) -> Option<Language> {
    (name == "ts" || name == "typescript").then_some(Language::Typescript)
}

pub fn open_block(source: Option<&str>, line: u32) -> String {
    String::new()
}

/// One row per line: deletions left, additions right, context on both sides.
pub fn split_rows(hunk: &Hunk) -> Vec<SplitRow> {
    let rows = hunk.lines.iter().enumerate().map(|(i, l)| match l.kind {
        LineKind::Ctx => SplitRow {
            left: Some(i),
            right: Some(i),
        },
        LineKind::Del => SplitRow {
            left: Some(i),
            right: None,
        },
        LineKind::Add => SplitRow {
            left: None,
            right: Some(i),
        },
    });
    rows.collect()
}

/// Flat: one file node per file, in input order.
pub fn file_tree(files: &[DiffFile]) -> Vec<TreeNode> {
    files
        .iter()
        .enumerate()
        .map(|(file, f)| TreeNode::File {
            name: f.new_path.clone(),
            file,
        })
        .collect()
}

pub fn tree_order(files: &[DiffFile]) -> Vec<usize> {
    (0..files.len()).collect()
}

pub fn gaps_of(hunks: &[Hunk], file: &WholeFile) -> Option<Gaps> {
    None
}

pub async fn get_whole_file(repo: &str, rev: &str, path: &str) -> Result<WholeFile> {
    Ok(WholeFile {
        text: Vec::new(),
        tokens: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_json_loads() {
        let files = &*super::FILES;
        assert_eq!(files.len(), 2);
        assert_eq!(files.iter().map(|f| f.hunks.len()).sum::<usize>(), 3);
        assert!(
            files
                .iter()
                .flat_map(|f| &f.hunks)
                .flat_map(|h| &h.lines)
                .all(|l| !l.tokens.is_empty())
        );
    }
}
