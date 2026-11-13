//! owner: D5-WP1 — 50 D5-R11 (here to break the ai↔ask crate cycle, 04 §10 G1; re-exported by sloppy-chat)

use sloppy_core::types::{DiffLine, Hunk, LineKind};

/// `+`, `-` or a space, as the diff marks the line.
fn marker(line: &DiffLine) -> char {
    match line.kind {
        LineKind::Add => '+',
        LineKind::Del => '-',
        LineKind::Ctx => ' ',
    }
}

/// A hunk as prompt text: its header, then up to `max_lines` marked lines (None = all).
pub fn hunk_text(hunk: &Hunk, max_lines: Option<usize>) -> String {
    let max = max_lines.unwrap_or(usize::MAX);
    let mut body: Vec<String> = hunk
        .lines
        .iter()
        .take(max)
        .map(|l| format!("{}{}", marker(l), l.text))
        .collect();
    if hunk.lines.len() > max {
        body.push(format!(
            "… {} more lines, read the file to see them",
            hunk.lines.len() - max
        ));
    }
    format!("{}\n{}", hunk.header, body.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_diff;

    #[test]
    fn header_then_marked_lines_cut_at_max() {
        let files = parse_diff("diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n");
        let hunk = &files[0].hunks[0];
        assert_eq!(hunk_text(hunk, None), "@@ -1,3 +1,3 @@\n a\n-b\n+B\n c");
        assert_eq!(
            hunk_text(hunk, Some(2)),
            "@@ -1,3 +1,3 @@\n a\n-b\n… 2 more lines, read the file to see them"
        );
        assert_eq!(hunk_text(hunk, Some(4)), hunk_text(hunk, None));
    }
}
