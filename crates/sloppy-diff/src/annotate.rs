//! owner: D3a-WP8 — 30 §6.7 D3a-R70..R78 (port of changes.ts)
//!
//! Finds what actually changed inside the lines git reports as changed: `spans` for the new pieces of a line,
//! `reformatted` where nothing is new. Offsets are bytes (the old app used UTF-16 units).

use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::js::{is_js_space, js_trim};
use sloppy_core::types::{ChangeMode, ChangeSummary, DiffFile, DiffLine, FileChanges, LineKind};

use crate::highlight::{Language, TokenType, detect_language, token_ranges};
use crate::path::is_generated;

/// Beyond this many comparisons a block keeps whole-line highlighting.
const MAX_CELLS: usize = 2_500_000;
/// JS `\s` (R60): Unicode White_Space without U+0085, plus U+FEFF. Rust's `\s` differs on both.
const S: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"[\p{{L}}\p{{N}}_$]+|[^{S}\p{{L}}\p{{N}}_$]")).unwrap());
// inside strings the spaces count too, `"a  b"` isn't `"a b"`
static WORD_OR_SPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"[\p{{L}}\p{{N}}_$]+|[{S}]+|[^{S}\p{{L}}\p{{N}}_$]")).unwrap());

/// Indentation carries meaning here, so re-indenting is a real change.
const INDENT_SENSITIVE: [Language; 3] = [Language::Python, Language::Yaml, Language::Markdown];
/// Token types whose inner whitespace is part of the value.
const VERBATIM: [TokenType; 3] = [TokenType::String, TokenType::Template, TokenType::Regex];
/// Where whitespace between tokens can change what code does.
const WHITESPACE_MATTERS: [Language; 4] = [Language::Bash, Language::Markdown, Language::Python, Language::Yaml];

/// Fills `spans` and `reformatted` (token LCS, reformat-only detection).
pub fn annotate_changes(files: &mut [DiffFile], mode: ChangeMode) -> ChangeSummary {
    let mut summary = ChangeSummary {
        mode,
        formatting_only: 0,
    };
    if mode == ChangeMode::Lines {
        return summary;
    }
    // lockfiles and the like are noise, comparing their tokens says nothing
    for file in files
        .iter_mut()
        .filter(|f| !f.binary && !f.hunks.is_empty() && !is_generated(f))
    {
        let lang = detect_language(&file.new_path);
        for hunk in &mut file.hunks {
            for (dels, adds) in blocks(&hunk.lines) {
                // a block that only adds or only removes has nothing to compare
                if !dels.is_empty() && !adds.is_empty() {
                    compare(&mut hunk.lines, &dels, &adds, lang);
                }
            }
        }
        let formatting_only = only_whitespace(file, lang);
        // a reformatted file has nothing new anywhere, even where blocks didn't line up
        if formatting_only {
            for line in file
                .hunks
                .iter_mut()
                .flat_map(|h| &mut h.lines)
                .filter(|l| l.kind != LineKind::Ctx)
            {
                settle(line, vec![]);
            }
            summary.formatting_only += 1;
        }
        file.changes = Some(FileChanges { formatting_only });
    }
    summary
}

struct Piece {
    start: usize,
    end: usize,
    text: String,
}

/// R71: runs of consecutive changed lines, as (dels, adds) indices into `lines`.
fn blocks(lines: &[DiffLine]) -> Vec<(Vec<usize>, Vec<usize>)> {
    let mut out: Vec<(Vec<usize>, Vec<usize>)> = vec![];
    let mut open = false;
    for (i, line) in lines.iter().enumerate() {
        if line.kind == LineKind::Ctx {
            open = false;
            continue;
        }
        if !open {
            out.push((vec![], vec![]));
            open = true;
        }
        let block = out.last_mut().expect("just pushed");
        if line.kind == LineKind::Del {
            &mut block.0
        } else {
            &mut block.1
        }
        .push(i);
    }
    out
}

/// R72: compares the tokens of removed lines against added lines and settles both.
fn compare(lines: &mut [DiffLine], dels: &[usize], adds: &[usize], lang: Option<Language>) {
    let indent = lang.is_some_and(|l| INDENT_SENSITIVE.contains(&l));
    let texts = |idx: &[usize]| -> Vec<String> { idx.iter().map(|&i| lines[i].text.clone()).collect() };
    let (ta, tb) = (texts(dels), texts(adds));
    let a = pieces(&ta, lang, indent);
    let b = pieces(&tb, lang, indent);
    let (ma, mb) = lcs_match(&a, &b);
    let la = line_of(&ta, &a);
    let lb = line_of(&tb, &b);
    let full_a = complete(ta.len(), &la, &ma);
    let full_b = complete(tb.len(), &lb, &mb);
    let spans_a = assign(&ta, &a, &la, &ma, &lb, &full_b);
    let spans_b = assign(&tb, &b, &lb, &mb, &la, &full_a);
    for (idx, spans) in dels.iter().zip(spans_a).chain(adds.iter().zip(spans_b)) {
        settle(&mut lines[*idx], spans);
    }
}

/// R73: twinkleplop's tokens, with tokens holding whitespace split into words; `indent` adds each line's
/// indentation as a piece of its own.
fn pieces<T: AsRef<str>>(lines: &[T], lang: Option<Language>, indent: bool) -> Vec<Piece> {
    let text = lines.iter().map(AsRef::as_ref).collect::<Vec<_>>().join("\n");
    let ranges = lang.and_then(|l| token_ranges(l, &text).ok()).unwrap_or_default();

    let mut out = vec![];
    let words = |out: &mut Vec<Piece>, start: usize, end: usize, re: &Regex| {
        for m in re.find_iter(&text[start..end]) {
            let at = start + m.start();
            out.push(Piece {
                start: at,
                end: at + m.len(),
                text: m.as_str().to_string(),
            });
        }
    };
    let mut pos = 0;
    for (start, end, ty) in ranges {
        if start < pos {
            continue;
        }
        words(&mut out, pos, start, &WORD);
        let token = &text[start..end];
        if token.chars().any(is_js_space) {
            words(
                &mut out,
                start,
                end,
                if VERBATIM.contains(&ty) { &WORD_OR_SPACE } else { &WORD },
            );
        } else if !token.is_empty() {
            out.push(Piece {
                start,
                end,
                text: token.to_string(),
            });
        }
        pos = end;
    }
    words(&mut out, pos, text.len(), &WORD);

    if indent {
        let mut offset = 0;
        for line in lines.iter().map(AsRef::as_ref) {
            let width = line.len() - line.trim_start_matches(is_js_space).len();
            // can't equal a real token, and an unindented line has one too
            out.push(Piece {
                start: offset,
                end: offset + width,
                text: format!("\0{}", &line[..width]),
            });
            offset += line.len() + 1;
        }
        out.sort_by_key(|p| (p.start, p.end));
    }
    out
}

/// R75: the line each piece sits on.
fn line_of(lines: &[String], pieces: &[Piece]) -> Vec<usize> {
    let mut li = 0;
    let mut next = lines[0].len() + 1;
    pieces
        .iter()
        .map(|p| {
            while li + 1 < lines.len() && p.start >= next {
                li += 1;
                next += lines[li].len() + 1;
            }
            li
        })
        .collect()
}

/// R75: which lines have every piece matched.
fn complete(count: usize, line: &[usize], partner: &[Option<usize>]) -> Vec<bool> {
    let mut full = vec![true; count];
    for (i, p) in partner.iter().enumerate() {
        if p.is_none() {
            full[line[i]] = false;
        }
    }
    full
}

/// R74: longest common subsequence of two piece lists, as each piece's partner on the other side.
fn lcs_match(a: &[Piece], b: &[Piece]) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let mut ma = vec![None; a.len()];
    let mut mb = vec![None; b.len()];
    let mut pair = |i: usize, j: usize| {
        ma[i] = Some(j);
        mb[j] = Some(i);
    };
    let eq = |i: usize, j: usize| a[i].text == b[j].text;

    let mut s = 0;
    while s < a.len() && s < b.len() && eq(s, s) {
        pair(s, s);
        s += 1;
    }
    let (mut ea, mut eb) = (a.len(), b.len());
    while ea > s && eb > s && eq(ea - 1, eb - 1) {
        ea -= 1;
        eb -= 1;
        pair(ea, eb);
    }

    let (n, m) = (ea - s, eb - s);
    if n == 0 || m == 0 || n.saturating_mul(m) > MAX_CELLS {
        return (ma, mb);
    }
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if eq(s + i, s + j) {
                dp[(i + 1) * w + j + 1] + 1
            } else {
                dp[(i + 1) * w + j].max(dp[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if eq(s + i, s + j) {
            pair(s + i, s + j);
            i += 1;
            j += 1;
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            // ties advance `a`
            i += 1;
        } else {
            j += 1;
        }
    }
    (ma, mb)
}

/// R76: turns pieces (block offsets) into per-line spans. A line matched against several lines of the other side
/// is a re-wrap when those lines matched completely too; otherwise only its main counterpart counts.
fn assign(
    lines: &[String],
    pieces: &[Piece],
    line: &[usize],
    partner: &[Option<usize>],
    other_line: &[usize],
    other_full: &[bool],
) -> Vec<Vec<(usize, usize)>> {
    let mut starts = Vec::with_capacity(lines.len());
    let mut offset = 0;
    for l in lines {
        starts.push(offset);
        offset += l.len() + 1;
    }

    // per line, how many of its pieces match each line on the other side, in insertion order
    let mut counts: Vec<Vec<(usize, u32)>> = vec![vec![]; lines.len()];
    for (i, p) in partner.iter().enumerate() {
        let Some(p) = *p else { continue };
        let other = other_line[p];
        let c = &mut counts[line[i]];
        match c.iter_mut().find(|(o, _)| *o == other) {
            Some((_, n)) => *n += 1,
            None => c.push((other, 1)),
        }
    }
    let main: Vec<Option<usize>> = counts
        .iter()
        .map(|c| {
            if c.len() < 2 || c.iter().all(|&(o, _)| other_full[o]) {
                return None;
            }
            // the first maximum wins ties
            c.iter()
                .fold(None, |best: Option<(usize, u32)>, &(o, n)| match best {
                    Some((_, bn)) if n <= bn => best,
                    _ => Some((o, n)),
                })
                .map(|(o, _)| o)
        })
        .collect();

    let mut spans = vec![vec![]; lines.len()];
    for (i, piece) in pieces.iter().enumerate() {
        let li = line[i];
        let elsewhere = |p: usize| main[li].is_some_and(|m| other_line[p] != m);
        // a space run inside a multi-line string crosses the line break; only its part on this line counts
        let end = piece.end.min(starts[li] + lines[li].len());
        if partner[i].is_none_or(elsewhere) {
            spans[li].push((piece.start - starts[li], end - starts[li]));
        }
    }
    spans
}

/// R77: every hunk reads the same before and after, token for token; context lines count.
fn only_whitespace(file: &DiffFile, lang: Option<Language>) -> bool {
    let Some(lang) = lang.filter(|l| !WHITESPACE_MATTERS.contains(l)) else {
        return false;
    };
    file.hunks.iter().all(|hunk| {
        let side = |skip: LineKind| -> Vec<&str> {
            hunk.lines
                .iter()
                .filter(|l| l.kind != skip)
                .map(|l| l.text.as_str())
                .collect()
        };
        let (before, after) = (side(LineKind::Add), side(LineKind::Del));
        if before.is_empty() || after.is_empty() {
            return false;
        }
        let (a, b) = (pieces(&before, Some(lang), false), pieces(&after, Some(lang), false));
        a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.text == y.text)
    })
}

/// R78: nothing new means reformatted, everything new needs no spans, anything in between keeps its spans,
/// merged across whitespace.
fn settle(line: &mut DiffLine, mut spans: Vec<(usize, usize)>) {
    let text = line.text.as_str();
    line.spans = None;
    if js_trim(text).is_empty() {
        return;
    }
    spans.sort_by_key(|s| s.0);
    let mut merged: Vec<(usize, usize)> = vec![];
    for (start, end) in spans {
        match merged.last_mut() {
            // `text.slice(last.end, start)`: empty when they overlap
            Some(last) if last.1 >= start || js_trim(&text[last.1..start]).is_empty() => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    if merged.is_empty() {
        line.reformatted = true;
        return;
    }
    let visible = |s: &str| s.chars().filter(|&c| !is_js_space(c)).count();
    let covered: usize = merged.iter().map(|&(s, e)| visible(&text[s..e])).sum();
    if covered < visible(text) {
        line.spans = Some(merged.into_iter().map(|(s, e)| (s as u32, e as u32)).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hand-written JS `\s` class agrees with `is_js_space` on every char.
    #[test]
    fn s_class_is_js_space() {
        let re = Regex::new(&format!("^[{S}]$")).unwrap();
        for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
            assert_eq!(
                re.is_match(c.encode_utf8(&mut [0; 4])),
                is_js_space(c),
                "U+{:04X}",
                c as u32
            );
        }
    }

    #[test]
    fn lcs_ties_advance_a() {
        let p = |t: &[&str]| -> Vec<Piece> {
            t.iter()
                .map(|t| Piece {
                    start: 0,
                    end: 0,
                    text: t.to_string(),
                })
                .collect()
        };
        // a = [x, y], b = [y, x]: one match either way; ties advance `a`, so `y` pairs
        let (ma, mb) = lcs_match(&p(&["q", "x", "y", "r"]), &p(&["s", "y", "x", "t"]));
        assert_eq!(
            (ma, mb),
            (vec![None, None, Some(1), None], vec![None, Some(2), None, None])
        );
    }
}
