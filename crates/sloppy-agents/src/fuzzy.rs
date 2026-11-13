//! owner: D8-WP8 — 80 §6.8 R77: fzf port
//! fzf's matching (github.com/junegunn/fzf, src/algo/algo.go and src/pattern.go, MIT, © Junegunn Choi),
//! ported line for line from the old `fuzzy.ts`: V2 for fuzzy terms, plus the exact kinds and the
//! extended query syntax. Positions are char indexes (the TS used UTF-16 units; same for BMP text).
//! Left out, as there: the one/two-char fast paths, the greedy fallback, backward search, accent folding.

use std::collections::BTreeSet;

use sloppy_core::js::is_js_space;

const SCORE_MATCH: i32 = 16;
const SCORE_GAP_START: i32 = -3;
const SCORE_GAP_EXTENSION: i32 = -1;
const BONUS_BOUNDARY: i32 = SCORE_MATCH / 2;
const BONUS_NON_WORD: i32 = SCORE_MATCH / 2;
const BONUS_CAMEL_123: i32 = BONUS_BOUNDARY + SCORE_GAP_EXTENSION;
const BONUS_CONSECUTIVE: i32 = -(SCORE_GAP_START + SCORE_GAP_EXTENSION);
const BONUS_FIRST_CHAR_MULTIPLIER: i32 = 2;
const BONUS_BOUNDARY_WHITE: i32 = BONUS_BOUNDARY + 2;
const BONUS_BOUNDARY_DELIMITER: i32 = BONUS_BOUNDARY + 1;

/// A match: the total score and the sorted unique char positions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FzfHit {
    pub score: i32,
    pub positions: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    White,
    NonWord,
    Delimiter,
    Lower,
    Upper,
    Letter,
    Number,
}

fn class_of(c: char) -> Class {
    match c {
        'a'..='z' => Class::Lower,
        'A'..='Z' => Class::Upper,
        '0'..='9' => Class::Number,
        ' ' | '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{A0}' => Class::White,
        '/' | ',' | ':' | ';' | '|' => Class::Delimiter,
        _ if c.is_ascii() => Class::NonWord,
        _ if c.is_lowercase() => Class::Lower,
        _ if c.is_uppercase() => Class::Upper,
        _ if c.is_numeric() => Class::Number,
        _ if c.is_alphabetic() => Class::Letter,
        _ if c.is_whitespace() => Class::White,
        _ => Class::NonWord,
    }
}

fn bonus_for(prev: Class, cls: Class) -> i32 {
    if cls >= Class::NonWord {
        match prev {
            Class::White => return BONUS_BOUNDARY_WHITE,
            Class::Delimiter => return BONUS_BOUNDARY_DELIMITER,
            Class::NonWord => return BONUS_BOUNDARY,
            _ => {}
        }
    }
    if (prev == Class::Lower && cls == Class::Upper) || (prev != Class::Number && cls == Class::Number) {
        return BONUS_CAMEL_123;
    }
    match cls {
        Class::NonWord | Class::Delimiter => BONUS_NON_WORD,
        Class::White => BONUS_BOUNDARY_WHITE,
        _ => 0,
    }
}

fn bonus_at(text: &[char], i: usize) -> i32 {
    if i == 0 {
        BONUS_BOUNDARY_WHITE
    } else {
        bonus_for(class_of(text[i - 1]), class_of(text[i]))
    }
}

/// A char lowercased, kept as it is where lowercasing would make it more than one.
fn lower(c: char) -> char {
    let mut low = c.to_lowercase();
    match (low.next(), low.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

fn same(c: char, p: char, cs: bool) -> bool {
    c == p || (!cs && lower(c) == p)
}

fn gap(in_gap: bool) -> i32 {
    if in_gap { SCORE_GAP_EXTENSION } else { SCORE_GAP_START }
}

struct Match {
    start: usize,
    end: usize,
    score: i32,
    /// the matched chars, in order
    positions: Vec<usize>,
}

impl Match {
    /// Every char of `[start, end)` matched.
    fn span(start: usize, end: usize, score: i32) -> Self {
        Match {
            start,
            end,
            score,
            positions: (start..end).collect(),
        }
    }
}

/// Where the pattern could match at all: from just before its first char's first occurrence, for
/// that one's bonus, to after its last char's last. `None` when it can't.
fn scope(text: &[char], pattern: &[char], cs: bool) -> Option<(usize, usize)> {
    let (mut first, mut at, mut last) = (0, 0, 0);
    for (p, &pc) in pattern.iter().enumerate() {
        while at < text.len() && !same(text[at], pc, cs) {
            at += 1;
        }
        if at == text.len() {
            return None;
        }
        if p == 0 && at > 0 {
            first = at - 1;
        }
        last = at;
        at += 1;
    }
    let fin = pattern[pattern.len() - 1];
    let end = (last + 1..text.len())
        .rev()
        .find(|&end| same(text[end], fin, cs))
        .unwrap_or(last);
    Some((first, end + 1))
}

/// fzf's FuzzyMatchV2. `pattern` lowercase unless case-sensitive.
fn fuzzy_match_v2(cs: bool, text: &[char], pattern: &[char]) -> Option<Match> {
    let m = pattern.len();
    if m == 0 {
        return Some(Match::span(0, 0, 0));
    }
    if m > text.len() {
        return None;
    }

    // Phase 1. Where it can match
    let (min_idx, max_idx) = scope(text, pattern, cs)?;
    let n = max_idx - min_idx;

    let mut h0 = vec![0i32; n];
    let mut c0 = vec![0i32; n];
    // the bonus at each position
    let mut b = vec![0i32; n];
    // the first occurrence of each char of the pattern
    let mut f = vec![0usize; m];
    let mut t = text[min_idx..max_idx].to_vec();

    // Phase 2. Bonus for each position, and the first row of scores
    let (mut max_score, mut max_score_pos, mut pidx, mut last_idx) = (0, 0, 0, 0);
    let pchar0 = pattern[0];
    let mut pchar = pattern[0];
    let mut prev_h0 = 0;
    let mut prev_class = Class::White;
    let mut in_gap = false;
    for off in 0..n {
        let mut c = t[off];
        let cls = class_of(c);
        if !cs && cls == Class::Upper {
            c = lower(c);
            t[off] = c;
        }
        let bonus = bonus_for(prev_class, cls);
        b[off] = bonus;
        prev_class = cls;

        if c == pchar {
            if pidx < m {
                f[pidx] = off;
                pidx += 1;
                pchar = pattern[pidx.min(m - 1)];
            }
            last_idx = off;
        }

        if c == pchar0 {
            let score = SCORE_MATCH + bonus * BONUS_FIRST_CHAR_MULTIPLIER;
            h0[off] = score;
            c0[off] = 1;
            if m == 1 && score > max_score {
                max_score = score;
                max_score_pos = off;
                if bonus >= BONUS_BOUNDARY {
                    break;
                }
            }
            in_gap = false;
        } else {
            h0[off] = (prev_h0 + gap(in_gap)).max(0);
            c0[off] = 0;
            in_gap = true;
        }
        prev_h0 = h0[off];
    }
    if pidx != m {
        return None;
    }
    if m == 1 {
        let at = min_idx + max_score_pos;
        return Some(Match {
            start: at,
            end: at + 1,
            score: max_score,
            positions: vec![at],
        });
    }

    // Phase 3. The score matrix, one row per char of the pattern. Unlike Smith-Waterman, no char
    // may be left out
    let f0 = f[0];
    let width = last_idx - f0 + 1;
    let mut h = vec![0i32; width * m];
    h[..width].copy_from_slice(&h0[f0..=last_idx]);
    // how long a run of matches ends at each position
    let mut cc = vec![0i32; width * m];
    cc[..width].copy_from_slice(&c0[f0..=last_idx]);

    for row in 1..m {
        let fr = f[row];
        let p = pattern[row];
        let base = row * width;
        in_gap = false;
        h[base + fr - f0 - 1] = 0;
        for col in fr..=last_idx {
            let o = col - f0;
            let mut s1 = 0;
            let mut consecutive = 0;
            let s2 = h[base + o - 1] + gap(in_gap);
            if p == t[col] {
                s1 = h[base - width + o - 1] + SCORE_MATCH;
                let mut bb = b[col];
                consecutive = cc[base - width + o - 1] + 1;
                if consecutive > 1 {
                    let fb = b[col + 1 - consecutive as usize];
                    // a boundary breaks the run
                    if bb >= BONUS_BOUNDARY && bb > fb {
                        consecutive = 1;
                    } else {
                        bb = bb.max(BONUS_CONSECUTIVE).max(fb);
                    }
                }
                if s1 + bb < s2 {
                    s1 += b[col];
                    consecutive = 0;
                } else {
                    s1 += bb;
                }
            }
            cc[base + o] = consecutive;
            in_gap = s1 < s2;
            let score = s1.max(s2).max(0);
            if row == m - 1 && score > max_score {
                max_score = score;
                max_score_pos = col;
            }
            h[base + o] = score;
        }
    }

    // Phase 4. Back through the matrix for the positions
    let mut positions = Vec::with_capacity(m);
    let (mut i, mut j) = (m - 1, max_score_pos);
    let mut prefer_match = true;
    loop {
        let ii = i * width;
        let j0 = j - f0;
        let s = h[ii + j0];
        let s1 = if i > 0 && j >= f[i] { h[ii - width + j0 - 1] } else { 0 };
        let s2 = if j > f[i] { h[ii + j0 - 1] } else { 0 };
        let row = i;
        if s > s1 && (s > s2 || (s == s2 && prefer_match)) {
            positions.push(j + min_idx);
            if i == 0 {
                break;
            }
            i -= 1;
        }
        // the row below is only written from column f[row + 1]
        prefer_match =
            cc[ii + j0] > 1 || (row + 1 < m && j < last_idx && j + 1 >= f[row + 1] && cc[ii + width + j0 + 1] > 0);
        j -= 1;
    }
    positions.reverse();
    Some(Match {
        start: min_idx + j,
        end: min_idx + max_score_pos + 1,
        score: max_score,
        positions,
    })
}

/// fzf's score of the pattern matched at exactly `[start, end)`, for its exact kinds of match.
fn calculate_score(cs: bool, text: &[char], pattern: &[char], start: usize, end: usize) -> i32 {
    let (mut pidx, mut score, mut in_gap, mut consecutive, mut first_bonus) = (0, 0, false, 0, 0);
    let mut prev_class = if start > 0 {
        class_of(text[start - 1])
    } else {
        Class::White
    };
    for &tc in &text[start..end] {
        let cls = class_of(tc);
        let c = if cs { tc } else { lower(tc) };
        if pattern.get(pidx) == Some(&c) {
            score += SCORE_MATCH;
            let mut bonus = bonus_for(prev_class, cls);
            if consecutive == 0 {
                first_bonus = bonus;
            } else {
                if bonus >= BONUS_BOUNDARY && bonus > first_bonus {
                    first_bonus = bonus;
                }
                bonus = bonus.max(first_bonus).max(BONUS_CONSECUTIVE);
            }
            score += if pidx == 0 {
                bonus * BONUS_FIRST_CHAR_MULTIPLIER
            } else {
                bonus
            };
            in_gap = false;
            consecutive += 1;
            pidx += 1;
        } else {
            score += gap(in_gap);
            in_gap = true;
            consecutive = 0;
            first_bonus = 0;
        }
        prev_class = cls;
    }
    score
}

/// fzf's ExactMatchNaive, or ExactMatchBoundary with `boundary`: the occurrence at the best boundary.
fn exact_match(cs: bool, text: &[char], pattern: &[char], boundary: bool) -> Option<Match> {
    let (m, n) = (pattern.len(), text.len());
    if m == 0 {
        return Some(Match::span(0, 0, 0));
    }
    if n < m {
        return None;
    }
    scope(text, pattern, cs)?;

    // for simplicity, only the bonus at the first char counts, as fzf has it
    let (mut pidx, mut best_pos, mut bonus, mut boundary_bonus, mut best_bonus) = (0, None, 0, 0, -1);
    let mut index = 0;
    while index < n {
        let mut ok = same(text[index], pattern[pidx], cs);
        if ok {
            if pidx == 0 {
                bonus = bonus_at(text, index);
            }
            if boundary {
                if pidx == 0 {
                    boundary_bonus = bonus;
                }
                ok = boundary_bonus >= BONUS_BOUNDARY;
                if ok && pidx == 0 {
                    ok = index == 0 || class_of(text[index - 1]) <= Class::Delimiter;
                }
                if ok && pidx == m - 1 {
                    ok = index == n - 1 || class_of(text[index + 1]) <= Class::Delimiter;
                }
            }
        }
        if ok {
            pidx += 1;
            if pidx == m {
                if bonus > best_bonus {
                    best_pos = Some(index);
                    best_bonus = bonus;
                }
                if bonus >= BONUS_BOUNDARY {
                    break;
                }
                index -= pidx - 1;
                pidx = 0;
                bonus = 0;
            }
        } else {
            index -= pidx;
            pidx = 0;
            bonus = 0;
        }
        index += 1;
    }
    let best_pos = best_pos?;
    let (start, end) = (best_pos + 1 - m, best_pos + 1);
    let score = if boundary {
        // underscores rank below the other kinds of boundary
        let mut score = bonus;
        let mut deduct = bonus - BONUS_BOUNDARY + 1;
        if start > 0 && text[start - 1] == '_' {
            score -= deduct + 1;
            deduct = 1;
        }
        if end < n && text[end] == '_' {
            score -= deduct;
        }
        // a base, so it can compete with the other kinds of match, e.g. 'foo' | bar
        score + SCORE_MATCH * m as i32 + BONUS_BOUNDARY_WHITE * (m as i32 + 1)
    } else {
        calculate_score(cs, text, pattern, start, end)
    };
    Some(Match::span(start, end, score))
}

fn leading(text: &[char]) -> usize {
    text.iter().take_while(|&&c| is_js_space(c)).count()
}

fn trailing(text: &[char]) -> usize {
    text.iter().rev().take_while(|&&c| is_js_space(c)).count()
}

fn matches_at(cs: bool, text: &[char], pattern: &[char], at: usize) -> bool {
    pattern
        .iter()
        .zip(&text[at..])
        .all(|(&p, &c)| (if cs { c } else { lower(c) }) == p)
}

/// fzf's PrefixMatch, after the text's leading whitespace unless the pattern starts with some.
fn prefix_match(cs: bool, text: &[char], pattern: &[char]) -> Option<Match> {
    let m = pattern.len();
    if m == 0 {
        return Some(Match::span(0, 0, 0));
    }
    let trimmed = if is_js_space(pattern[0]) { 0 } else { leading(text) };
    if text.len() - trimmed < m || !matches_at(cs, text, pattern, trimmed) {
        return None;
    }
    let score = calculate_score(cs, text, pattern, trimmed, trimmed + m);
    Some(Match::span(trimmed, trimmed + m, score))
}

/// fzf's SuffixMatch, before the text's trailing whitespace unless the pattern ends with some.
fn suffix_match(cs: bool, text: &[char], pattern: &[char]) -> Option<Match> {
    let m = pattern.len();
    let trimmed = text.len()
        - if m == 0 || !is_js_space(pattern[m - 1]) {
            trailing(text)
        } else {
            0
        };
    if m == 0 {
        return Some(Match::span(trimmed, trimmed, 0));
    }
    let start = trimmed.checked_sub(m).filter(|&s| matches_at(cs, text, pattern, s))?;
    let score = calculate_score(cs, text, pattern, start, trimmed);
    Some(Match::span(start, trimmed, score))
}

/// fzf's EqualMatch: all of the text, whitespace around it aside.
fn equal_match(cs: bool, text: &[char], pattern: &[char]) -> Option<Match> {
    let m = pattern.len();
    if m == 0 {
        return None;
    }
    let start = if is_js_space(pattern[0]) { 0 } else { leading(text) };
    let end = text.len() - if is_js_space(pattern[m - 1]) { 0 } else { trailing(text) };
    if end < start || end - start != m || !matches_at(cs, text, pattern, start) {
        return None;
    }
    let score =
        (SCORE_MATCH + BONUS_BOUNDARY_WHITE) * m as i32 + (BONUS_FIRST_CHAR_MULTIPLIER - 1) * BONUS_BOUNDARY_WHITE;
    Some(Match::span(start, start + m, score))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Fuzzy,
    Exact,
    Boundary,
    Prefix,
    Suffix,
    Equal,
}

struct Term {
    kind: Kind,
    /// matches when the text doesn't
    inverse: bool,
    text: Vec<char>,
    case_sensitive: bool,
}

impl Term {
    fn find(&self, text: &[char]) -> Option<Match> {
        let (cs, p) = (self.case_sensitive, &self.text[..]);
        match self.kind {
            Kind::Fuzzy => fuzzy_match_v2(cs, text, p),
            Kind::Exact => exact_match(cs, text, p, false),
            Kind::Boundary => exact_match(cs, text, p, true),
            Kind::Prefix => prefix_match(cs, text, p),
            Kind::Suffix => suffix_match(cs, text, p),
            Kind::Equal => equal_match(cs, text, p),
        }
    }
}

/// fzf's parseTerms: the query's terms, each set of them one that has to match, any one of it.
fn parse_query(query: &str) -> Vec<Vec<Term>> {
    let query = query.replace("\\ ", "\t");
    let mut sets = Vec::new();
    let mut set: Vec<Term> = Vec::new();
    let (mut switch_set, mut after_bar) = (false, false);
    // JS `split(/ +/)`: no empty tokens in between, and the ones at the ends do nothing
    for token in query.split(' ').filter(|t| !t.is_empty()) {
        let token = token.replace('\t', " ");
        let lowered = token.to_lowercase();
        // smart case
        let case_sensitive = token != lowered;
        let token = if case_sensitive { token } else { lowered };

        if !set.is_empty() && !after_bar && token == "|" {
            switch_set = false;
            after_bar = true;
            continue;
        }
        after_bar = false;

        let (mut kind, mut inverse, mut text) = (Kind::Fuzzy, false, token.as_str());
        if let Some(rest) = text.strip_prefix('!') {
            inverse = true;
            kind = Kind::Exact;
            text = rest;
        }
        if text != "$"
            && let Some(rest) = text.strip_suffix('$')
        {
            kind = Kind::Suffix;
            text = rest;
        }
        if text.chars().count() > 2 && text.starts_with('\'') && text.ends_with('\'') {
            kind = Kind::Boundary;
            text = &text[1..text.len() - 1];
        } else if let Some(rest) = text.strip_prefix('\'') {
            // flips exactness
            kind = if inverse { Kind::Fuzzy } else { Kind::Exact };
            text = rest;
        } else if let Some(rest) = text.strip_prefix('^') {
            kind = if kind == Kind::Suffix {
                Kind::Equal
            } else {
                Kind::Prefix
            };
            text = rest;
        }

        if !text.is_empty() {
            if switch_set {
                sets.push(std::mem::take(&mut set));
            }
            set.push(Term {
                kind,
                inverse,
                text: text.chars().collect(),
                case_sensitive,
            });
            switch_set = true;
        }
    }
    if !set.is_empty() {
        sets.push(set);
    }
    sets
}

/// R77: parse `query` (fzf's extended syntax) once; the matcher gives `None` when `text` fails it.
/// The score is the total of the terms' scores; an empty query matches everything, scoring 0.
pub fn fzf(query: &str) -> impl Fn(&str) -> Option<FzfHit> {
    let sets = parse_query(query);
    move |text: &str| {
        let text: Vec<char> = text.chars().collect();
        let mut total = 0;
        let mut positions = BTreeSet::new();
        for set in &sets {
            let (mut matched, mut score) = (false, 0);
            for term in set {
                match term.find(&text) {
                    Some(_) if term.inverse => continue,
                    Some(found) => {
                        score = found.score;
                        positions.extend(found.positions);
                        matched = true;
                        break;
                    }
                    None if term.inverse => {
                        score = 0;
                        matched = true;
                    }
                    None => {}
                }
            }
            if !matched {
                return None;
            }
            total += score;
        }
        Some(FzfHit {
            score: total,
            positions: positions.into_iter().collect(),
        })
    }
}

/// 80 §9.5: fzf's own `algo_test.go` cases, as the old `fuzzy.test.ts` ran them.
#[cfg(test)]
mod tests;
