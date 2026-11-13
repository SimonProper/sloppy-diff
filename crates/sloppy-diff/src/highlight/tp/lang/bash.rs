//! owner: D3a-WP4 — 30 §6.6 bash reclassifiers (`@twinkleplop/bash@0.1.4` `src/reclassifiers.ts`):
//! extend_variables, merge_numbers, promote_keywords, promote_bash_function_calls.

use super::super::reclass::prims::{CallVariants, promote_function_calls};
use super::super::reclass::{Pass, Stream, sym, text};

const RESERVED: &[&str] = &[
    "if", "then", "elif", "else", "fi", "time", "for", "in", "until", "while", "do", "done", "case", "esac", "coproc",
    "select", "function",
];

const BUILTINS: &[&str] = &[
    "cd",
    "echo",
    "exec",
    "exit",
    "export",
    "eval",
    "getopts",
    "hash",
    "printf",
    "pwd",
    "read",
    "readonly",
    "return",
    "set",
    "shift",
    "test",
    "times",
    "trap",
    "unset",
    "break",
    "continue",
    "umask",
    "wait",
    "alias",
    "bind",
    "builtin",
    "caller",
    "command",
    "declare",
    "disown",
    "enable",
    "help",
    "history",
    "jobs",
    "kill",
    "let",
    "local",
    "logout",
    "mapfile",
    "popd",
    "pushd",
    "readarray",
    "shopt",
    "source",
    "suspend",
    "type",
    "typeset",
    "ulimit",
    "unalias",
];

const BOOLEANS: &[&str] = &["true", "false"];

fn is_ident(c: u16) -> bool {
    c == b'_' as u16 || (c < 128 && (c as u8).is_ascii_alphanumeric())
}

/// Merge the identifier-character prefix of the token right after a `variable` into it.
fn extend_variables(input: &[u16], s: Stream) -> Stream {
    let variable = sym("variable");
    let n = s.count();
    if n == 0 || !s.has(variable) {
        return s;
    }
    let mut out = Vec::with_capacity(s.tokens.len());
    let mut i = 0;
    while i < n {
        let (t, start, end) = (s.ty(i), s.start(i), s.end(i));
        if t != variable || i == n - 1 || s.start(i + 1) != end {
            out.extend([t, start as u32, end as u32]);
            i += 1;
            continue;
        }
        let (nt, ne) = (s.ty(i + 1), s.end(i + 1));
        let prefix = input[end..ne].iter().take_while(|&&c| is_ident(c)).count();
        if prefix == 0 {
            out.extend([t, start as u32, end as u32]);
            i += 1;
            continue;
        }
        let var_end = end + prefix;
        out.extend([t, start as u32, var_end as u32]);
        if var_end != ne {
            out.extend([nt, var_end as u32, ne as u32]);
        }
        i += 2;
    }
    Stream {
        tokens: out,
        vocab: s.vocab,
        frames: None,
        failure: None,
    }
}

/// Re-join `0x…` hex and `N#digits` base-N literals the grammar splits in arithmetic.
fn merge_numbers(input: &[u16], s: Stream) -> Stream {
    let (number, ident, punct) = (sym("number"), sym("identifier"), sym("punctuation"));
    let n = s.count();
    if n == 0 || !s.has(number) {
        return s;
    }
    let (has_ident, has_punct) = (s.has(ident), s.has(punct));
    let mut out = Vec::with_capacity(s.tokens.len());
    let mut i = 0;
    while i < n {
        let (t, start, end) = (s.ty(i), s.start(i), s.end(i));
        if t != number {
            out.extend([t, start as u32, end as u32]);
            i += 1;
            continue;
        }
        let num = &input[start..end];
        if has_ident && num.len() >= 2 && num[0] == b'0' as u16 && (num[1] == b'x' as u16 || num[1] == b'X' as u16) {
            let mut merged = end;
            let mut j = i + 1;
            while j < n && s.start(j) == merged && (s.ty(j) == number || s.ty(j) == ident) {
                merged = s.end(j);
                j += 1;
            }
            if merged > end {
                out.extend([number, start as u32, merged as u32]);
                i = j;
                continue;
            }
        }
        if has_punct
            && i + 2 < n
            && s.ty(i + 1) == punct
            && s.start(i + 1) == end
            && s.end(i + 1) - s.start(i + 1) == 1
            && input[end] == b'#' as u16
            && (s.ty(i + 2) == number || (has_ident && s.ty(i + 2) == ident))
            && s.start(i + 2) == s.end(i + 1)
        {
            out.extend([number, start as u32, s.end(i + 2) as u32]);
            i += 3;
            continue;
        }
        out.extend([t, start as u32, end as u32]);
        i += 1;
    }
    Stream {
        tokens: out,
        vocab: s.vocab,
        frames: None,
        failure: None,
    }
}

/// Whole identifier tokens that are reserved words, builtins or booleans.
fn promote_keywords(input: &[u16], mut s: Stream) -> Stream {
    let ident = sym("identifier");
    if s.count() == 0 || !s.has(ident) {
        return s;
    }
    let keyword = s.ensure(sym("keyword"));
    let builtin = s.ensure(sym("builtin"));
    let boolean = s.ensure(sym("boolean"));
    for i in 0..s.count() {
        if s.ty(i) != ident {
            continue;
        }
        let t = text(input, s.start(i), s.end(i));
        let t = t.as_str();
        if RESERVED.contains(&t) {
            s.tokens[i * 3] = keyword;
        } else if BUILTINS.contains(&t) {
            s.tokens[i * 3] = builtin;
        } else if BOOLEANS.contains(&t) {
            s.tokens[i * 3] = boolean;
        }
    }
    s
}

pub(super) fn passes() -> Vec<Pass> {
    vec![
        Pass::apply(extend_variables),
        Pass::apply(merge_numbers),
        Pass::apply(promote_keywords),
        promote_function_calls("identifier", "function", CallVariants::PLAIN, &[]),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Bash, "bash");
    }

    #[test]
    fn variables_extend_and_numbers_merge() {
        let got = super::super::tokenize(Language::Bash, "echo $foo-x $(( 0xff + 2#101 ))").unwrap();
        assert!(got.contains(&(5, 9, "variable")), "{got:?}");
        assert!(got.iter().any(|t| t.2 == "number" && t.0 == 16 && t.1 == 20), "{got:?}");
        assert!(got.iter().any(|t| t.2 == "number" && t.0 == 23 && t.1 == 28), "{got:?}");
    }
}
