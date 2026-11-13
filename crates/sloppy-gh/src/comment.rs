//! owner: D7-WP4 — 70 §6.7 R56–R57: comment_on, suggestion_for

use sloppy_core::types::{DiffFile, LineSpan, Side, Suggestion, find_hunk, span_lines, span_numbers};

/// What a comment is about: lines picked in the diff, or a whole file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct About {
    pub span: Option<LineSpan>,
    pub path: Option<String>,
}

/// D7-R56 (D5 CommentComposer).
pub fn comment_on(files: &[DiffFile], about: &About, body: &str) -> Option<Suggestion> {
    let body = body.to_string();
    let Some(span) = &about.span else {
        let path = about.path.clone()?;
        return Some(Suggestion::Review {
            path,
            side: Side::New,
            line: None,
            start_line: None,
            body,
        });
    };
    let (file, hunk) = find_hunk(files, &span.hunk)?;
    let (side, first, last) = span_numbers(hunk, span)?;
    Some(Suggestion::Review {
        path: file.new_path.clone(),
        side,
        line: Some(last),
        start_line: (first < last).then_some(first),
        body,
    })
}

/// D7-R57: a ```suggestion fence of the picked new-side lines (D5 CommentComposer).
pub fn suggestion_for(files: &[DiffFile], span: &LineSpan) -> Option<String> {
    let (_, hunk) = find_hunk(files, &span.hunk)?;
    if span_numbers(hunk, span)?.0 != Side::New {
        return None;
    }
    let code = span_lines(hunk, span)
        .iter()
        .filter(|l| l.new.is_some())
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2);
    let fence = "`".repeat(longest + 1);
    Some(format!("{fence}suggestion\n{code}\n{fence}"))
}
