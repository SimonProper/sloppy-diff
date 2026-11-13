//! owner: D3a-WP5 — 30 §6.6 typescript reclassifiers (`@twinkleplop/typescript@0.1.4` `src/reclassifiers.ts`):
//! the javascript passes plus ts_frame_track (ternary + statement flags), builtin types, tuple labels, the
//! type-position rules, type-only bindings, generic calls and generic-angle retagging.

use super::super::reclass::frame::{BRACKET_BRACE, BRACKET_BRACKET, StmtFlagSpec, TernarySpec, frame_track};
use super::super::reclass::prims::promote_by_text_set;
use super::super::reclass::rewrite::{Rule, TypeSpan, rewrite_types, seq, ty, ty_text, type_span};
use super::super::reclass::{Claims, Pass, Stream, TokenView, precedence_for};
use super::javascript::{
    TRIVIA, claim_property_scope, class_name_promoter, classify_reserved_names, embed_groups, function_variables, ids,
    js_frame_spec, promote_js_const_bindings, promote_js_constants, promote_js_namespaces, promote_js_parameters,
};

const BUILTIN_TYPES: &[&str] = &[
    "number", "string", "boolean", "any", "never", "unknown", "object", "symbol", "bigint",
];

/// Keywords that start a fresh statement (clear the statement flags).
const STMT_STARTERS: &[&str] = &[
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "throw",
    "try",
    "catch",
    "finally",
    "function",
    "class",
    "interface",
    "enum",
    "namespace",
    "module",
    "import",
    "export",
    "return",
];

fn stmt_flag(name: &'static str, arm: &'static str, clear: Vec<&'static str>) -> StmtFlagSpec {
    StmtFlagSpec {
        name,
        arm: ("keyword", vec![arm]),
        clear: Some(("keyword", clear)),
        clear_chars: ";",
        clear_on_brace_close: true,
    }
}

/// `ts_frame_track`: the js spec plus ternary counting and the var_decl / iface_head / alias_head flags.
fn ts_frame_track() -> Pass {
    let mut spec = js_frame_spec();
    spec.ternary = Some(TernarySpec {
        qmark_type: "operator",
        qmark_text: "?",
        colon_char: ':',
    });
    let mut var_decl = stmt_flag("var_decl", "let", STMT_STARTERS.to_vec());
    var_decl.arm.1.extend(["const", "var"]);
    spec.stmt_flags = vec![
        var_decl,
        // the armer must not appear in its own clear list: arm and clear on the same text merge and clear wins.
        stmt_flag(
            "iface_head",
            "interface",
            STMT_STARTERS.iter().copied().filter(|k| *k != "interface").collect(),
        ),
        stmt_flag("alias_head", "type", STMT_STARTERS.to_vec()),
    ];
    frame_track(spec)
}

/// `promote_ts_type_only_bindings`: `type Foo =`, `import type Foo`, `import type { A, B as C }`,
/// `export type { A }`.
fn promote_ts_type_only_bindings(input: &[u16], mut s: Stream) -> Stream {
    let id = ids();
    if !s.has(id.identifier) || !s.has(id.keyword) || !s.has(id.punctuation) {
        return s;
    }
    let ty = s.ensure(id.ty);
    // Writes are identifier → type only, and a re-read of a written token only leads to writing type again,
    // so collecting them and applying after the walk matches upstream's in-place writes.
    let mut writes = Vec::new();
    {
        let view = TokenView::new(input, &s.tokens, &s.vocab, TRIVIA);
        let n = view.count;
        let last_char = |i: usize| input[s.start(i)..s.end(i)].last().copied();
        let first_char = |i: usize| input[s.start(i)..s.end(i)].first().copied();
        let tag_binding_list = |start: usize, writes: &mut Vec<usize>| {
            let mut depth = 0i64;
            for &ch in &input[s.start(start)..s.end(start)] {
                if ch == b'{' as u16 {
                    depth += 1;
                } else if ch == b'}' as u16 {
                    depth -= 1;
                }
            }
            if depth <= 0 {
                return;
            }
            let mut m = start + 1;
            while m < n && depth > 0 {
                if view.is_trivia(m) {
                    m += 1;
                    continue;
                }
                let mk = view.kind_of(m);
                if mk == id.punctuation {
                    for &ch in &input[s.start(m)..s.end(m)] {
                        if ch == b'{' as u16 {
                            depth += 1;
                        } else if ch == b'}' as u16 {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }
                } else if mk == id.identifier {
                    writes.push(m);
                }
                m += 1;
            }
        };
        for i in 0..n {
            if view.is_trivia(i) || view.kind_of(i) != id.keyword {
                continue;
            }
            if view.text_is(i, "type") {
                let stmt_start = match view.prev_non_trivia(i as isize - 1) {
                    None => true,
                    Some(p) => {
                        let pk = view.kind_of(p);
                        (pk == id.punctuation && matches!(last_char(p), Some(0x3b | 0x7d)))
                            || (pk == id.keyword && (view.text_is(p, "export") || view.text_is(p, "declare")))
                    }
                };
                if !stmt_start {
                    continue;
                }
                if let Some(j) = view.next_non_trivia(i + 1)
                    && view.kind_of(j) == id.identifier
                {
                    writes.push(j);
                }
                continue;
            }
            let import = view.text_is(i, "import");
            if import || view.text_is(i, "export") {
                let Some(j) = view.next_non_trivia(i + 1) else {
                    continue;
                };
                if view.kind_of(j) != id.keyword || !view.text_is(j, "type") {
                    continue;
                }
                let Some(k) = view.next_non_trivia(j + 1) else {
                    continue;
                };
                let kk = view.kind_of(k);
                if kk == id.operator && view.text_is(k, "*") {
                    continue;
                }
                if kk == id.punctuation && first_char(k) == Some(b'{' as u16) {
                    tag_binding_list(k, &mut writes);
                    continue;
                }
                if kk == id.identifier && import {
                    writes.push(k);
                }
            }
        }
    }
    for w in writes {
        s.tokens[w * 3] = ty;
    }
    s
}

// ---------------------------------------------------------------------------
// type position rules
// ---------------------------------------------------------------------------

const VALUE_OP_TERMINATORS: &[&str] = &[
    "+", "-", "*", "/", "%", "**", "==", "!=", "===", "!==", "<=", ">=", "&&", "||", "??", "?.", "+=", "-=", "*=",
    "/=", "%=", "&=", "|=", "^=", "&&=", "||=", "??=", "<<", ">>", ">>>", "<<=", ">>=", ">>>=", "**=", "++", "--",
];

const STMT_KEYWORD_TERMINATORS: &[&str] = &[
    "return",
    "if",
    "else",
    "for",
    "while",
    "do",
    "switch",
    "case",
    "break",
    "continue",
    "throw",
    "try",
    "catch",
    "finally",
    "function",
    "class",
    "interface",
    "enum",
    "namespace",
    "module",
    "let",
    "const",
    "var",
    "import",
    "export",
    "type",
];

const TYPE_TERMINAL_KEYWORDS: &[&str] = &["this", "void", "undefined", "null", "never", "unknown", "any", "object"];

fn ts_span() -> TypeSpan {
    TypeSpan {
        value_op_terminators: VALUE_OP_TERMINATORS.to_vec(),
        stmt_keyword_terminators: STMT_KEYWORD_TERMINATORS.to_vec(),
        ..TypeSpan::into("types")
    }
}

fn type_position_rules() -> Vec<Rule> {
    let annotation = || type_span(ts_span());
    let return_span = || {
        type_span(TypeSpan {
            brace_exit_on_closer: true,
            type_terminal_keywords: TYPE_TERMINAL_KEYWORDS.to_vec(),
            ..ts_span()
        })
    };
    let heritage = || {
        type_span(TypeSpan {
            exit_on_comma: false,
            brace_exit_on_closer: true,
            type_terminal_keywords: TYPE_TERMINAL_KEYWORDS.to_vec(),
            ..ts_span()
        })
    };
    let cast = type_span(TypeSpan {
        exit_on_qmark: true,
        ..ts_span()
    });
    let generics = type_span(TypeSpan {
        enter_angle: true,
        exit_on_comma: false,
        exit_on_eq: false,
        verify_generic_args: true,
        ..ts_span()
    });
    let types = &[("types", "type")];
    let colon = |kinds: &[&'static str]| {
        Rule::new("punctuation")
            .value_ends_with(&[":"])
            .ternary_colon(false)
            .frame_kinds(kinds)
            .frame_direct()
    };
    let extends = || Rule::new("keyword").value(&["extends"]);
    let alias_eq = || {
        Rule::new("operator")
            .value(&["="])
            .stmt_flags_all(&["alias_head"])
            .frame_kinds(&["top"])
            .frame_direct()
    };
    vec![
        Rule::new("punctuation")
            .value_ends_with(&["):"])
            .ternary_colon(false)
            .when(return_span())
            .captures(types),
        Rule::new("punctuation")
            .value(&[":"])
            .ternary_colon(false)
            .before(ty_text("punctuation", &[")"]))
            .when(return_span())
            .captures(types),
        colon(&["paren"]).when(annotation()).captures(types),
        colon(&["class", "interface"]).when(annotation()).captures(types),
        colon(&["top"])
            .stmt_flags_all(&["var_decl"])
            .when(annotation())
            .captures(types),
        Rule::new("keyword")
            .value(&["as", "satisfies"])
            .when(cast)
            .captures(types),
        extends()
            .stmt_flags_all(&["iface_head"])
            .when(heritage())
            .captures(types),
        extends()
            .before(seq(vec![ty_text("operator", &["<"]), ty("identifier")]))
            .when(heritage())
            .captures(types),
        extends()
            .before(seq(vec![ty_text("punctuation", &[","]), ty("identifier")]))
            .when(heritage())
            .captures(types),
        Rule::new("keyword")
            .value(&["implements"])
            .when(heritage())
            .captures(types),
        Rule::new("operator")
            .value(&["<"])
            .before(ty("identifier"))
            .when(generics)
            .captures(types),
        alias_eq().before(ty("identifier")).when(annotation()).captures(types),
        alias_eq()
            .before(ty_text("operator", &[">"]))
            .when(annotation())
            .captures(types),
    ]
}

// ---------------------------------------------------------------------------
// tuple labels
// ---------------------------------------------------------------------------

const CH_COLON: u16 = 0x3a;
const CH_COMMA: u16 = 0x2c;
const CH_DOT: u16 = 0x2e;
const CH_QMARK: u16 = 0x3f;
const CH_BRACKET_OPEN: u16 = 0x5b;
const CH_BRACKET_CLOSE: u16 = 0x5d;

/// A label separator after `idx`: a lone `:`, `?:`, or `?` then `:`.
fn label_separator_follows(view: &TokenView, s: &Stream, idx: usize) -> bool {
    let id = ids();
    let Some(nxt) = view.next_non_trivia(idx + 1) else {
        return false;
    };
    let (st, len) = (s.start(nxt), s.end(nxt) - s.start(nxt));
    let c = view.input.get(st).copied();
    if s.ty(nxt) == id.punctuation {
        return len == 1 && c == Some(CH_COLON);
    }
    if s.ty(nxt) != id.operator || c != Some(CH_QMARK) {
        return false;
    }
    if len == 2 {
        return view.input[st + 1] == CH_COLON;
    }
    if len != 1 {
        return false;
    }
    view.next_non_trivia(nxt + 1)
        .is_some_and(|a| s.ty(a) == id.punctuation && view.input.get(s.start(a)) == Some(&CH_COLON))
}

fn ends_with_rest(input: &[u16], s: usize, e: usize) -> bool {
    e - s >= 3 && input[e - 3..e] == [CH_DOT; 3]
}

/// An index signature's `[`: directly in a brace body, closing onto a colon, not after a conditional `?`.
fn opens_index_signature(view: &TokenView, s: &Stream, frame_idx: usize, idx: usize) -> bool {
    let id = ids();
    let input = view.input;
    let f = s.frames.as_deref().unwrap();
    let frame = f.frames[frame_idx];
    if frame.parent < 0 || f.frames[frame.parent as usize].bracket != BRACKET_BRACE {
        return false;
    }
    let open = frame.enter_idx;
    if input.get(s.start(open as usize)) == Some(&CH_BRACKET_OPEN)
        && let Some(before) = view.prev_non_trivia(open as isize - 1)
        && s.ty(before) == id.operator
        && s.end(before) - s.start(before) == 1
        && input[s.start(before)] == CH_QMARK
    {
        return false;
    }
    let mut depth = 1;
    for j in idx + 1..view.count {
        if s.ty(j) != id.punctuation {
            continue;
        }
        let e = s.end(j);
        for p in s.start(j)..e {
            let c = input[p];
            if c == CH_BRACKET_OPEN {
                depth += 1;
            } else if c == CH_BRACKET_CLOSE {
                depth -= 1;
                if depth == 0 {
                    if p + 1 < e {
                        return input[p + 1] == CH_COLON;
                    }
                    return view
                        .next_non_trivia(j + 1)
                        .is_some_and(|a| s.ty(a) == id.punctuation && input.get(s.start(a)) == Some(&CH_COLON));
                }
            }
        }
    }
    false
}

/// `claim_tuple_labels_fn`: `start` in `[start: number]`, `[b?: T]`, `[...rest: T[]]` → property.
fn claim_tuple_labels(input: &[u16], s: &Stream, k: &mut Claims) {
    let id = ids();
    let Some(frames) = s.frames.as_deref() else {
        return;
    };
    if !k.has(id.identifier) || !k.has(id.punctuation) || !k.has(id.operator) {
        return;
    }
    let mut emit = Vec::new();
    {
        let view = TokenView::new(input, &s.tokens, &k.vocab, TRIVIA);
        let n = view.count;
        if frames.active_frame.len() < n {
            return;
        }
        for i in 0..n {
            if s.ty(i) != id.identifier {
                continue;
            }
            let frame_idx = frames.active_frame[i] as usize;
            if frames.frames[frame_idx].bracket != BRACKET_BRACKET || !label_separator_follows(&view, s, i) {
                continue;
            }
            let Some(prev) = view.prev_non_trivia(i as isize - 1) else {
                continue;
            };
            let (ps, pe) = (s.start(prev), s.end(prev));
            if s.ty(prev) == id.punctuation {
                let last = input[pe - 1];
                if last == CH_BRACKET_OPEN {
                    // only a first element can be an index signature's key.
                    if opens_index_signature(&view, s, frame_idx, i) {
                        continue;
                    }
                } else if last != CH_COMMA && !ends_with_rest(input, ps, pe) {
                    continue;
                }
            } else if s.ty(prev) != id.operator || pe - ps != 3 || !ends_with_rest(input, ps, pe) {
                continue;
            }
            emit.push(i);
        }
    }
    if emit.is_empty() {
        return;
    }
    let property = k.ensure(id.property);
    let prec = precedence_for("property");
    for t in emit {
        k.emit(t, property, prec);
    }
}

/// `claim_ts_property_scope`: claim_property_scope plus tuple labels, one batch member.
fn claim_ts_property_scope() -> Pass {
    let scope = claim_property_scope();
    Pass::claim(move |input, s, k| {
        scope(input, s, k);
        claim_tuple_labels(input, s, k);
    })
}

// ---------------------------------------------------------------------------
// generic calls + angle retagging
// ---------------------------------------------------------------------------

/// The `>` closing the angle group opened at `lt` (`>>`/`>>>` close several), or `None` on a `;`/unbalanced
/// `}` at brace depth 0 or at the end. `angles` collects every `<` / close token walked.
fn close_angles(view: &TokenView, s: &Stream, lt: usize, mut angles: Option<&mut Vec<usize>>) -> Option<usize> {
    let id = ids();
    let mut depth: i64 = 1;
    let mut brace_depth = 0;
    for j in lt + 1..view.count {
        if view.is_trivia(j) {
            continue;
        }
        let kk = view.kind_of(j);
        if kk == id.operator {
            if view.text_is(j, "<") {
                depth += 1;
                if let Some(a) = angles.as_deref_mut() {
                    a.push(j);
                }
            } else if brace_depth == 0 && (view.text_is(j, ">") || view.text_is(j, ">>") || view.text_is(j, ">>>")) {
                depth -= (s.end(j) - s.start(j)) as i64;
                if let Some(a) = angles.as_deref_mut() {
                    a.push(j);
                }
                if depth <= 0 {
                    return Some(j);
                }
            }
        } else if kk == id.punctuation {
            for &ch in &view.input[s.start(j)..s.end(j)] {
                if ch == b'{' as u16 {
                    brace_depth += 1;
                } else if ch == b'}' as u16 {
                    if brace_depth == 0 {
                        return None;
                    }
                    brace_depth -= 1;
                } else if ch == b';' as u16 && brace_depth == 0 {
                    return None;
                }
            }
        }
    }
    None
}

/// `promote_ts_generic_calls`: `ident<…>(` → function.
fn promote_ts_generic_calls(input: &[u16], mut s: Stream) -> Stream {
    let id = ids();
    if !s.has(id.identifier) || !s.has(id.operator) || !s.has(id.punctuation) {
        return s;
    }
    let function = s.ensure(id.function);
    // Writes land only on the identifier being visited; nothing re-reads it, so applying after is identical.
    let mut writes = Vec::new();
    {
        let view = TokenView::new(input, &s.tokens, &s.vocab, TRIVIA);
        for i in 0..view.count {
            if view.is_trivia(i) || view.kind_of(i) != id.identifier {
                continue;
            }
            let Some(lt) = view.next_non_trivia(i + 1) else {
                continue;
            };
            if view.kind_of(lt) != id.operator || !view.text_is(lt, "<") {
                continue;
            }
            let Some(close) = close_angles(&view, &s, lt, None) else {
                continue;
            };
            if let Some(after) = view.next_non_trivia(close + 1)
                && view.kind_of(after) == id.punctuation
                && input[s.start(after)] == b'(' as u16
            {
                writes.push(i);
            }
        }
    }
    for w in writes {
        s.tokens[w * 3] = function;
    }
    s
}

/// `retag_generic_angles`: `<` / `>` delimiting type arguments become punctuation.
fn retag_generic_angles(input: &[u16], mut s: Stream) -> Stream {
    let id = ids();
    if !s.has(id.operator) || !s.has(id.punctuation) {
        return s;
    }
    let names = [id.identifier, id.ty, id.class_name, id.function];
    // Writes are operator → punctuation at or before the group just closed; later reads only look past it
    // (or at name kinds), so applying after the walk is identical.
    let mut writes = Vec::new();
    {
        let view = TokenView::new(input, &s.tokens, &s.vocab, TRIVIA);
        let n = view.count;
        let after_acceptable = |after: Option<usize>| {
            let Some(a) = after else { return true };
            let k = view.kind_of(a);
            if k == id.punctuation {
                return input[s.start(a)..s.end(a)]
                    .first()
                    .is_some_and(|c| b"(){}[],;.:".contains(&(*c as u8)) && *c < 128);
            }
            if k == id.operator {
                return ["=", "=>", "?:", "|", "&", ">", ">>", ">>>", "?", "!"]
                    .iter()
                    .any(|t| view.text_is(a, t));
            }
            k == id.keyword && (view.text_is(a, "extends") || view.text_is(a, "implements"))
        };
        let mut i = 0;
        while i < n {
            if view.is_trivia(i) || view.kind_of(i) != id.operator || !view.text_is(i, "<") {
                i += 1;
                continue;
            }
            if !view
                .prev_non_trivia(i as isize - 1)
                .is_some_and(|p| names.contains(&view.kind_of(p)))
            {
                i += 1;
                continue;
            }
            let mut angles = vec![i];
            let Some(close) = close_angles(&view, &s, i, Some(&mut angles)) else {
                i += 1;
                continue;
            };
            if !after_acceptable(view.next_non_trivia(close + 1)) {
                i += 1;
                continue;
            }
            writes.extend(angles);
            i = close + 1;
        }
    }
    for w in writes {
        s.tokens[w * 3] = id.punctuation;
    }
    s
}

pub(super) fn passes() -> Vec<Pass> {
    vec![
        ts_frame_track(),
        classify_reserved_names(),
        promote_js_constants(),
        Pass::claim(promote_js_namespaces),
        promote_by_text_set("identifier", "type", BUILTIN_TYPES),
        function_variables(),
        Pass::claim(promote_js_const_bindings),
        claim_ts_property_scope(),
        rewrite_types(type_position_rules(), TRIVIA),
        Pass::apply(promote_ts_type_only_bindings),
        Pass::apply(promote_ts_generic_calls),
        Pass::claim(class_name_promoter),
        promote_js_parameters(),
        Pass::apply(retag_generic_angles),
        embed_groups(),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Typescript, "typescript");
    }
}
