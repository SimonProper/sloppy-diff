//! owner: D3a-WP6 — 30 §6.6 rust reclassifiers (`@twinkleplop/rust@0.1.4` `src/reclassifiers.ts`):
//! booleans, primitive types, constants, PascalCase, namespaces, variants, parameters, reclassify_generics,
//! function_call_rules, extend_lifetime_over_type.

use super::super::reclass::prims::{
    RefuseIf, merge_adjacent, promote_by_text_set, promote_by_upper_snake_case, promote_pascal_case,
};
use super::super::reclass::rewrite::{Rule, any_of, balanced_parens, rewrite_types, seq, ty_text};
use super::super::reclass::{Pass, Stream, Sym, common, sym, text, text_is, utf16};

const BOOLEAN_LITERALS: &[&str] = &["true", "false"];

const PRIMITIVE_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64", "bool",
    "char", "str",
];

/// `make_token_view(input, tokens, token_types)` over tokens the pass rewrites as it walks. JS views read the
/// live array, so a later lookup sees earlier rewrites.
pub(super) struct Live<'a> {
    input: &'a [u16],
    pub tokens: Vec<u32>,
    comment: Option<Sym>,
}

impl<'a> Live<'a> {
    pub fn new(input: &'a [u16], tokens: Vec<u32>, vocab: &[Sym]) -> Live<'a> {
        let comment = sym("comment");
        Live {
            input,
            tokens,
            comment: vocab.contains(&comment).then_some(comment),
        }
    }
    pub fn count(&self) -> usize {
        self.tokens.len() / 3
    }
    pub fn kind(&self, i: usize) -> Sym {
        self.tokens[i * 3]
    }
    pub fn set(&mut self, i: usize, ty: Sym) {
        self.tokens[i * 3] = ty;
    }
    pub fn units(&self, i: usize) -> &[u16] {
        &self.input[self.tokens[i * 3 + 1] as usize..self.tokens[i * 3 + 2] as usize]
    }
    pub fn text(&self, i: usize) -> String {
        text(
            self.input,
            self.tokens[i * 3 + 1] as usize,
            self.tokens[i * 3 + 2] as usize,
        )
    }
    /// `text_of(i) === t`.
    pub fn is(&self, i: usize, t: &str) -> bool {
        text_is(
            self.input,
            self.tokens[i * 3 + 1] as usize,
            self.tokens[i * 3 + 2] as usize,
            t,
        )
    }
    /// `text_of(i).startsWith(t)`.
    pub fn starts(&self, i: usize, t: &str) -> bool {
        self.units(i).starts_with(&utf16(t))
    }
    pub fn is_trivia(&self, i: usize) -> bool {
        Some(self.kind(i)) == self.comment
    }
    /// `next_non_trivia(from)`.
    pub fn next(&self, from: usize) -> Option<usize> {
        (from..self.count()).find(|&i| !self.is_trivia(i))
    }
    /// `prev_non_trivia(from)`.
    pub fn prev(&self, from: usize) -> Option<usize> {
        (0..=from.min(self.count().checked_sub(1)?))
            .rev()
            .find(|&i| !self.is_trivia(i))
    }
}

/// `Name :: Name` outside a `use` statement: the trailing PascalCase name is a `variant`.
fn promote_variants(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    let (class_name, namespace) = (sym("class_name"), sym("namespace"));
    if !s.has(c.identifier) || !s.has(c.keyword) || !s.has(c.punctuation) {
        return s;
    }
    let variant = s.ensure(sym("variant"));
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let n = v.count();
    let is_name = |k: Sym| k == c.identifier || k == class_name || k == namespace;
    let is_pascal = |v: &Live, i: usize| v.units(i).first().is_some_and(|u| (0x41..=0x5a).contains(u));

    let mut in_use = vec![false; n];
    for i in 0..n {
        if v.is_trivia(i) || v.kind(i) != c.keyword || !v.is(i, "use") {
            continue;
        }
        for (j, flag) in in_use.iter_mut().enumerate().skip(i) {
            *flag = true;
            if v.kind(j) == c.punctuation && v.is(j, ";") {
                break;
            }
        }
    }

    for (i, &used) in in_use.iter().enumerate().take(n.saturating_sub(2)) {
        if used || v.is_trivia(i) || !is_name(v.kind(i)) || !is_pascal(&v, i) {
            continue;
        }
        let Some(sep) = v.next(i + 1) else { continue };
        if v.kind(sep) != c.punctuation || !v.starts(sep, "::") {
            continue;
        }
        let Some(trailing) = v.next(sep + 1) else { continue };
        if is_name(v.kind(trailing)) && is_pascal(&v, trailing) {
            v.set(trailing, variant);
        }
    }
    s.tokens = v.tokens;
    s
}

/// After `fn name<…>(`, the first identifier of each depth-1 comma chunk (past `self`, `mut`, `&`) is a
/// `parameter`.
fn promote_parameters(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    if !s.has(c.identifier) || !s.has(c.keyword) || !s.has(c.punctuation) {
        return s;
    }
    let parameter = s.ensure(sym("parameter"));
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let n = v.count();

    let mut i = 0;
    while i < n {
        if v.is_trivia(i) || v.kind(i) != c.keyword || !v.is(i, "fn") {
            i += 1;
            continue;
        }
        let mut j = v.next(i + 1);
        if let Some(x) = j.filter(|&x| v.kind(x) == c.identifier) {
            j = v.next(x + 1);
        }
        if let Some(x) = j.filter(|&x| v.kind(x) == c.operator && v.is(x, "<")) {
            let mut depth: i32 = 1;
            let mut y = x + 1;
            while y < n && depth > 0 {
                if !v.is_trivia(y) && v.kind(y) == c.operator {
                    if v.is(y, "<") {
                        depth += 1;
                    } else if v.is(y, ">") {
                        depth -= 1;
                    } else if v.is(y, ">>") {
                        depth = (depth - 2).max(0);
                    }
                }
                y += 1;
            }
            j = Some(y);
        }
        let Some(j) = j
            .and_then(|x| v.next(x))
            .filter(|&x| v.kind(x) == c.punctuation && v.starts(x, "("))
        else {
            i += 1;
            continue;
        };

        let mut depth: i32 = 1;
        let mut expect_param = true;
        let mut k = j + 1;
        while k < n && depth > 0 {
            if v.is_trivia(k) {
                k += 1;
                continue;
            }
            let kind = v.kind(k);
            if kind == c.punctuation {
                for ch in v.text(k).chars() {
                    match ch {
                        '(' | '[' | '{' => depth += 1,
                        ')' | ']' | '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        ',' if depth == 1 => expect_param = true,
                        _ => {}
                    }
                }
                k += 1;
                continue;
            }
            if depth == 1 && expect_param {
                if (kind == c.keyword && (v.is(k, "self") || v.is(k, "mut"))) || (kind == c.operator && v.is(k, "&")) {
                    k += 1;
                    continue;
                }
                if kind == c.identifier {
                    v.set(k, parameter);
                }
                expect_param = false;
            }
            k += 1;
        }
        i = k;
    }
    s.tokens = v.tokens;
    s
}

/// Inside `use … ;`, every identifier / class_name followed by `::` is a `namespace`.
fn promote_namespaces(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    let class_name = sym("class_name");
    if !s.has(c.identifier) || !s.has(c.keyword) || !s.has(c.punctuation) {
        return s;
    }
    let namespace = s.ensure(sym("namespace"));
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let n = v.count();
    for i in 0..n {
        if v.is_trivia(i) || v.kind(i) != c.keyword || !v.is(i, "use") {
            continue;
        }
        for j in i + 1..n {
            if v.is_trivia(j) {
                continue;
            }
            let k = v.kind(j);
            if k == c.punctuation && v.is(j, ";") {
                break;
            }
            if k != c.identifier && k != class_name {
                continue;
            }
            if v.next(j + 1)
                .is_some_and(|x| v.kind(x) == c.punctuation && v.starts(x, "::"))
            {
                v.set(j, namespace);
            }
        }
    }
    s.tokens = v.tokens;
    s
}

/// `reclassify_generics()`: `<` / `>` / `>>` delimiting type-position generics become `punctuation`.
fn reclassify_generics(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    let class_name = sym("class_name");
    if !s.has(c.operator) || !s.has(c.punctuation) {
        return s;
    }
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let count = v.count();

    let is_type_position = |v: &Live, i: usize| {
        let Some(prev) = i.checked_sub(1).and_then(|p| v.prev(p)) else {
            return false;
        };
        let pt = v.kind(prev);
        if pt == class_name || (pt == c.punctuation && v.is(prev, "::")) {
            return true;
        }
        if pt == c.keyword {
            return v.is(prev, "impl") || v.is(prev, "for");
        }
        if pt == c.identifier {
            let Some(pp) = prev.checked_sub(1).and_then(|p| v.prev(p)) else {
                return false;
            };
            return v.kind(pp) == c.keyword && (v.is(pp, "fn") || v.is(pp, "impl") || v.is(pp, "for"));
        }
        false
    };

    let find_close = |v: &Live, start: usize| {
        let mut depth: i32 = 1;
        for i in start + 1..count {
            if v.kind(i) != c.operator {
                continue;
            }
            if v.is(i, "<") {
                depth += 1;
            } else if v.is(i, ">") {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            } else if v.is(i, ">>") {
                depth -= 2;
                if depth <= 0 {
                    return Some(i);
                }
            } else if [">=", ">>=", "<=", "<<", "<<="].iter().any(|t| v.is(i, t)) {
                return None;
            }
        }
        None
    };

    let mut i = 0;
    while i < count {
        if v.kind(i) == c.operator
            && v.is(i, "<")
            && is_type_position(&v, i)
            && let Some(close) = find_close(&v, i)
        {
            for j in i..=close {
                if v.kind(j) == c.operator && (v.is(j, "<") || v.is(j, ">") || v.is(j, ">>")) {
                    v.set(j, c.punctuation);
                }
            }
            i = close;
        }
        i += 1;
    }
    s.tokens = v.tokens;
    s
}

pub(super) fn passes() -> Vec<Pass> {
    let call = || balanced_parens('(', ')');
    vec![
        promote_by_text_set("identifier", "boolean", BOOLEAN_LITERALS),
        promote_by_text_set("identifier", "class_name", PRIMITIVE_TYPES),
        promote_by_upper_snake_case("identifier", "constant"),
        promote_pascal_case("identifier", "class_name"),
        Pass::apply(promote_namespaces),
        Pass::apply(promote_variants),
        Pass::apply(promote_parameters),
        Pass::apply(reclassify_generics),
        rewrite_types(
            vec![
                Rule::new("identifier")
                    .when(any_of(vec![
                        seq(vec![call()]),
                        seq(vec![ty_text("builtin", &["!"]), call()]),
                        seq(vec![balanced_parens('<', '>'), call()]),
                        seq(vec![ty_text("punctuation", &["::"]), balanced_parens('<', '>'), call()]),
                    ]))
                    .to("function"),
            ],
            &["comment"],
        ),
        merge_adjacent(
            "lifetime",
            &["identifier", "class_name"],
            Some(RefuseIf {
                offset: 2,
                type_must_be: "punctuation",
                first_char_in: "(",
            }),
            None,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Rust, "rust");
    }
}
