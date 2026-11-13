//! owner: D3a-WP6 — 30 §6.6 go reclassifiers (`@twinkleplop/go@0.1.4` `src/reclassifiers.ts`):
//! namespaces, parameters, functions, constants. All four are claim producers, so they run as one batch with
//! Go's own precedences (namespace 65 > parameter 60 > function 58 > constant 55).

use super::super::reclass::prims::promote_by_upper_snake_case;
use super::super::reclass::rewrite::{
    FindOpen, Params, Rule, Strategy, any_of, optional, params, rewrite_types, seq, ty,
};
use super::super::reclass::{Claims, Pass, Stream, TokenView, common, sym, utf16};

const GO_NAMESPACE_PREC: i32 = 65;
const GO_PARAMETER_PREC: i32 = 60;
const GO_FUNCTION_PREC: i32 = 58;

fn units<'a>(v: &TokenView<'a>, i: usize) -> &'a [u16] {
    &v.input[v.tokens[i * 3 + 1] as usize..v.tokens[i * 3 + 2] as usize]
}

fn starts(v: &TokenView, i: usize, t: &str) -> bool {
    units(v, i).starts_with(&utf16(t))
}

/// Declaration names and call sites: an identifier before `(`, or before a `[…]` group followed by `(`.
fn promote_functions(input: &[u16], s: &Stream, k: &mut Claims) {
    let c = common();
    if !k.has(c.identifier) || !k.has(c.punctuation) {
        return;
    }
    let function = k.ensure(c.function);
    let v = TokenView::new(input, &s.tokens, &k.vocab, &["comment"]);
    let n = v.count;
    let (open, close) = (b'[' as u16, b']' as u16);

    // the token and the offset just past the `]` matching the `[` that starts token `start`.
    let matching_close = |start: usize| {
        if v.kind_of(start) != c.punctuation || units(&v, start).first() != Some(&open) {
            return None;
        }
        let mut depth = 0;
        for k in start..n {
            if v.is_trivia(k) || v.kind_of(k) != c.punctuation {
                continue;
            }
            for (offset, &ch) in units(&v, k).iter().enumerate() {
                if ch == open {
                    depth += 1;
                } else if ch == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((k, offset + 1));
                    }
                }
            }
        }
        None
    };

    let has_open_paren_after = |(idx, offset): (usize, usize)| {
        let text = units(&v, idx);
        if offset < text.len() {
            return text[offset] == b'(' as u16;
        }
        v.next_non_trivia(idx + 1)
            .is_some_and(|next| v.kind_of(next) == c.punctuation && starts(&v, next, "("))
    };

    let is_function_position = |idx: usize| {
        let Some(next) = v.next_non_trivia(idx + 1).filter(|&x| v.kind_of(x) == c.punctuation) else {
            return false;
        };
        if starts(&v, next, "(") {
            return true;
        }
        starts(&v, next, "[") && matching_close(next).is_some_and(has_open_paren_after)
    };

    for i in 0..n {
        if v.kind_of(i) == c.identifier && is_function_position(i) {
            k.emit(i, function, GO_FUNCTION_PREC);
        }
    }
}

/// `package foo`, and aliased imports `import f "fmt"` / `import ( f "fmt" )`: the name is a `namespace`.
fn promote_namespaces(input: &[u16], s: &Stream, k: &mut Claims) {
    let c = common();
    let string = sym("string");
    if !k.has(c.identifier) || !k.has(c.keyword) {
        return;
    }
    let namespace = k.ensure(sym("namespace"));
    let v = TokenView::new(input, &s.tokens, &k.vocab, &["comment"]);
    let n = v.count;
    let imports = k.has(string) && k.has(c.punctuation);

    for i in 0..n {
        if v.is_trivia(i) || v.kind_of(i) != c.keyword {
            continue;
        }
        if v.text_is(i, "package") {
            if let Some(j) = v.next_non_trivia(i + 1).filter(|&j| v.kind_of(j) == c.identifier) {
                k.emit(j, namespace, GO_NAMESPACE_PREC);
            }
            continue;
        }
        if !v.text_is(i, "import") || !imports {
            continue;
        }
        let mut j = v.next_non_trivia(i + 1);
        let mut in_group = false;
        if let Some(x) = j.filter(|&x| v.kind_of(x) == c.punctuation && v.text_is(x, "(")) {
            in_group = true;
            j = v.next_non_trivia(x + 1);
        }
        while let Some(x) = j.filter(|&x| x < n) {
            let kind = v.kind_of(x);
            if kind == c.punctuation && v.text_is(x, ")") {
                break;
            }
            if kind == c.punctuation && v.text_is(x, ";") {
                if !in_group {
                    break;
                }
                j = v.next_non_trivia(x + 1);
                continue;
            }
            if kind == c.identifier {
                if let Some(after) = v.next_non_trivia(x + 1).filter(|&a| v.kind_of(a) == string) {
                    k.emit(x, namespace, GO_NAMESPACE_PREC);
                    j = v.next_non_trivia(after + 1);
                    continue;
                }
                if !in_group {
                    break;
                }
            }
            if kind == string {
                j = v.next_non_trivia(x + 1);
                continue;
            }
            if !in_group {
                break;
            }
            j = Some(x + 1);
        }
    }
}

/// `params({into: "p", strategy: "carry_pending", find_open: "scan"})`.
fn go_param_walk() -> Params {
    Params {
        find_open: FindOpen::Scan,
        strategy: Strategy::CarryPending,
        ..Params::into("p")
    }
}

pub(super) fn passes() -> Vec<Pass> {
    let func_name = || any_of(vec![ty("identifier"), ty("function")]);
    vec![
        Pass::claim(promote_namespaces),
        rewrite_types(
            vec![
                Rule::new("keyword")
                    .value(&["func"])
                    .when(any_of(vec![
                        seq(vec![func_name(), params(go_param_walk())]),
                        seq(vec![
                            params(go_param_walk()),
                            optional(seq(vec![func_name(), params(go_param_walk())])),
                        ]),
                    ]))
                    .captures(&[("p", "parameter")])
                    .precedence(GO_PARAMETER_PREC),
            ],
            &["comment"],
        ),
        Pass::claim(promote_functions),
        promote_by_upper_snake_case("identifier", "constant"),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Go, "go");
    }
}
