//! owner: D5-WP1 — 50 §9.9: span helpers (core re-exports) + with_picked, split_picked (04 §10 G5)

use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::types::{Anchor, DiffFile, DiffLine, LineKind, find_hunk, lines_of, span_lines};

/// `+`, `-` or a space, as the diff marks the line.
pub(crate) fn marked(line: &DiffLine) -> String {
    let marker = match line.kind {
        LineKind::Add => '+',
        LineKind::Del => '-',
        LineKind::Ctx => ' ',
    };
    format!("{marker}{}", line.text)
}

/// D5-R42.
pub fn with_picked(files: &[DiffFile], picked: &[Anchor], text: &str) -> String {
    let parts =
        picked.iter().map(
            |a| match lines_of(a).and_then(|span| Some((find_hunk(files, &span.hunk)?.1, span))) {
                None => format!("The whole of `{}`, as changed here.", a.path),
                Some((hunk, span)) => {
                    let lines: Vec<String> = span_lines(hunk, &span).into_iter().map(marked).collect();
                    format!("{} of `{}`:\n\n```diff\n{}\n```", a.label, a.path, lines.join("\n"))
                }
            },
        );
    parts.chain([text.to_string()]).collect::<Vec<_>>().join("\n\n")
}

/// D5-R42: the picked anchors at the start of `message`, and the rest.
pub fn split_picked(message: &str) -> (Vec<Anchor>, String) {
    // JS `.` is anything but a line terminator
    static LINES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([^\n\r\x{2028}\x{2029}]+?) of `([^`\n]+)`:\n\n```diff\n([\s\S]*?)\n```(?:\n\n|$)").unwrap()
    });
    static WHOLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^The whole of `([^`\n]+)`, as changed here\.(?:\n\n|$)").unwrap());
    let anchor = |path: &str, label: &str, code: &str| Anchor {
        hunk: None,
        start: None,
        end: None,
        side: None,
        path: path.into(),
        label: label.into(),
        code: code.into(),
    };
    let mut picked = Vec::new();
    let mut rest = message;
    loop {
        let len = if let Some(c) = LINES.captures(rest) {
            picked.push(anchor(&c[2], &c[1], &c[3]));
            c[0].len()
        } else if let Some(c) = WHOLE.captures(rest) {
            picked.push(anchor(&c[1], "whole file", ""));
            c[0].len()
        } else {
            return (picked, rest.to_string());
        };
        rest = &rest[len..];
    }
}

#[cfg(test)]
mod tests {
    use sloppy_core::types::{DiffLine, FileStatus, Hunk, LineKind};

    use super::*;

    fn line(kind: LineKind, text: &str, old: Option<u32>, new: Option<u32>) -> DiffLine {
        DiffLine {
            kind,
            text: text.into(),
            old,
            new,
            no_newline: false,
            tokens: Vec::new(),
            spans: None,
            reformatted: false,
        }
    }

    // 50 §9.9: src/a.ts, hunk h1: ctx keep (1/1), del old (2/–), add new (–/2)
    fn files() -> Vec<DiffFile> {
        vec![DiffFile {
            id: "a".into(),
            old_path: "src/a.ts".into(),
            new_path: "src/a.ts".into(),
            status: FileStatus::Modified,
            binary: false,
            hunks: vec![Hunk {
                id: "h1".into(),
                header: String::new(),
                section: String::new(),
                old_start: 1,
                old_lines: 2,
                new_start: 1,
                new_lines: 2,
                lines: vec![
                    line(LineKind::Ctx, "keep", Some(1), Some(1)),
                    line(LineKind::Del, "old", Some(2), None),
                    line(LineKind::Add, "new", None, Some(2)),
                ],
            }],
            additions: 1,
            deletions: 1,
            language: None,
            changes: None,
        }]
    }

    fn anchor(path: &str, hunk: Option<(&str, u32, u32)>, label: &str, code: &str) -> Anchor {
        Anchor {
            hunk: hunk.map(|h| h.0.into()),
            start: hunk.map(|h| h.1),
            end: hunk.map(|h| h.2),
            side: None,
            path: path.into(),
            label: label.into(),
            code: code.into(),
        }
    }

    fn picked() -> Vec<Anchor> {
        vec![
            anchor("src/a.ts", Some(("h1", 1, 2)), "line 2", ""),
            anchor("src/b.ts", None, "whole file", ""),
        ]
    }

    const SENT: &str =
        "line 2 of `src/a.ts`:\n\n```diff\n-old\n+new\n```\n\nThe whole of `src/b.ts`, as changed here.\n\nwhy?";

    #[test]
    fn picked_lines_and_files_go_ahead_of_the_message() {
        assert_eq!(with_picked(&files(), &picked(), "why?"), SENT);
    }

    #[test]
    fn nothing_picked_the_message_as_typed() {
        assert_eq!(with_picked(&files(), &[], "hi"), "hi");
    }

    #[test]
    fn a_sent_message_comes_apart() {
        assert_eq!(
            split_picked(SENT),
            (
                vec![
                    anchor("src/a.ts", None, "line 2", "-old\n+new"),
                    anchor("src/b.ts", None, "whole file", ""),
                ],
                "why?".into()
            )
        );
        assert_eq!(split_picked("just text"), (vec![], "just text".into()));
    }
}
