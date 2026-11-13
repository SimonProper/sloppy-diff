//! owner: D3a-WP4 — 30 §6.6 shared reclassifier primitives (core 0.2.1 `fidelity.ts`, `merge_adjacent.ts`,
//! `matched_bracket.ts`, `compound_compose.ts`).

use super::rewrite::{Rule, any_of, balanced_parens, rewrite_types, seq, ty_text};
use super::{Claims, Pass, Stream, Sym, name, precedence_for, sym, text_is, utf16};

fn promote<F: Fn(&[u16]) -> bool + Send + Sync + 'static>(
    source: &str,
    target: &str,
    hit: F,
) -> impl Fn(&[u16], &Stream, &mut Claims) + Send + Sync + use<F> {
    let (source, target) = (sym(source), sym(target));
    let prec = precedence_for(name(target));
    move |input, s, k| {
        if !k.has(source) {
            return;
        }
        k.ensure(target);
        for i in 0..s.count() {
            if s.ty(i) == source && hit(&input[s.start(i)..s.end(i)]) {
                k.emit(i, target, prec);
            }
        }
    }
}

/// `promote_by_text_set(source, target, texts)`.
pub(crate) fn promote_by_text_set(source: &str, target: &str, texts: &[&str]) -> Pass {
    let set: Vec<Vec<u16>> = texts.iter().filter(|t| !t.is_empty()).map(|t| utf16(t)).collect();
    Pass::claim(promote(source, target, move |t| set.iter().any(|v| v[..] == *t)))
}

/// `promote_pascal_case(source, target)`: `A-Z` first; a longer name also needs an ASCII lowercase letter.
pub(crate) fn promote_pascal_case(source: &str, target: &str) -> Pass {
    Pass::claim(promote(source, target, |t| {
        !t.is_empty() && (0x41..=0x5a).contains(&t[0]) && (t.len() == 1 || t.iter().any(|c| (0x61..=0x7a).contains(c)))
    }))
}

/// `promote_by_upper_snake_case(source, target)`: `[A-Z][A-Z0-9_]+`.
pub(crate) fn promote_by_upper_snake_case(source: &str, target: &str) -> Pass {
    Pass::claim(promote(source, target, |t| {
        t.len() >= 2
            && (0x41..=0x5a).contains(&t[0])
            && t[1..]
                .iter()
                .all(|&c| (0x41..=0x5a).contains(&c) || (0x30..=0x39).contains(&c) || c == 0x5f)
    }))
}

/// `FunctionCallVariants`.
#[derive(Clone, Copy, Default)]
pub(crate) struct CallVariants {
    pub plain: bool,
    pub macro_: bool,
    pub generic_fn: bool,
    pub turbofish: bool,
}

impl CallVariants {
    pub const PLAIN: CallVariants = CallVariants {
        plain: true,
        macro_: false,
        generic_fn: false,
        turbofish: false,
    };
}

/// `promote_function_calls(source, target, variants, {trivia})`: one `rewrite_types` rule.
pub(crate) fn promote_function_calls(source: &str, target: &str, v: CallVariants, trivia: &[&str]) -> Pass {
    let call = || balanced_parens('(', ')');
    let mut branches = Vec::new();
    if v.plain {
        branches.push(call());
    }
    if v.macro_ {
        branches.push(seq(vec![ty_text("builtin", &["!"]), call()]));
    }
    if v.generic_fn {
        branches.push(seq(vec![balanced_parens('<', '>'), call()]));
    }
    if v.turbofish {
        branches.push(seq(vec![
            ty_text("punctuation", &["::"]),
            balanced_parens('<', '>'),
            call(),
        ]));
    }
    if branches.is_empty() {
        return Pass::apply(|_, s| s);
    }
    let when = if branches.len() == 1 {
        branches.pop().unwrap()
    } else {
        any_of(branches)
    };
    rewrite_types(vec![Rule::new(source).when(when).to(target)], trivia)
}

/// `MergeAdjacentConfig.refuse_if`.
pub(crate) struct RefuseIf {
    pub offset: usize,
    pub type_must_be: &'static str,
    pub first_char_in: &'static str,
}

/// `merge_adjacent(config)`: splice an anchor and the token right after it into one.
pub(crate) fn merge_adjacent(
    anchor_type: &str,
    consume_next_types: &[&str],
    refuse_if: Option<RefuseIf>,
    result_type: Option<&str>,
) -> Pass {
    let anchor = sym(anchor_type);
    let consume: Vec<Sym> = consume_next_types.iter().map(|t| sym(t)).collect();
    let result = sym(result_type.unwrap_or(anchor_type));
    let refuse = refuse_if.map(|r| (r.offset, sym(r.type_must_be), utf16(r.first_char_in)));
    Pass::apply(move |input, mut s| {
        if !s.has(anchor) {
            return s;
        }
        let consume: Vec<Sym> = consume.iter().copied().filter(|t| s.has(*t)).collect();
        if consume.is_empty() {
            return s;
        }
        let refuse = refuse.as_ref().filter(|(_, t, chars)| s.has(*t) && !chars.is_empty());
        s.ensure(result);
        let n = s.count();
        let mut out = Vec::with_capacity(s.tokens.len());
        let mut i = 0;
        while i < n {
            if s.ty(i) == anchor && i + 1 < n && consume.contains(&s.ty(i + 1)) {
                let refused = refuse.is_some_and(|(off, t, chars)| {
                    let k = i + off;
                    k < n && s.ty(k) == *t && input.get(s.start(k)).is_some_and(|c| chars.contains(c))
                });
                if !refused {
                    out.extend([result, s.start(i) as u32, s.end(i + 1) as u32]);
                    i += 2;
                    continue;
                }
            }
            out.extend_from_slice(&s.tokens[i * 3..i * 3 + 3]);
            i += 1;
        }
        Stream {
            tokens: out,
            vocab: s.vocab,
            frames: None,
            failure: None,
        }
    })
}

/// `MatchedBracketConfig`.
pub(crate) struct MatchedBracket {
    pub open_type: &'static str,
    pub open_text: &'static str,
    pub close_type: &'static str,
    pub close_text: &'static str,
    /// The next non-comment token after the open must have this type and one of these texts.
    pub post_open_required: Option<(&'static str, &'static [&'static str])>,
    pub retag_open_to: Option<&'static str>,
    pub retag_close_to: Option<&'static str>,
}

/// `matched_bracket(config)`: retag an opener and the next matching closer.
pub(crate) fn matched_bracket(c: MatchedBracket) -> Pass {
    let (open, close) = (sym(c.open_type), sym(c.close_type));
    let post = c.post_open_required.map(|(t, texts)| (sym(t), texts));
    let retag_open = c.retag_open_to.map_or(open, sym);
    let retag_close = c.retag_close_to.map_or(close, sym);
    let open_prec = precedence_for(c.retag_open_to.unwrap_or(c.open_type));
    let close_prec = precedence_for(c.retag_close_to.unwrap_or(c.close_type));
    let comment = sym("comment");
    Pass::claim(move |input, s, k| {
        let n = s.count();
        if n == 0 || !k.has(open) || !k.has(close) {
            return;
        }
        if post.is_some_and(|(t, _)| !k.has(t)) || !k.has(retag_open) || !k.has(retag_close) {
            return;
        }
        let is = |i: usize, t: &str| text_is(input, s.start(i), s.end(i), t);
        let mut i = 0;
        while i < n {
            if s.ty(i) == open && is(i, c.open_text) {
                let gate = post.is_none_or(|(t, texts)| {
                    (i + 1..n)
                        .find(|&j| s.ty(j) != comment)
                        .is_some_and(|j| s.ty(j) == t && texts.iter().any(|x| is(j, x)))
                });
                if gate && let Some(j) = (i + 1..n).find(|&j| s.ty(j) == close && is(j, c.close_text)) {
                    if retag_open != open {
                        k.emit(i, retag_open, open_prec);
                    }
                    if retag_close != close {
                        k.emit(j, retag_close, close_prec);
                    }
                    i = j;
                }
            }
            i += 1;
        }
    })
}

/// `compound_compose(config)`: rewrite every token's type to the active style stack plus its own type.
pub(crate) fn compound_compose(
    styles: &[(&'static str, &'static str, &'static str)],
    auto_pop_on_newline: bool,
    join_separator: &'static str,
    dedup_against_base: bool,
) -> Pass {
    let styles: Vec<(Sym, Sym, &'static str)> = styles.iter().map(|&(o, c, n)| (sym(o), sym(c), n)).collect();
    Pass::apply(move |input, mut s| {
        let by_open = |t: Sym| styles.iter().find(|x| x.0 == t && s.has(t)).map(|x| x.2);
        let by_close = |t: Sym| styles.iter().find(|x| x.1 == t && s.has(t)).map(|x| x.2);
        if !styles.iter().any(|x| s.has(x.0) || s.has(x.1)) {
            return s;
        }
        let mut stack: Vec<&str> = Vec::new();
        let mut last_end = 0;
        let mut out = Vec::with_capacity(s.tokens.len());
        let mut added = Vec::new();
        for i in 0..s.count() {
            let (t, start, end) = (s.ty(i), s.start(i), s.end(i));
            if auto_pop_on_newline
                && !stack.is_empty()
                && input[last_end.min(input.len())..]
                    .iter()
                    .position(|&c| c == b'\n' as u16)
                    .is_some_and(|p| last_end + p < start)
            {
                stack.clear();
            }
            let composed = if let Some(style) = by_open(t) {
                if let Some(at) = stack.iter().rposition(|x| *x == style) {
                    let composed = stack.join(join_separator);
                    stack.truncate(at);
                    composed
                } else {
                    stack.push(style);
                    stack.join(join_separator)
                }
            } else if let Some(style) = by_close(t) {
                let composed = stack.join(join_separator);
                if let Some(at) = stack.iter().rposition(|x| *x == style) {
                    stack.truncate(at);
                }
                composed
            } else if stack.is_empty() {
                name(t).to_string()
            } else if dedup_against_base && stack.contains(&name(t)) {
                stack.join(join_separator)
            } else {
                format!("{}{join_separator}{}", stack.join(join_separator), name(t))
            };
            let ty = sym(&composed);
            if !added.contains(&ty) {
                added.push(ty);
            }
            out.extend([ty, start as u32, end as u32]);
            last_end = end;
        }
        for t in added {
            s.ensure(t);
        }
        s.tokens = out;
        s
    })
}

#[cfg(test)]
mod tests {
    use super::super::{run, utf16};
    use super::*;

    #[test]
    fn compound_compose_nests_and_pops_on_newline() {
        let input = utf16("**_a_**\nb");
        let ids = [
            "bold_open",
            "italic_open",
            "italic",
            "italic_close",
            "bold_close",
            "text",
        ];
        let mut s = Stream::default();
        for (t, (a, b)) in ids.iter().zip([(0, 2), (2, 3), (3, 4), (4, 5), (5, 7), (8, 9)]) {
            s.tokens.extend([sym(t), a, b]);
            s.ensure(sym(t));
        }
        let pass = compound_compose(
            &[
                ("bold_open", "bold_close", "bold"),
                ("italic_open", "italic_close", "italic"),
            ],
            true,
            " ",
            true,
        );
        let out = run(&input, s, &[pass]);
        let got: Vec<_> = (0..out.count()).map(|i| name(out.ty(i))).collect();
        assert_eq!(
            got,
            ["bold", "bold italic", "bold italic", "bold italic", "bold", "text"]
        );
    }
}
