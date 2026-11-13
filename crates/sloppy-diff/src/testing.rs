//! owner: D3a-WP8 — 30 §9.1 `sloppy_diff::testing` (feature `testing`)

use sloppy_core::types::{ChangeMode, ChangeSummary, DiffFile, DiffLine, LineKind};
use sloppy_git::testing::Fixture;

use crate::{annotate_changes, highlight_files, parse_diff};

pub struct RunResult {
    pub files: Vec<DiffFile>,
    pub summary: ChangeSummary,
}

impl RunResult {
    /// By `new_path`; panics with `<path> is not in the diff`.
    pub fn file(&self, path: &str) -> &DiffFile {
        self.files
            .iter()
            .find(|f| f.new_path == path)
            .unwrap_or_else(|| panic!("{path} is not in the diff"))
    }

    /// The first line of `kind` whose text contains `text`.
    pub fn line(&self, path: &str, kind: LineKind, text: &str) -> &DiffLine {
        self.file(path)
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .find(|l| l.kind == kind && l.text.contains(text))
            .unwrap_or_else(|| {
                let kind = match kind {
                    LineKind::Ctx => "ctx",
                    LineKind::Add => "add",
                    LineKind::Del => "del",
                };
                panic!("no {kind} line containing \"{text}\" in {path}")
            })
    }
}

/// `parse_diff(read_diff(root, "main", to))`, `annotate_changes(mode)`, `highlight_files(root, "main", to)`.
pub async fn run(fixture: &Fixture, mode: ChangeMode, to: &str) -> RunResult {
    let root = fixture.root();
    let patch = sloppy_git::read_diff(root, "main", to)
        .await
        .expect("read the fixture diff");
    let mut files = parse_diff(&patch);
    let summary = annotate_changes(&mut files, mode);
    highlight_files(root, "main", to, &mut files).await;
    RunResult { files, summary }
}

/// The text of each span.
pub fn novel(line: &DiffLine) -> Vec<String> {
    line.spans
        .iter()
        .flatten()
        .map(|&(start, end)| line.text[start as usize..end as usize].to_string())
        .collect()
}
