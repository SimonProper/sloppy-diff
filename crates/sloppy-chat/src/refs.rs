//! owner: refs-svg — upstream 29b2e3d `src/lib/ask/refs.ts` (+ markdown.ts `shortNames`)
//! An answer's `path:line` refs: found in its text, the lines they point at saved when it's written, found
//! again in the diff (or a file read whole) by what those lines read once the code has moved.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::types::{
    Anchor, DiffFile, DiffLine, FileStatus, Hunk, LineKind, LineSpan, SavedRefs, Side, WholeFile, span_label,
    span_lines,
};
use sloppy_diff::path::display_path;

/// Lines of a file an answer points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub path: String,
    pub start: u32,
    pub end: u32,
}

/// The path part of the old `REF` regex, `\/?[\w@.+-][\w@.+\-[\]()]*(?:\/[\w@.+\-[\]()]+)*\.[A-Za-z]\w*`, whole.
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    // `\w` as JS has it, ASCII
    Regex::new(r"^/?[0-9A-Za-z_@.+-][0-9A-Za-z_@.+\-\[\]()]*(?:/[0-9A-Za-z_@.+\-\[\]()]+)*\.[A-Za-z][0-9A-Za-z_]*$")
        .unwrap()
});

/// JS `\w` (no `u` flag): ASCII only.
fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A character a path can hold (`[\w@.+\-[\]()]` or `/`).
fn in_path(c: char) -> bool {
    word(c) || "@.+-[]()/".contains(c)
}

fn digits(s: &str, at: usize) -> usize {
    s[at..].bytes().take_while(u8::is_ascii_digit).count()
}

/// The ref starting at `p` with what the old regex's `(?!\w|:\d)` would let end it, tried as it backtracks:
/// range then column, range, column, neither.
fn ref_at(s: &str, p: usize) -> Option<usize> {
    let colon = p + s[p..].find(|c: char| !in_path(c))?;
    if !s[colon..].starts_with(':') || !PATH.is_match(&s[p..colon]) {
        return None;
    }
    let line = colon + 1;
    let n = digits(s, line);
    if n == 0 {
        return None;
    }
    let after_line = line + n;
    let range = ["-", "–"].iter().find_map(|d| {
        let at = after_line + d.len();
        (s[after_line..].starts_with(d) && digits(s, at) > 0).then(|| at + digits(s, at))
    });
    let column = |at: usize| (s[at..].starts_with(':') && digits(s, at + 1) > 0).then(|| at + 1 + digits(s, at + 1));
    let ok = |end: usize| {
        let rest = &s[end..];
        let next = rest.chars().next();
        !(next.is_some_and(word) || (rest.starts_with(':') && digits(s, end + 1) > 0))
    };
    let mut tries = Vec::new();
    if let Some(r) = range {
        tries.extend(column(r));
        tries.push(r);
    }
    tries.extend(column(after_line));
    tries.push(after_line);
    tries.into_iter().find(|&end| ok(end))
}

/// Where `text` has refs (`src/foo.ts:12`, `src/foo.ts:12-15`, a column after it), as Claude Code writes
/// them: the old `REF` regex's matches, leftmost first. Not after `\w . / @ -`, so never inside a URL.
// ponytail: tries every start in a run of path characters, quadratic on a very long one
pub fn ref_ranges(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut at = 0;
    for (p, c) in text.char_indices() {
        if p < at {
            prev = Some(c);
            continue;
        }
        let behind_ok = !prev.is_some_and(|b| word(b) || "./@-".contains(b));
        if behind_ok
            && (word(c) || "/@.+-".contains(c))
            && let Some(end) = ref_at(text, p)
        {
            out.push(p..end);
            at = end;
        }
        prev = Some(c);
    }
    out
}

pub fn parse_ref(text: &str) -> Option<Ref> {
    if ref_ranges(text).first() != Some(&(0..text.len())) {
        return None;
    }
    let (path, rest) = text.split_once(':')?;
    let num = |s: &str| {
        s.bytes()
            .take_while(u8::is_ascii_digit)
            .fold(0u32, |n, d| n.saturating_mul(10).saturating_add((d - b'0') as u32))
    };
    let start = num(rest);
    let after = &rest[digits(rest, 0)..];
    let end = after
        .strip_prefix('-')
        .or_else(|| after.strip_prefix('–'))
        .map_or(start, num);
    Some(Ref {
        path: path.into(),
        start,
        end: end.max(start),
    })
}

/// lines shown around a ref's own, as far as its hunk goes
const CONTEXT: usize = 3;
/// what an answer's refs keep of their lines, so a long answer can't keep whole files
const MAX_REFS: usize = 30;
const MAX_LINES: u32 = 40;

/// The refs an answer writes, each once, as written.
pub fn refs_in(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    ref_ranges(text)
        .into_iter()
        .map(|r| &text[r])
        .filter(|k| seen.insert(*k))
        .filter(|k| parse_ref(k).is_some_and(|r| r.end - r.start < MAX_LINES))
        .take(MAX_REFS)
        .map(str::to_string)
        .collect()
}

/// The refs in `text` with their lines as `read` gives them, none when nothing's read.
pub fn save_refs(text: &str, mut read: impl FnMut(&Ref) -> Option<Vec<String>>) -> Option<SavedRefs> {
    let mut saved = SavedRefs::new();
    for key in refs_in(text) {
        if let Some(lines) = read(&parse_ref(&key)?).filter(|l| !l.is_empty()) {
            saved.insert(key, lines.join("\n"));
        }
    }
    (!saved.is_empty()).then_some(saved)
}

/// A ref's lines as the diff has them, on the side that numbers them.
pub fn lines_in_diff(files: &[DiffFile], r: &Ref) -> Option<Vec<String>> {
    let found = find_ref(files, r, None)?;
    let (hunk, span) = (found.hunk?, found.span?);
    Some(span_lines(hunk, &span).into_iter().map(|l| l.text.clone()).collect())
}

/// Where a ref is in the diff (`find_ref`).
#[derive(Debug, Clone)]
pub struct Found<'a> {
    pub file: &'a DiffFile,
    pub hunk: Option<&'a Hunk>,
    pub span: Option<LineSpan>,
    /// the hunk's lines shown: the ref's with some around them
    pub rows: Range<usize>,
    pub anchor: Anchor,
    /// the diff has other lines at its numbers now: what they were
    pub changed: Option<String>,
}

/// Where a ref is in the diff: its file, and the hunk with its lines when they're in one, by the new side's
/// numbers, the old side's for a deleted file. A path can be the worktree's absolute one. With the lines as
/// they read when the ref was written, `saved`, they're found by what they say, nearest the ref's numbers,
/// and kept as they were once they're gone. None when the file isn't in the diff.
pub fn find_ref<'a>(files: &'a [DiffFile], r: &Ref, saved: Option<&str>) -> Option<Found<'a>> {
    let path = r.path.strip_prefix("./").unwrap_or(&r.path);
    let file = files
        .iter()
        .find(|f| f.new_path == path || f.old_path == path || path.ends_with(&format!("/{}", display_path(f))))?;
    let side = if file.status == FileStatus::Deleted {
        Side::Old
    } else {
        Side::New
    };
    let by_number = numbered(file, side, r);
    let span = match saved {
        None => by_number.clone(),
        Some(s) => by_saved(file, side, r, &s.split('\n').collect::<Vec<_>>()),
    };
    if let Some(span) = span {
        let hunk = file.hunks.iter().find(|h| h.id == span.hunk)?;
        let from = (span.start as usize).saturating_sub(CONTEXT);
        let to = (span.end as usize + CONTEXT + 1).min(hunk.lines.len());
        let anchor = Anchor {
            hunk: Some(span.hunk.clone()),
            start: Some(span.start),
            end: Some(span.end),
            side: span.side,
            path: display_path(file).into(),
            label: span_label(hunk, &span),
            code: span_lines(hunk, &span)
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        };
        return Some(Found {
            file,
            hunk: Some(hunk),
            span: Some(span),
            rows: from.min(to)..to,
            anchor,
            changed: None,
        });
    }
    Some(Found {
        file,
        hunk: None,
        span: None,
        rows: 0..0,
        anchor: Anchor {
            hunk: None,
            start: None,
            end: None,
            side: None,
            path: display_path(file).into(),
            label: "whole file".into(),
            code: String::new(),
        },
        changed: by_number.and(saved.map(str::to_string)),
    })
}

fn number(l: &DiffLine, side: Side) -> Option<u32> {
    match side {
        Side::Old => l.old,
        Side::New => l.new,
    }
}

/// the span of the lines numbered as the ref says, in the first hunk that has any
fn numbered(file: &DiffFile, side: Side, r: &Ref) -> Option<LineSpan> {
    file.hunks.iter().find_map(|hunk| {
        let at: Vec<usize> = (hunk.lines.iter().enumerate())
            .filter(|(_, l)| number(l, side).is_some_and(|n| n >= r.start && n <= r.end))
            .map(|(i, _)| i)
            .collect();
        Some(LineSpan {
            hunk: hunk.id.clone(),
            start: *at.first()? as u32,
            end: *at.last()? as u32,
            side: Some(side),
        })
    })
}

/// the span of lines reading as `want`, the one nearest the ref's numbers
fn by_saved(file: &DiffFile, side: Side, r: &Ref, want: &[&str]) -> Option<LineSpan> {
    let mut best: Option<(LineSpan, u32)> = None;
    for hunk in &file.hunks {
        // the side's own lines, the other side's are skipped over
        let own: Vec<usize> = (0..hunk.lines.len())
            .filter(|&i| number(&hunk.lines[i], side).is_some())
            .collect();
        for k in 0..(own.len() + 1).saturating_sub(want.len()) {
            if !want.iter().enumerate().all(|(j, t)| hunk.lines[own[k + j]].text == *t) {
                continue;
            }
            let off = number(&hunk.lines[own[k]], side).unwrap_or(0).abs_diff(r.start);
            if best.as_ref().is_none_or(|b| off < b.1) {
                let span = LineSpan {
                    hunk: hunk.id.clone(),
                    start: own[k] as u32,
                    end: own[k + want.len().max(1) - 1] as u32,
                    side: Some(side),
                };
                best = Some((span, off));
            }
        }
    }
    best.map(|b| b.0)
}

/// A ref's path from the root of `repo`, None for a path outside it. An absolute one is the worktree's own.
pub fn path_in(repo: &str, path: &str) -> Option<String> {
    if !path.starts_with('/') {
        return Some(path.strip_prefix("./").unwrap_or(path).into());
    }
    path.strip_prefix(&format!("{repo}/")).map(str::to_string)
}

/// A file read whole as a diff of one hunk that changes nothing, to find a ref in it as in one.
pub fn whole_as_diff(path: &str, file: &WholeFile) -> DiffFile {
    let lines: Vec<DiffLine> = (file.text.iter().enumerate())
        .map(|(i, text)| DiffLine {
            kind: LineKind::Ctx,
            text: text.clone(),
            old: Some(i as u32 + 1),
            new: Some(i as u32 + 1),
            no_newline: false,
            tokens: file.tokens.get(i).cloned().unwrap_or_default(),
            spans: None,
            reformatted: false,
        })
        .collect();
    let n = lines.len() as u32;
    DiffFile {
        id: path.into(),
        old_path: path.into(),
        new_path: path.into(),
        status: FileStatus::Modified,
        binary: false,
        hunks: vec![Hunk {
            id: format!("whole:{path}"),
            header: String::new(),
            section: String::new(),
            old_start: 1,
            old_lines: n,
            new_start: 1,
            new_lines: n,
            lines,
        }],
        additions: 0,
        deletions: 0,
        language: None,
        changes: None,
    }
}

/// Each path by as few of its last segments as tell it apart from the others: its file's name, unless
/// another path has a file of that name.
pub fn short_names(paths: &[&str]) -> HashMap<String, String> {
    let mut unique: Vec<&str> = Vec::new();
    for p in paths {
        if !unique.contains(p) {
            unique.push(p);
        }
    }
    let split: Vec<Vec<&str>> = unique.iter().map(|p| p.split('/').collect()).collect();
    let tail = |parts: &[&str], n: usize| parts[parts.len().saturating_sub(n)..].join("/");
    (unique.iter().enumerate())
        .map(|(i, path)| {
            let mut n = 1;
            while n < split[i].len()
                && split
                    .iter()
                    .enumerate()
                    .any(|(j, o)| j != i && tail(o, n) == tail(&split[i], n))
            {
                n += 1;
            }
            (path.to_string(), tail(&split[i], n))
        })
        .collect()
}

#[cfg(test)]
mod tests;
