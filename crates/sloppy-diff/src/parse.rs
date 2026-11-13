//! owner: D3a-WP2 — 30 §6.4 D3a-R40..R47, C-R20 (hunk ids, fnv1a)

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::types::{DiffFile, DiffLine, FileStatus, Hunk, LineKind};

use crate::tree::tree_order;

// `[0-9]`, not `\d`: JS's `\d` is ASCII only. `.` is Rust's (anything but `\n`), see R42.
static HUNK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^@@ -([0-9]+)(?:,([0-9]+))? \+([0-9]+)(?:,([0-9]+))? @@ ?(.*)$").unwrap());

/// `git diff` text into files in tree order, with persisted hunk ids (C-R20).
pub fn parse_diff(patch: &str) -> Vec<DiffFile> {
    let lines: Vec<&str> = patch.split('\n').collect();
    let mut files: Vec<DiffFile> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let (old_path, new_path) = git_header_paths(rest);
            files.push(DiffFile {
                id: String::new(),
                old_path,
                new_path,
                status: FileStatus::Modified,
                binary: false,
                hunks: vec![],
                additions: 0,
                deletions: 0,
                language: None,
                changes: None,
            });
            i += 1;
            continue;
        }
        let Some(file) = files.last_mut() else {
            i += 1;
            continue;
        };
        if line.starts_with("@@") {
            i = parse_hunk(&lines, i, file);
            continue;
        }
        if let Some(raw) = line.strip_prefix("--- ") {
            match header_path(raw) {
                None => file.status = FileStatus::Added,
                Some(p) => file.old_path = p,
            }
        } else if let Some(raw) = line.strip_prefix("+++ ") {
            match header_path(raw) {
                None => file.status = FileStatus::Deleted,
                Some(p) => file.new_path = p,
            }
        } else if line.starts_with("new file mode") {
            file.status = FileStatus::Added;
        } else if line.starts_with("deleted file mode") {
            file.status = FileStatus::Deleted;
        } else if let Some(p) = line.strip_prefix("rename from ") {
            file.status = FileStatus::Renamed;
            file.old_path = unquote(p);
        } else if let Some(p) = line.strip_prefix("rename to ") {
            file.new_path = unquote(p);
        } else if let Some(p) = line.strip_prefix("copy from ") {
            file.status = FileStatus::Copied;
            file.old_path = unquote(p);
        } else if let Some(p) = line.strip_prefix("copy to ") {
            file.new_path = unquote(p);
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            file.binary = true;
        }
        i += 1;
    }

    for f in &mut files {
        if f.old_path.is_empty() {
            f.old_path = f.new_path.clone();
        }
        if f.new_path.is_empty() {
            f.new_path = f.old_path.clone();
        }
    }
    // git's byte order puts untracked files last and a folder's own files before its subfolders
    let mut slots: Vec<Option<DiffFile>> = files.iter().cloned().map(Some).collect();
    tree_order(&files)
        .into_iter()
        .enumerate()
        .map(|(index, at)| {
            let mut f = slots[at].take().expect("tree_order is a permutation");
            f.id = format!("file-{index}");
            assign_hunk_ids(&mut f);
            f
        })
        .collect()
}

/// D3a-R47: ids hash the path and the lines, not the line numbers.
fn assign_hunk_ids(file: &mut DiffFile) {
    let mut seen = HashSet::new();
    for hunk in &mut file.hunks {
        let content: Vec<String> = hunk
            .lines
            .iter()
            .map(|l| {
                let k = match l.kind {
                    LineKind::Ctx => 'c',
                    LineKind::Add => 'a',
                    LineKind::Del => 'd',
                };
                format!("{k}{}", l.text)
            })
            .collect();
        let base = format!("h{}", fnv1a(&format!("{}\n{}", file.new_path, content.join("\n"))));
        let mut id = base.clone();
        let mut n = 2;
        while seen.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        seen.insert(id.clone());
        hunk.id = id;
    }
}

/// FNV-1a over UTF-16 code units, lowercase base 36, padded to 7.
fn fnv1a(text: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for u in text.encode_utf16() {
        h ^= u as u32;
        h = h.wrapping_mul(0x01000193);
    }
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(h % 36, 36).unwrap());
        h /= 36;
        if h == 0 {
            break;
        }
    }
    let s: String = digits.into_iter().rev().collect();
    format!("{s:0>7}")
}

/// D3a-R42: consumes the hunk at `start`, returns the index of the first line after it.
fn parse_hunk(lines: &[&str], start: usize, file: &mut DiffFile) -> usize {
    // S7 / Q1: CRLF files carry a `\r` after the section; strip it before matching
    let header = lines[start].strip_suffix('\r').unwrap_or(lines[start]);
    let Some(m) = HUNK_RE.captures(header) else {
        return start + 1;
    };
    let num = |g: usize, default: u32| m.get(g).map_or(default, |v| v.as_str().parse().unwrap_or(u32::MAX));
    let mut hunk = Hunk {
        id: String::new(),
        header: header.to_string(),
        section: m.get(5).map_or("", |v| v.as_str()).to_string(),
        old_start: num(1, 0),
        old_lines: num(2, 1),
        new_start: num(3, 0),
        new_lines: num(4, 1),
        lines: vec![],
    };
    // the header counts decide where the hunk ends, so "--- " on a deleted line stays content
    let (mut old_left, mut new_left) = (hunk.old_lines as i64, hunk.new_lines as i64);
    let (mut o, mut n) = (hunk.old_start, hunk.new_start);
    let line_of = |kind, text: &str, old, new| DiffLine {
        kind,
        text: text.to_string(),
        old,
        new,
        no_newline: false,
        tokens: vec![],
        spans: None,
        reformatted: false,
    };
    let mut i = start + 1;
    while i < lines.len() {
        let line = lines[i];
        if line.starts_with('\\') {
            if let Some(last) = hunk.lines.last_mut() {
                last.no_newline = true;
            }
        } else if old_left <= 0 && new_left <= 0 {
            break;
        } else if let Some(text) = line.strip_prefix('+') {
            hunk.lines.push(line_of(LineKind::Add, text, None, Some(n)));
            n = n.wrapping_add(1);
            file.additions += 1;
            new_left -= 1;
        } else if let Some(text) = line.strip_prefix('-') {
            hunk.lines.push(line_of(LineKind::Del, text, Some(o), None));
            o = o.wrapping_add(1);
            file.deletions += 1;
            old_left -= 1;
        } else if line.is_empty() || line.starts_with(' ') {
            // some tools strip the leading space of empty context lines
            hunk.lines
                .push(line_of(LineKind::Ctx, line.get(1..).unwrap_or(""), Some(o), Some(n)));
            o = o.wrapping_add(1);
            n = n.wrapping_add(1);
            old_left -= 1;
            new_left -= 1;
        } else {
            break;
        }
        i += 1;
    }
    file.hunks.push(hunk);
    i
}

fn strip_ab(p: &str) -> &str {
    p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(p)
}

/// D3a-R43: path from a `---`/`+++` line, `None` for /dev/null.
fn header_path(raw: &str) -> Option<String> {
    // a quoted path can't hold a raw tab, git escapes it, so the first tab ends it
    let path = unquote(if raw.starts_with('"') {
        raw
    } else {
        raw.split('\t').next().unwrap_or("")
    });
    (path != "/dev/null").then(|| strip_ab(&path).to_string())
}

/// D3a-R44: both paths of `diff --git a/<old> b/<new>`.
fn git_header_paths(rest: &str) -> (String, String) {
    let from = |i: usize| rest.get(i..).unwrap_or("");
    if rest.starts_with('"') {
        let end = closing_quote(rest);
        return (
            strip_ab(&unquote(&rest[..=end])).to_string(),
            strip_ab(&unquote(from(end + 2))).to_string(),
        );
    }
    if let Some(init) = rest.strip_suffix('"') {
        // JS `lastIndexOf` gives -1 when absent: slice(0, -1) and slice(0)
        let (first, second) = match rest.rfind(" \"") {
            Some(at) => (&rest[..at], &rest[at + 1..]),
            None => (init, rest),
        };
        return (strip_ab(first).to_string(), strip_ab(&unquote(second)).to_string());
    }
    // unquoted and unrenamed, both halves are the same path, which settles where it splits
    if rest.len() >= 5 && (rest.len() - 5).is_multiple_of(2) && rest.starts_with("a/") {
        let half = (rest.len() - 5) / 2;
        if let (Some(a), Some(" b/"), Some(b)) = (
            rest.get(2..2 + half),
            rest.get(2 + half..5 + half),
            rest.get(5 + half..),
        ) && a == b
        {
            return (a.to_string(), b.to_string());
        }
    }
    // a rename, where the rename lines give the real paths anyway
    match rest.find(" b/") {
        None => (strip_ab(rest).to_string(), strip_ab(rest).to_string()),
        Some(at) => (strip_ab(&rest[..at]).to_string(), rest[at + 3..].to_string()),
    }
}

/// Byte index of the quote closing the quoted string `text` starts with, else `len - 1`.
fn closing_quote(text: &str) -> usize {
    let b = text.as_bytes();
    let mut i = 1;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 1;
        } else if b[i] == b'"' {
            return i;
        }
        i += 1;
    }
    b.len() - 1
}

/// D3a-R45: undoes git's C-style quoting (backslash escapes, octal bytes).
fn unquote(path: &str) -> String {
    if !path.starts_with('"') || !path.ends_with('"') {
        return path.to_string();
    }
    let chars: Vec<char> = path.chars().collect();
    let mut bytes = Vec::new();
    let mut i = 1;
    while i < chars.len() - 1 {
        let c = chars[i];
        if c != '\\' {
            bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            i += 1;
            continue;
        }
        i += 1;
        let next = chars[i];
        let octal = chars
            .get(i..i + 3)
            .filter(|s| s.iter().all(|c| ('0'..='7').contains(c)));
        if let Some(digits) = octal {
            bytes.push(digits.iter().fold(0u32, |n, c| n * 8 + c.to_digit(8).unwrap()) as u8);
            i += 2;
        } else {
            match "abtnvfr".find(next) {
                Some(k) => bytes.push(7 + k as u8),
                None => bytes.extend_from_slice(next.encode_utf8(&mut [0; 4]).as_bytes()),
            }
        }
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_and_unquote() {
        assert_eq!(fnv1a(""), "0ztntfp"); // 0x811c9dc5 in base 36, padded
        assert_eq!(unquote(r#""caf\303\251.txt""#), "café.txt");
        assert_eq!(unquote(r#""t\tab""#), "t\tab");
        assert_eq!(unquote(r#""q\"t""#), "q\"t");
        assert_eq!(unquote("plain"), "plain");
        assert_eq!(unquote("\""), "");
        assert_eq!(git_header_paths("a/x b/x"), ("x".into(), "x".into()));
        assert_eq!(git_header_paths("x\""), ("x".into(), "x\"".into()));
    }
}
