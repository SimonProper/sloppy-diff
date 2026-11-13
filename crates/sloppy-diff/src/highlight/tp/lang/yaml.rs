//! owner: D3a-WP4 — 30 §6.6 yaml reclassifiers (`@twinkleplop/yaml@0.1.4` `src/reclassifiers.ts`):
//! classify_scalars (boolean / null / number by the YAML 1.2 core schema + 1.1 booleans), promote_keys.

use super::super::reclass::{Pass, Stream, sym, text};

const BOOLEANS: &[&str] = &[
    "true", "True", "TRUE", "false", "False", "FALSE", "yes", "Yes", "YES", "no", "No", "NO", "on", "On", "ON", "off",
    "Off", "OFF", "y", "Y", "n", "N",
];
const NULLS: &[&str] = &["null", "Null", "NULL", "~"];
const INF_TAILS: &[&str] = &[".inf", ".Inf", ".INF"];
const NAN_VALUES: &[&str] = &[".nan", ".NaN", ".NAN"];

/// A YAML 1.2 core-schema number (`text` as UTF-16 units; anything non-ASCII fails the digit tests).
fn is_number(t: &[u16]) -> bool {
    let n = t.len();
    if n == 0 {
        return false;
    }
    let ch = |i: usize| t[i];
    let signed = ch(0) == b'+' as u16 || ch(0) == b'-' as u16;
    let i = signed as usize;
    if i == n {
        return false;
    }
    if ch(i) == b'.' as u16 {
        let tail = String::from_utf16_lossy(&t[i..]);
        if INF_TAILS.contains(&tail.as_str()) || (!signed && NAN_VALUES.contains(&tail.as_str())) {
            return true;
        }
        return is_float_after_sign(t, i);
    }
    if !signed && ch(i) == b'0' as u16 && i + 1 < n {
        let digits = |ok: fn(u8) -> bool| i + 2 != n && t[i + 2..].iter().all(|&c| c < 128 && ok(c as u8));
        if ch(i + 1) == b'x' as u16 {
            return digits(|c| c.is_ascii_hexdigit());
        }
        if ch(i + 1) == b'o' as u16 {
            return digits(|c| (b'0'..=b'7').contains(&c));
        }
    }
    is_float_after_sign(t, i)
}

/// `digit+ | digit+ . digit* | . digit+`, then an optional exponent, then the end.
fn is_float_after_sign(t: &[u16], start: usize) -> bool {
    let n = t.len();
    let digit = |p: usize| p < n && (b'0' as u16..=b'9' as u16).contains(&t[p]);
    let mut pos = start;
    if pos == n {
        return false;
    }
    if t[pos] == b'.' as u16 {
        pos += 1;
        if !digit(pos) {
            return false;
        }
        while digit(pos) {
            pos += 1;
        }
    } else if digit(pos) {
        while digit(pos) {
            pos += 1;
        }
        if pos < n && t[pos] == b'.' as u16 {
            pos += 1;
            while digit(pos) {
                pos += 1;
            }
        }
    } else {
        return false;
    }
    if pos < n && (t[pos] == b'e' as u16 || t[pos] == b'E' as u16) {
        pos += 1;
        if pos < n && (t[pos] == b'+' as u16 || t[pos] == b'-' as u16) {
            pos += 1;
        }
        if !digit(pos) {
            return false;
        }
        while digit(pos) {
            pos += 1;
        }
    }
    pos == n
}

fn classify_scalars(input: &[u16], mut s: Stream) -> Stream {
    let ident = sym("identifier");
    if s.count() == 0 || !s.has(ident) {
        return s;
    }
    let boolean = s.ensure(sym("boolean"));
    let null = s.ensure(sym("null"));
    let number = s.ensure(sym("number"));
    for i in 0..s.count() {
        if s.ty(i) != ident {
            continue;
        }
        let units = &input[s.start(i)..s.end(i)];
        let t = text(input, s.start(i), s.end(i));
        if BOOLEANS.contains(&t.as_str()) {
            s.tokens[i * 3] = boolean;
        } else if NULLS.contains(&t.as_str()) {
            s.tokens[i * 3] = null;
        } else if is_number(units) {
            s.tokens[i * 3] = number;
        }
    }
    s
}

/// An identifier whose next non-comment token is a lone `:` is a key.
fn promote_keys(input: &[u16], mut s: Stream) -> Stream {
    let (ident, punct, comment) = (sym("identifier"), sym("punctuation"), sym("comment"));
    let n = s.count();
    if n == 0 || !s.has(ident) || !s.has(punct) {
        return s;
    }
    let property = s.ensure(sym("property"));
    for i in 0..n {
        if s.ty(i) != ident {
            continue;
        }
        let Some(j) = (i + 1..n).find(|&j| s.ty(j) != comment) else {
            continue;
        };
        if s.ty(j) == punct && s.end(j) - s.start(j) == 1 && input[s.start(j)] == b':' as u16 {
            s.tokens[i * 3] = property;
        }
    }
    s
}

pub(super) fn passes() -> Vec<Pass> {
    vec![Pass::apply(classify_scalars), Pass::apply(promote_keys)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Yaml, "yaml");
    }

    #[test]
    fn numbers() {
        let yes = ["1", "-1", "0o17", "0x1F", "1.5e3", ".5", "1.", "+.inf", ".NaN", "1e-3"];
        let no = ["-0x1", "0x", ".", "1e", "-.nan", "1.2.3", "e3", "+"];
        for t in yes {
            assert!(is_number(&t.encode_utf16().collect::<Vec<_>>()), "{t}");
        }
        for t in no {
            assert!(!is_number(&t.encode_utf16().collect::<Vec<_>>()), "{t}");
        }
    }
}
