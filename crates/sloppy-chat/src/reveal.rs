//! owner: D5-WP5 — 50 §6.8 R90–R95: Reveal, start_reveal, advance, stable_length, blocks
//! Positions are byte offsets on char boundaries; budgets are spent in chars (JS counted UTF-16 units, 50 §12.13c).

use std::sync::LazyLock;

use pulldown_cmark::{Event, Options, Parser};
use regex::Regex;

/// chars/s, the slowest pace
pub const BASE: f64 = 90.0;
/// chars/s, the fastest while streaming
pub const CEILING: f64 = 900.0;
/// s, the target time to clear the backlog
pub const CATCH_UP: f64 = 1.5;
pub const EASE: f64 = 0.6;
/// s, time to show what is left once the stream ends
pub const FLUSH: f64 = 0.25;
/// s, the longest a frame counts for
pub const MAX_FRAME: f64 = 0.05;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reveal {
    pub source: String,
    /// byte offset, on a char boundary
    pub shown: usize,
    pub rate: f64,
    pub carry: f64,
    pub idle: bool,
}

/// D5-R90.
pub fn start_reveal(source: &str, finished: bool) -> Reveal {
    Reveal {
        source: source.into(),
        shown: if finished { source.len() } else { 0 },
        rate: BASE,
        carry: 0.0,
        idle: finished,
    }
}

/// D5-R91. The old defaults: `ms` = one frame, `reduced` = false.
pub fn advance(r: &Reveal, source: &str, streaming: bool, ms: f64, reduced: bool) -> Reveal {
    let mut shown = r.shown.min(r.source.len());
    if !source.starts_with(&r.source[..shown]) {
        shown = if streaming { 0 } else { source.len() };
    }
    let limit = if streaming { stable_length(source) } else { source.len() };
    let done = |shown, rate, carry, idle| Reveal {
        source: source.into(),
        shown,
        rate,
        carry,
        idle,
    };

    if reduced {
        while let Some(next) = next_stop(source, shown, streaming, limit) {
            shown = next;
        }
        return done(shown, r.rate, 0.0, true);
    }

    let dt = (ms / 1000.0).min(MAX_FRAME);
    let backlog = limit.saturating_sub(shown) as f64;
    let mut rate = r.rate;
    if streaming {
        let aim = CEILING.min(BASE.max(backlog / CATCH_UP));
        rate += (aim - rate) * (dt / EASE).min(1.0);
    } else {
        rate = rate.max(backlog / FLUSH);
    }
    let mut budget = r.carry + rate * dt;
    let mut next = next_stop(source, shown, streaming, limit);
    while let Some(n) = next {
        let cost = source[shown..n].chars().count() as f64;
        if cost > budget {
            break;
        }
        budget -= cost;
        shown = n;
        next = next_stop(source, shown, streaming, limit);
    }
    // idle time doesn't save up into a burst, only a piece too big for one frame does
    done(shown, rate, if next.is_none() { 0.0 } else { budget }, next.is_none())
}

fn char_at(s: &str, p: usize) -> Option<char> {
    s.get(p..).and_then(|t| t.chars().next())
}

/// D5-R92: the next place after `from` the reveal can stop at.
fn next_stop(text: &str, from: usize, streaming: bool, limit: usize) -> Option<usize> {
    let mut p = from;
    while p < limit {
        while let Some(c) = char_at(text, p).filter(|c| c.is_whitespace()) {
            p += c.len_utf8();
        }
        while let Some(c) = char_at(text, p).filter(|c| !c.is_whitespace()) {
            p += c.len_utf8();
        }
        while matches!(char_at(text, p), Some(' ' | '\t')) {
            p += 1;
        }
        if char_at(text, p) == Some('\n') {
            p += 1;
        }
        if p > limit {
            return None;
        }
        if !streaming && p == text.len() {
            return Some(p);
        }
        if stable_length(&text[..p]) == p {
            return Some(p);
        }
    }
    None
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap()
}

// JS semantics: `\d` and `\w` are ASCII, `\s` is Unicode whitespace.
static FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(`{3,}|~{3,})([^`]*)$"));
static FENCE_CLOSE: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(`{3,}|~{3,})\s*$"));
static MARKER: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(?:[-*+]|[0-9]{1,9}[.)]|#{1,6}|>)(?:\s|$)"));
static BARE: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(?:[-*+=_]+|[0-9]{1,9}[.)]|#{1,6}|>+)?\s*$"));
static SEPARATOR: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?\s*$"));
static MAYBE_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| re(r"^[\s|:-]*$"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}#{1,6}(\s|$)"));
static TAIL_FENCE: LazyLock<Regex> = LazyLock::new(|| re(r"^ {0,3}(`{2,}|~{2,})"));

/// D5-R93. The old `stableLength(text, end)` is `stable_length(&text[..end])`.
pub fn stable_length(s: &str) -> usize {
    let lines: Vec<&str> = s.split('\n').collect();
    let body = lines.len() - 1;
    let mut at = 0;
    let mut scope = 0;
    let mut fence: Option<(char, usize)> = None;
    let mut table = false;

    for (i, line) in lines[..body].iter().enumerate() {
        let next = at + line.len() + 1;
        if let Some((ch, size)) = fence {
            if let Some(c) = FENCE_CLOSE.captures(line)
                && c[1].starts_with(ch)
                && c[1].len() >= size
            {
                fence = None;
                scope = next;
            }
        } else if let Some(c) = FENCE
            .captures(line)
            .filter(|c| !(c[1].starts_with('`') && c[2].contains('`')))
        {
            fence = Some((c[1].chars().next().unwrap(), c[1].len()));
            table = false;
        } else if line.trim().is_empty() {
            scope = next;
            table = false;
        } else if table || (line.contains('|') && i + 1 < body && SEPARATOR.is_match(lines[i + 1])) {
            table = line.contains('|');
            scope = if table { next } else { at };
        } else if HEADING.is_match(line) {
            scope = next;
        } else if MARKER.is_match(line) {
            scope = at;
        }
        at = next;
    }

    let tail = lines[body];
    if fence.is_some() {
        return at;
    }
    if let Some(header) = body.checked_sub(1).map(|i| lines[i])
        && !table
        && header.contains('|')
        && MAYBE_SEPARATOR.is_match(tail)
    {
        return at - header.len() - 1;
    }
    if table
        || tail.contains('|')
        || TAIL_FENCE.is_match(tail)
        || (tail.contains(|c: char| !c.is_whitespace()) && BARE.is_match(tail))
    {
        return at;
    }
    if MARKER.is_match(tail) {
        scope = at;
    }

    let mut cut = back_to_word(s, s.len());
    if let Some(open) = unclosed(&s[scope..cut]) {
        cut = back_to_word(s, scope + open);
    }
    cut
}

/// Back to just after whitespace, so no word shows in part.
fn back_to_word(s: &str, mut p: usize) -> usize {
    while let Some(c) = s[..p].chars().next_back().filter(|c| !c.is_whitespace()) {
        p -= c.len_utf8();
    }
    p
}

/// Where (byte offset) the first inline construct still open in `seg` starts; None when all are closed.
fn unclosed(seg: &str) -> Option<usize> {
    let cs: Vec<(usize, char)> = seg.char_indices().collect();
    let n = cs.len();
    let at = |i: usize| cs.get(i).map_or(seg.len(), |c| c.0);
    let ch = |i: usize| cs.get(i).map(|c| c.1);
    let run_of = |i: usize| (i..n).take_while(|&j| cs[j].1 == cs[i].1).count();
    let is_w = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // (char, size, index)
    let mut marks: Vec<(char, usize, usize)> = Vec::new();
    let mut brackets: Vec<usize> = Vec::new();
    let earliest = |marks: &[(char, usize, usize)], brackets: &[usize], also: Option<usize>| {
        marks
            .iter()
            .map(|m| m.2)
            .chain(brackets.iter().copied())
            .chain(also)
            .min()
            .map(at)
    };

    let mut i = 0;
    while i < n {
        let c = cs[i].1;
        match c {
            '\\' => i += 2,
            '`' => {
                let size = run_of(i);
                let mut close = i + size;
                while close < n && !(cs[close].1 == '`' && run_of(close) == size) {
                    close += if cs[close].1 == '`' { run_of(close) } else { 1 };
                }
                if close >= n {
                    return earliest(&marks, &brackets, Some(i));
                }
                i = close + size;
            }
            '*' | '_' | '~' => {
                let size = run_of(i);
                let before = if i == 0 { ' ' } else { cs[i - 1].1 };
                let after = ch(i + size).unwrap_or(' ');
                let (mut opens, mut closes) = (!after.is_whitespace(), !before.is_whitespace());
                // snake_case and a lone ~ aren't marks
                if (c == '_' && is_w(before) && is_w(after)) || (c == '~' && size != 2) {
                    (opens, closes) = (false, false);
                }
                let open = closes
                    .then(|| marks.iter().rposition(|m| m.0 == c && m.1 == size))
                    .flatten();
                if let Some(o) = open {
                    marks.remove(o);
                } else if opens {
                    marks.push((c, size, i));
                }
                i += size;
            }
            '[' => {
                brackets.push(i);
                i += 1;
            }
            ']' if !brackets.is_empty() => {
                let open = brackets.pop().unwrap();
                // what follows decides whether it's a link
                if i + 1 >= n {
                    return earliest(&marks, &brackets, Some(open));
                }
                if cs[i + 1].1 == '(' {
                    match (i + 2..n).find(|&j| cs[j].1 == ')') {
                        None => return earliest(&marks, &brackets, Some(open)),
                        Some(close) => i = close + 1,
                    }
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    earliest(&marks, &brackets, None)
}

/// The parser options kit Markdown uses, so source ranges agree with what it renders.
pub(crate) fn md_options() -> Options {
    Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS
}

/// D5-R94: the source of each top-level block.
pub fn blocks(md: &str) -> Vec<String> {
    let lines: Vec<&str> = md.split('\n').collect();
    let line_of = |at: usize| md[..at].bytes().filter(|&b| b == b'\n').count();
    let mut out = Vec::new();
    let mut depth = 0usize;
    for (ev, r) in Parser::new_ext(md, md_options()).into_offset_iter() {
        let top = depth == 0;
        match ev {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth -= 1;
                continue;
            }
            _ => {}
        }
        if top && r.end > r.start {
            let block = lines[line_of(r.start)..=line_of(r.end - 1)].join("\n");
            out.push(block.trim_end_matches('\n').to_string());
        }
    }
    out
}
