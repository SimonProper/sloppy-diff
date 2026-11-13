//! owner: C-WP3 — 02 §3.1 (behaviour D3a); hunks.ts helpers
//! The diff model every domain draws from.

use serde::{Deserialize, Serialize};

use super::chats::{LineSpan, Side};
use super::highlight::LineToken;
use crate::serde_util::is_false;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    Ctx,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
    /// None for additions
    pub old: Option<u32>,
    /// None for deletions
    pub new: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_newline: bool,
    /// syntax tokens (replaces TS `html`); empty without a grammar. Not persisted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<LineToken>,
    /// [start, end) byte ranges of what is actually new, Some when a change engine ran. Not persisted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans: Option<Vec<(u32, u32)>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reformatted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    /// PERSISTED AND COMPATIBILITY-CRITICAL (C-R20).
    pub id: String,
    pub header: String,
    /// text after the closing @@
    pub section: String,
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeMode {
    Lines,
    #[default]
    Tokens,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeSummary {
    pub mode: ChangeMode,
    pub formatting_only: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChanges {
    pub formatting_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFile {
    /// "file-<index>" in tree order
    pub id: String,
    pub old_path: String,
    pub new_path: String,
    pub status: FileStatus,
    pub binary: bool,
    pub hunks: Vec<Hunk>,
    pub additions: u32,
    pub deletions: u32,
    /// Language::as_str()
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<FileChanges>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Unified,
    #[default]
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Width {
    Full,
    #[default]
    Max,
}

/// getWholeFile: lines without "\n", and each line's tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WholeFile {
    pub text: Vec<String>,
    pub tokens: Vec<Vec<LineToken>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineStats {
    pub additions: u32,
    pub deletions: u32,
    pub lines: u32,
}

/// The longest `text` with each `\t` as 8 spaces, in chars.
pub fn widest(lines: &[DiffLine]) -> usize {
    lines
        .iter()
        .map(|l| l.text.chars().map(|c| if c == '\t' { 8 } else { 1 }).sum())
        .max()
        .unwrap_or(0)
}

/// `min(120, max(80, longest))` over all hunks of all files.
pub fn columns_of(files: &[DiffFile]) -> usize {
    let longest = files
        .iter()
        .flat_map(|f| &f.hunks)
        .map(|h| widest(&h.lines))
        .max()
        .unwrap_or(0);
    longest.clamp(80, 120)
}

/// The first file with a hunk of that id.
pub fn find_hunk<'a>(files: &'a [DiffFile], id: &str) -> Option<(&'a DiffFile, &'a Hunk)> {
    files
        .iter()
        .find_map(|f| f.hunks.iter().find(|h| h.id == id).map(|h| (f, h)))
}

pub fn line_stats(hunks: &[Hunk]) -> LineStats {
    let mut s = LineStats::default();
    for l in hunks.iter().flat_map(|h| &h.lines) {
        s.lines += 1;
        match l.kind {
            LineKind::Add => s.additions += 1,
            LineKind::Del => s.deletions += 1,
            LineKind::Ctx => {}
        }
    }
    s
}

/// `kind != Ctx && spans.map_or(true, is_empty) && !reformatted`
pub fn tinted(line: &DiffLine) -> bool {
    line.kind != LineKind::Ctx && line.spans.as_ref().is_none_or(|s| s.is_empty()) && !line.reformatted
}

/// The span covering lines `start_line` (default `line`) to `line`, numbered on `side`; None unless both are in
/// one hunk of the first file with that path, in order.
pub fn span_at(files: &[DiffFile], path: &str, side: Side, line: u32, start_line: Option<u32>) -> Option<LineSpan> {
    let file = files.iter().find(|f| f.new_path == path || f.old_path == path)?;
    let number = |l: &DiffLine| match side {
        Side::Old => l.old,
        Side::New => l.new,
    };
    let at = |h: &Hunk, n: u32| h.lines.iter().position(|l| number(l) == Some(n));
    file.hunks
        .iter()
        .find_map(|h| match (at(h, start_line.unwrap_or(line)), at(h, line)) {
            (Some(start), Some(end)) if start <= end => Some(LineSpan {
                hunk: h.id.clone(),
                start: start as u32,
                end: end as u32,
                side: Some(side),
            }),
            _ => None,
        })
}
