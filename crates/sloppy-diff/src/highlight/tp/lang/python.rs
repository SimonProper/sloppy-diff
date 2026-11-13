//! owner: D3a-WP6 — 30 §6.6 python reclassifiers (`@twinkleplop/python@0.1.4` `src/reclassifiers.ts`):
//! booleans, builtins, constants, PascalCase, type_alias_rules, namespaces, parameters, function calls.

use super::super::reclass::prims::{
    CallVariants, promote_by_text_set, promote_by_upper_snake_case, promote_function_calls, promote_pascal_case,
};
use super::super::reclass::rewrite::{Rule, any_of, balanced_parens, optional, rewrite_types, seq, ty, ty_text};
use super::super::reclass::{Pass, Stream, common, sym};
use super::rust::Live;

const BOOLEAN_LITERALS: &[&str] = &["True", "False"];

const BUILTIN_TYPES: &[&str] = &[
    "int",
    "float",
    "complex",
    "bool",
    "str",
    "bytes",
    "bytearray",
    "memoryview",
    "list",
    "tuple",
    "dict",
    "set",
    "frozenset",
    "object",
    "range",
    "slice",
    "type",
];

/// `def name(…)` and `lambda …`: the first identifier after `(` / `,` (past `*` / `**`) is a `parameter`.
fn promote_parameters(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    if !s.has(c.identifier) || !s.has(c.keyword) || !s.has(c.punctuation) {
        return s;
    }
    let parameter = s.ensure(sym("parameter"));
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let n = v.count();

    // returns the index after the closing paren (or n).
    let in_parens = |v: &mut Live, open: usize| {
        let mut depth: i32 = 1;
        let mut expect_param = true;
        let mut j = open + 1;
        while j < n && depth > 0 {
            if v.is_trivia(j) {
                j += 1;
                continue;
            }
            let k = v.kind(j);
            if k == c.punctuation {
                for ch in v.text(j).chars() {
                    match ch {
                        '(' | '[' => depth += 1,
                        ')' | ']' => {
                            depth -= 1;
                            if depth == 0 {
                                return j + 1;
                            }
                        }
                        ',' if depth == 1 => expect_param = true,
                        _ => {}
                    }
                }
                j += 1;
                continue;
            }
            if depth == 1 && expect_param && k == c.identifier {
                v.set(j, parameter);
                expect_param = false;
            } else if !(k == c.operator && (v.is(j, "*") || v.is(j, "**"))) {
                expect_param = false;
            }
            j += 1;
        }
        j
    };

    let mut i = 0;
    while i < n {
        if v.is_trivia(i) || v.kind(i) != c.keyword {
            i += 1;
            continue;
        }
        if v.is(i, "def") {
            let open = v
                .next(i + 1)
                .filter(|&j| v.kind(j) == c.identifier)
                .and_then(|j| v.next(j + 1))
                .filter(|&j| v.kind(j) == c.punctuation && v.starts(j, "("));
            i = match open {
                Some(open) => in_parens(&mut v, open),
                None => i + 1,
            };
            continue;
        }
        if v.is(i, "lambda") {
            let mut expect_param = true;
            // JS: a missing next token is index -1, which matches nothing and steps to 0.
            let mut j = v.next(i + 1).unwrap_or(0);
            while j < n {
                if v.is_trivia(j) {
                    j += 1;
                    continue;
                }
                let k = v.kind(j);
                if k == c.operator && v.is(j, ":") {
                    break;
                }
                if k == c.punctuation && (v.is(j, ",") || v.is(j, "(") || v.is(j, ")")) {
                    if v.is(j, ",") {
                        expect_param = true;
                    }
                    j += 1;
                    continue;
                }
                if k == c.identifier && expect_param {
                    v.set(j, parameter);
                    expect_param = false;
                }
                j += 1;
            }
            i = j;
        }
        i += 1;
    }
    s.tokens = v.tokens;
    s
}

/// `import a.b, c as x` and `from a.b import …`: the module paths (and aliases) are `namespace`.
fn promote_namespaces(input: &[u16], mut s: Stream) -> Stream {
    let c = common();
    if !s.has(c.identifier) || !s.has(c.keyword) || !s.has(c.punctuation) {
        return s;
    }
    let namespace = s.ensure(sym("namespace"));
    let mut v = Live::new(input, std::mem::take(&mut s.tokens), &s.vocab);
    let n = v.count();

    // promotes the identifiers of an `a.b.c` chain; returns the index of the stop token (or n).
    let chain = |v: &mut Live, from: usize| {
        let mut j = from;
        while j < n {
            if v.is_trivia(j) {
                j += 1;
                continue;
            }
            let k = v.kind(j);
            if k == c.identifier {
                v.set(j, namespace);
            } else if !(k == c.punctuation && v.is(j, ".")) {
                break;
            }
            j += 1;
        }
        j
    };

    let mut i = 0;
    while i < n {
        if v.is_trivia(i) || v.kind(i) != c.keyword {
            i += 1;
            continue;
        }
        if v.is(i, "import") {
            let mut j = v.next(i + 1);
            while let Some(from) = j {
                let stop = chain(&mut v, from);
                let Some(at) = v.next(stop) else { break };
                let mut next = Some(at);
                if v.kind(at) == c.keyword && v.is(at, "as") {
                    next = v.next(at + 1);
                    if let Some(alias) = next.filter(|&a| v.kind(a) == c.identifier) {
                        v.set(alias, namespace);
                        next = v.next(alias + 1);
                    }
                }
                match next {
                    Some(comma) if v.kind(comma) == c.punctuation && v.is(comma, ",") => j = v.next(comma + 1),
                    _ => break,
                }
            }
        } else if v.is(i, "from")
            && let Some(from) = v.next(i + 1)
        {
            let j = chain(&mut v, from);
            // skip the `import` keyword so it isn't re-entered as a bare import.
            if j < n && v.kind(j) == c.keyword && v.is(j, "import") {
                i = j;
            }
        }
        i += 1;
    }
    s.tokens = v.tokens;
    s
}

pub(super) fn passes() -> Vec<Pass> {
    vec![
        promote_by_text_set("identifier", "boolean", BOOLEAN_LITERALS),
        promote_by_text_set("identifier", "builtin", BUILTIN_TYPES),
        promote_by_upper_snake_case("identifier", "constant"),
        promote_pascal_case("identifier", "class_name"),
        // PEP 695 soft keyword: `type Name[…] = …`.
        rewrite_types(
            vec![
                Rule::new("identifier")
                    .value(&["type"])
                    .when(seq(vec![
                        any_of(vec![ty("class_name"), ty("identifier")]),
                        optional(balanced_parens('[', ']')),
                        ty_text("operator", &["="]),
                    ]))
                    .to("keyword"),
            ],
            &["comment"],
        ),
        Pass::apply(promote_namespaces),
        Pass::apply(promote_parameters),
        promote_function_calls("identifier", "function", CallVariants::PLAIN, &["comment"]),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Python, "python");
    }
}
