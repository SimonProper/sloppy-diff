//! owner: D3a-WP5 — 30 §6.6 javascript reclassifiers (`@twinkleplop/javascript@0.1.4` `src/reclassifiers.ts`):
//! js_frame_track, classify_reserved_names, then one claim batch (constants, function variables, const bindings,
//! property scope, class names, parameters, namespaces), then the tagged-template / JSDoc embedder. The pieces
//! typescript reuses are `pub(super)`.

use std::sync::{Arc, OnceLock};

use super::super::compile::{Compiled, compile};
use super::super::grammar::Grammar;
use super::super::reclass::embed::{Group, LanguageFn, Region, embed_interleaved};
use super::super::reclass::frame::{
    Angles, AtStartSpec, BraceKindRule, BraceKindScan, BraceKindSpec, FrameSpec, ScanStep, ScanTo, frame_track,
};
use super::super::reclass::prims::promote_by_upper_snake_case;
use super::super::reclass::rewrite::{
    FindOpen, Params, Pat, Rule, any_of, balanced_parens, capture, not, optional, params, rewrite_types, rewriter, seq,
    ty, ty_text,
};
use super::super::reclass::{Claims, Pass, Stream, Sym, TokenView, apply_claims, precedence_for, sym, text_is};
use super::super::vm;
use super::language_fn;
use crate::highlight::{HighlightError, Language};

pub(super) const TRIVIA: &[&str] = &["comment"];

// ---------------------------------------------------------------------------
// function-variable detection
// ---------------------------------------------------------------------------

/// `function_variable_rules`: `ident = arrow | function` rewrites `ident` to `function`.
fn function_variable_rules() -> Vec<Rule> {
    let function_expression = any_of(vec![
        ty_text("keyword", &["function"]),
        seq(vec![ty_text("keyword", &["async"]), ty_text("keyword", &["function"])]),
    ]);
    let arrow_function = any_of(vec![
        seq(vec![balanced_parens('(', ')'), ty_text("operator", &["=>"])]),
        seq(vec![
            ty_text("keyword", &["async"]),
            balanced_parens('(', ')'),
            ty_text("operator", &["=>"]),
        ]),
        seq(vec![ty("identifier"), ty_text("operator", &["=>"])]),
        seq(vec![
            ty_text("keyword", &["async"]),
            ty("identifier"),
            ty_text("operator", &["=>"]),
        ]),
    ]);
    vec![
        Rule::new("identifier")
            .when(seq(vec![
                ty_text("operator", &["="]),
                any_of(vec![function_expression, arrow_function]),
            ]))
            .to("function"),
    ]
}

// ---------------------------------------------------------------------------
// property claim pass — scope-aware, declarative
// ---------------------------------------------------------------------------

/// `x:`, `x?:` (one operator token or split `?` + `:`).
fn member_colon() -> Pat {
    any_of(vec![
        ty_text("punctuation", &[":"]),
        ty_text("operator", &["?:"]),
        seq(vec![ty_text("operator", &["?"]), ty_text("punctuation", &[":"])]),
    ])
}

fn function_value() -> Pat {
    seq(vec![
        optional(ty_text("keyword", &["async"])),
        any_of(vec![
            ty_text("keyword", &["function"]),
            seq(vec![ty("identifier"), ty_text("operator", &["=>"])]),
            seq(vec![balanced_parens('(', ')'), ty_text("operator", &["=>"])]),
        ]),
    ])
}

const NAMED_MEMBER_KINDS: &[&str] = &["object", "interface", "type_literal"];
const METHOD_MEMBER_KINDS: &[&str] = &["class", "interface", "object"];

fn property_scope_rules() -> Vec<Rule> {
    vec![
        Rule::new("identifier")
            .at_start()
            .frame_kinds(&["object"])
            .frame_direct()
            .when(seq(vec![member_colon(), function_value()]))
            .to("function"),
        Rule::new("identifier")
            .at_start()
            .frame_kinds(&["object", "interface", "type_literal"])
            .frame_direct()
            .when(seq(vec![
                member_colon(),
                not(ty_text(
                    "keyword",
                    &["for", "while", "do", "if", "switch", "try", "with"],
                )),
            ]))
            .to("property"),
    ]
}

fn reserved_name_rules() -> Vec<Rule> {
    vec![
        Rule::new("keyword")
            .value(&["new"])
            .at_start()
            .frame_kinds(&["interface"])
            .frame_direct()
            .when(balanced_parens('(', ')'))
            .to("keyword"),
        Rule::new("keyword")
            .at_start()
            .frame_kinds(METHOD_MEMBER_KINDS)
            .frame_direct()
            .when(balanced_parens('(', ')'))
            .to("function"),
        Rule::new("keyword")
            .at_start()
            .frame_kinds(NAMED_MEMBER_KINDS)
            .frame_direct()
            .when(member_colon())
            .to("identifier"),
        Rule::new("boolean")
            .at_start()
            .frame_kinds(NAMED_MEMBER_KINDS)
            .frame_direct()
            .when(member_colon())
            .to("identifier"),
    ]
}

fn generator_star_rules() -> Vec<Rule> {
    vec![
        Rule::new("keyword")
            .value(&["function", "yield", "static", "async"])
            .when(capture("star", ty_text("operator", &["*"])))
            .captures(&[("star", "keyword")]),
        Rule::new("operator")
            .value(&["*"])
            .at_start()
            .frame_kinds(&["class", "object"])
            .frame_direct()
            .to("keyword"),
    ]
}

/// `classify_reserved_names`: the reserved-name and generator-star rules in apply mode (a barrier).
pub(super) fn classify_reserved_names() -> Pass {
    let mut rules = reserved_name_rules();
    rules.extend(generator_star_rules());
    let f = rewriter(rules, TRIVIA);
    Pass::apply(move |input, mut s| {
        apply_claims(input, &mut s, &f);
        s
    })
}

/// `claim_property_scope.__claim`.
pub(super) fn claim_property_scope() -> impl Fn(&[u16], &Stream, &mut Claims) + Send + Sync + use<> {
    rewriter(property_scope_rules(), TRIVIA)
}

// ---------------------------------------------------------------------------
// frame spec
// ---------------------------------------------------------------------------

const TYPE_EXPR_KEYWORDS: &[&str] = &[
    "void",
    "null",
    "undefined",
    "this",
    "typeof",
    "keyof",
    "readonly",
    "infer",
    "is",
    "asserts",
];

const TYPE_TAIL_KEYWORDS: &[&str] = &["void", "null", "undefined", "this"];

fn step(ty: &'static str, texts: Option<&[&'static str]>, chars: Option<&'static str>) -> ScanStep {
    ScanStep {
        ty,
        texts: texts.map(<[_]>::to_vec),
        chars,
    }
}

fn return_type_scan() -> BraceKindScan {
    BraceKindScan {
        over: vec![
            step("identifier", None, None),
            step("type", None, None),
            step("keyword", Some(TYPE_EXPR_KEYWORDS), None),
            step("string", None, None),
            step("number", None, None),
            step("boolean", None, None),
            step("operator", Some(&["|", "&", "<", ">", ">>", ">>>"]), None),
            step("punctuation", None, Some(".[],")),
        ],
        to: ScanTo {
            ty: "punctuation",
            last_char_in: Some(":"),
            preceded_by_char_in: Some(")"),
            ..ScanTo::default()
        },
        max: None,
    }
}

fn case_label_scan() -> BraceKindScan {
    BraceKindScan {
        over: vec![
            step("identifier", None, None),
            step("string", None, None),
            step("number", None, None),
            step("boolean", None, None),
            step("keyword", Some(&["this", "null", "undefined"]), None),
            step("operator", Some(&["-"]), None),
            step("punctuation", None, Some(".")),
        ],
        to: ScanTo {
            ty: "keyword",
            texts: Some(vec!["case", "default"]),
            ..ScanTo::default()
        },
        max: None,
    }
}

const MEMBER_LEADING_KEYWORDS: &[&str] = &[
    "get",
    "set",
    "async",
    "readonly",
    "public",
    "private",
    "protected",
    "static",
    "abstract",
    "override",
    "accessor",
    "declare",
];

fn prev_rule(prev_type: &'static str, kind: &'static str) -> BraceKindRule {
    BraceKindRule {
        prev_type,
        kind,
        ..BraceKindRule::default()
    }
}

/// `js_frame_spec`, shared by JS/TS/TSX.
pub(super) fn js_frame_spec() -> FrameSpec {
    let return_scan = || Some(return_type_scan());
    let mut transparent_keywords = MEMBER_LEADING_KEYWORDS.to_vec();
    transparent_keywords.extend(["class", "interface"]);
    FrameSpec {
        punct_type: "punctuation",
        paren: Some(('(', ')')),
        brace: Some(('{', '}')),
        bracket: Some(('[', ']')),
        brace_kinds: Some(BraceKindSpec {
            body_markers: vec![("keyword", "class", "class"), ("keyword", "interface", "interface")],
            marker_reset_chars: ";,:",
            pending_in_angles_kind: Some("type_literal"),
            angles: Some(Angles {
                ty: "operator",
                open: "<",
                closes: vec![(">", 1), (">>", 2), (">>>", 3)],
                reset_chars: ";",
            }),
            prev_rules: vec![
                BraceKindRule {
                    prev_texts: Some(vec!["=>"]),
                    ..prev_rule("operator", "block")
                },
                BraceKindRule {
                    prev_last_char_in: Some("$"),
                    ..prev_rule("punctuation", "block")
                },
                BraceKindRule {
                    prev_texts: Some(vec![":"]),
                    in_kinds: Some(vec!["block"]),
                    scan_back: Some(case_label_scan()),
                    ..prev_rule("punctuation", "block")
                },
                BraceKindRule {
                    prev_texts: Some(vec![":"]),
                    ..prev_rule("punctuation", "type_literal")
                },
                BraceKindRule {
                    prev_texts: Some(vec!["do", "try", "else", "finally"]),
                    ..prev_rule("keyword", "block")
                },
                BraceKindRule {
                    prev_last_char_in: Some(")"),
                    ..prev_rule("punctuation", "block")
                },
                BraceKindRule {
                    scan_back: return_scan(),
                    ..prev_rule("identifier", "block")
                },
                BraceKindRule {
                    scan_back: return_scan(),
                    ..prev_rule("type", "block")
                },
                BraceKindRule {
                    prev_texts: Some(TYPE_TAIL_KEYWORDS.to_vec()),
                    scan_back: return_scan(),
                    ..prev_rule("keyword", "block")
                },
                BraceKindRule {
                    prev_texts: Some(vec![">", ">>", ">>>"]),
                    scan_back: return_scan(),
                    ..prev_rule("operator", "block")
                },
                BraceKindRule {
                    prev_last_char_in: Some("]"),
                    scan_back: return_scan(),
                    ..prev_rule("punctuation", "block")
                },
            ],
            default_kind: "object",
            start_kind: Some("block"),
        }),
        at_start: Some(AtStartSpec {
            transparent_types: Vec::new(),
            transparent_texts_for_type: vec![("keyword", transparent_keywords), ("operator", vec!["*"])],
            reset_chars: ",;",
            rearm_after_close_kinds: Some(vec!["class", "interface"]),
        }),
        ternary: None,
        stmt_flags: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// tagged template + JSDoc embedding
// ---------------------------------------------------------------------------

const BACKTICK: u16 = b'`' as u16;

/// `scan_tagged_template`: `` html`…` `` / `` css`…` `` starting at host token `i`.
fn scan_tagged_template(input: &[u16], s: &Stream, i: usize) -> Option<Group> {
    let (identifier, template, punctuation) = (sym("identifier"), sym("template"), sym("punctuation"));
    if !s.has(identifier) || !s.has(template) || !s.has(punctuation) {
        return None;
    }
    let count = s.count();
    if i >= count || s.ty(i) != identifier {
        return None;
    }
    let language = if text_is(input, s.start(i), s.end(i), "html") {
        language_fn(Language::Html)
    } else if text_is(input, s.start(i), s.end(i), "css") {
        language_fn(Language::Css)
    } else {
        return None;
    };
    let first_chunk = i + 1;
    if first_chunk >= count || s.ty(first_chunk) != template {
        return None;
    }
    let first_start = s.start(first_chunk);
    if input.get(first_start) != Some(&BACKTICK) {
        return None;
    }
    let mut regions = vec![Region::Synthetic {
        source_start: first_start,
        source_end: first_start + 1,
        type_name: "template",
    }];
    let mut k = first_chunk;
    let mut in_hole = false;
    let mut depth = 0i64;
    let (mut hole_tok_start, mut hole_source_start) = (0, 0);
    while k < count {
        let (tk, ts, te) = (s.ty(k), s.start(k), s.end(k));
        if !in_hole {
            if tk == template {
                let start_offset = usize::from(k == first_chunk);
                let has_closing = te - ts > start_offset && input[te - 1] == BACKTICK;
                let content_start = ts + start_offset;
                let content_end = if has_closing { te - 1 } else { te };
                if content_end > content_start {
                    regions.push(Region::Content {
                        source_start: content_start,
                        source_end: content_end,
                    });
                }
                k += 1;
                if has_closing {
                    regions.push(Region::Synthetic {
                        source_start: te - 1,
                        source_end: te,
                        type_name: "template",
                    });
                    return Some(Group {
                        token_start: first_chunk,
                        token_end: k,
                        regions,
                        language: Some(language),
                    });
                }
            } else if tk == punctuation && text_is(input, ts, te, "${") {
                in_hole = true;
                hole_tok_start = k;
                hole_source_start = ts;
                depth = 1;
                k += 1;
            } else {
                return None;
            }
        } else {
            if tk == punctuation {
                for &ch in &input[ts..te] {
                    if ch == b'{' as u16 {
                        depth += 1;
                    } else if ch == b'}' as u16 {
                        depth -= 1;
                    }
                }
                if depth == 0 {
                    regions.push(Region::Hole {
                        source_start: hole_source_start,
                        source_end: te,
                        token_start: hole_tok_start,
                        token_end: k + 1,
                    });
                    in_hole = false;
                }
            }
            k += 1;
        }
    }
    None
}

/// The jsdoc grammar (`src/jsdoc.ts` @0.1.4): `JSON.stringify` of its `define_grammar` result, the format
/// tools/twinkleplop/dump.mjs writes for the language grammars.
const JSDOC_GRAMMAR: &str = r#"{"name":"jsdoc","states":{"line_start":{"rules":[{"token":"comment","match":[" ","\t","\r","\n","*"]},{"match":["@param","@arg","@argument","@property","@prop"],"boundary":true,"token":"keyword","state":"after_name_tag","exit":true},{"match":["@typedef","@callback","@template"],"boundary":true,"token":"keyword","state":"after_type_tag","exit":true},{"state":"tag","exit":true,"token":"keyword","match":"@"},{"any":true,"state":"prose","exit":true}]},"tag":{"rules":[{"token":"keyword","match":["-","_"],"range":[["a","z"],["A","Z"],["0","9"]]},{"any":true,"state":"after_tag","exit":true}]},"after_tag":{"rules":[{"token":"comment","match":[" ","\t"]},{"state":"type_expr","token":"punctuation","match":"{"},{"state":"line_start","exit":true,"token":"comment","match":"\n"},{"any":true,"state":"prose","exit":true}]},"after_name_tag":{"rules":[{"token":"comment","match":[" ","\t"]},{"state":"type_expr","token":"punctuation","match":"{"},{"token":"punctuation","match":"["},{"state":"line_start","exit":true,"token":"comment","match":"\n"},{"state":"name","exit":true,"match":["_","$"],"range":[["a","z"],["A","Z"]]},{"any":true,"state":"prose","exit":true}]},"after_type_tag":{"rules":[{"token":"comment","match":[" ","\t"]},{"state":"type_expr","token":"punctuation","match":"{"},{"state":"line_start","exit":true,"token":"comment","match":"\n"},{"state":"type_name","exit":true,"match":["_","$"],"range":[["a","z"],["A","Z"]]},{"any":true,"state":"prose","exit":true}]},"name":{"rules":[{"token":"parameter","match":["_","$","."],"range":[["a","z"],["A","Z"],["0","9"]]},{"any":true,"state":"prose","exit":true}]},"type_name":{"rules":[{"token":"type","match":["_","$","."],"range":[["a","z"],["A","Z"],["0","9"]]},{"any":true,"state":"prose","exit":true}]},"type_expr":{"rules":[{"exit":true,"token":"punctuation","match":"}"},{"state":"type_expr","token":"punctuation","match":"{"},{"state":"inline_tag","exit":true,"token":"keyword","match":"@"},{"token":"type","match":["_","$","."],"range":[["a","z"],["A","Z"],["0","9"]]},{"token":"punctuation","match":["<",">","[","]","(",")",",","|","&","=","?","!","*",":",";","'","\""]},{"token":"comment","match":[" ","\t","\r","\n","*"]},{"any":true,"token":"comment"}]},"inline_tag":{"rules":[{"token":"keyword","match":"-","range":[["a","z"],["A","Z"],["0","9"]]},{"any":true,"state":"type_expr","exit":true}]},"prose":{"rules":[{"state":"line_start","exit":true,"token":"comment","match":"\n"},{"any":true,"token":"comment"}]}}}"#;

/// `create_language(compile(jsdoc_grammar))()`: the jsdoc grammar with no reclassifiers, compiled on first use.
fn jsdoc_language() -> LanguageFn {
    static JSDOC: OnceLock<Result<(Compiled, Vec<Sym>), String>> = OnceLock::new();
    Arc::new(|units: &[u16]| {
        let compiled = JSDOC.get_or_init(|| {
            let g = compile(&Grammar::parse(JSDOC_GRAMMAR)?)?;
            let syms = g.token_types.iter().map(|t| sym(t)).collect();
            Ok((g, syms))
        });
        let tokens = compiled
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|(g, syms)| vm::tokenize(units, g).map(|t| (t, syms)));
        match tokens {
            Ok((mut tokens, syms)) => {
                for t in tokens.iter_mut().step_by(3) {
                    *t = syms[*t as usize];
                }
                Stream {
                    tokens,
                    vocab: syms.clone(),
                    frames: None,
                    failure: None,
                }
            }
            Err(e) => Stream {
                failure: Some(HighlightError(e)),
                ..Stream::default()
            },
        }
    })
}

/// `scan_jsdoc`: a `/**` comment body re-tokenized by the jsdoc grammar.
fn scan_jsdoc(input: &[u16], s: &Stream, i: usize, jsdoc: &LanguageFn) -> Option<Group> {
    let comment = sym("comment");
    if !s.has(comment) || i >= s.count() || s.ty(i) != comment {
        return None;
    }
    let (start, end) = (s.start(i), s.end(i));
    if end - start <= 3 || !text_is(input, start, start + 3, "/**") {
        return None;
    }
    Some(Group {
        token_start: i,
        token_end: i + 1,
        regions: vec![
            Region::Synthetic {
                source_start: start,
                source_end: start + 3,
                type_name: "comment",
            },
            Region::Content {
                source_start: start + 3,
                source_end: end,
            },
        ],
        language: Some(jsdoc.clone()),
    })
}

/// `embed_interleaved({scan: scan_embedded_groups})`.
pub(super) fn embed_groups() -> Pass {
    let jsdoc = jsdoc_language();
    embed_interleaved(
        Box::new(move |input, s, i| scan_tagged_template(input, s, i).or_else(|| scan_jsdoc(input, s, i, &jsdoc))),
        None,
        ' ',
    )
}

// ---------------------------------------------------------------------------
// claim producers
// ---------------------------------------------------------------------------

/// Syms the imperative passes compare against, interned once.
pub(super) struct Ids {
    pub identifier: Sym,
    pub keyword: Sym,
    pub punctuation: Sym,
    pub operator: Sym,
    pub ty: Sym,
    pub function: Sym,
    pub class_name: Sym,
    pub constant: Sym,
    pub namespace: Sym,
    pub property: Sym,
}

pub(super) fn ids() -> &'static Ids {
    static IDS: OnceLock<Ids> = OnceLock::new();
    IDS.get_or_init(|| Ids {
        identifier: sym("identifier"),
        keyword: sym("keyword"),
        punctuation: sym("punctuation"),
        operator: sym("operator"),
        ty: sym("type"),
        function: sym("function"),
        class_name: sym("class_name"),
        constant: sym("constant"),
        namespace: sym("namespace"),
        property: sym("property"),
    })
}

/// `class_name_promoter`: class/interface heads, heritage lists, `new X`, `instanceof X`.
pub(super) fn class_name_promoter(input: &[u16], s: &Stream, k: &mut Claims) {
    let id = ids();
    let n = s.count();
    if n == 0 || !k.has(id.identifier) || !k.has(id.keyword) {
        return;
    }
    let class_name = k.ensure(id.class_name);
    let prec = precedence_for("class_name");
    let view = TokenView::new(input, &s.tokens, &k.vocab, TRIVIA);
    let skip = |from: usize| view.next_non_trivia(from);
    let is_name = |j: Option<usize>| j.is_some_and(|j| [id.identifier, id.ty, id.function].contains(&view.kind_of(j)));
    let is = |j: Option<usize>, t: Sym, text: &str| j.is_some_and(|j| view.kind_of(j) == t && view.text_is(j, text));
    // a balanced `<…>` group at `from`; the index after its `>`.
    let skip_angles = |from: usize| -> usize {
        if from >= n || !is(Some(from), id.operator, "<") {
            return from;
        }
        let mut depth = 1;
        let mut j = from + 1;
        while j < n && depth > 0 {
            if !view.is_trivia(j) && view.kind_of(j) == id.operator {
                if view.text_is(j, "<") {
                    depth += 1;
                } else if view.text_is(j, ">") {
                    depth -= 1;
                }
            }
            j += 1;
        }
        j
    };
    // a dotted chain `a.b.C`: its last name; the index after the chain.
    let promote_chain_last = |from: usize, emit: &mut Vec<usize>| -> usize {
        let mut j = skip(from);
        let mut last = None;
        while is_name(j) {
            last = j;
            j = skip(j.unwrap() + 1);
            if is(j, id.punctuation, ".") {
                j = skip(j.unwrap() + 1);
                continue;
            }
            break;
        }
        emit.extend(last);
        j.unwrap_or(n)
    };
    let mut emit = Vec::new();
    for i in 0..n {
        if view.is_trivia(i) || view.kind_of(i) != id.keyword {
            continue;
        }
        if view.text_is(i, "class") || view.text_is(i, "interface") {
            let mut j = skip(i + 1);
            if is_name(j) {
                emit.push(j.unwrap());
                j = skip(j.unwrap() + 1);
            }
            if is(j, id.operator, "<") {
                j = skip(skip_angles(j.unwrap()));
            }
            for _ in 0..2 {
                j = j.and_then(skip);
                if is(j, id.keyword, "extends") || is(j, id.keyword, "implements") {
                    // promote_list: comma-separated `chain [<…>]` entries.
                    let mut m = skip(j.unwrap() + 1);
                    while is_name(m) {
                        m = skip(promote_chain_last(m.unwrap(), &mut emit));
                        if is(m, id.operator, "<") {
                            m = skip(skip_angles(m.unwrap()));
                        }
                        if is(m, id.punctuation, ",") {
                            m = skip(m.unwrap() + 1);
                            continue;
                        }
                        break;
                    }
                    j = Some(m.unwrap_or(n));
                    continue;
                }
                break;
            }
            continue;
        }
        if view.text_is(i, "new") || view.text_is(i, "instanceof") {
            promote_chain_last(i + 1, &mut emit);
        }
    }
    for t in emit {
        k.emit(t, class_name, prec);
    }
}

/// `module_star_after`: the whole-module `*` after the import/export keyword at `i`.
fn module_star_after(view: &TokenView, i: usize, id: &Ids) -> Option<usize> {
    let mut j = view.next_non_trivia(i + 1)?;
    let k = view.next_non_trivia(j + 1);
    if let Some(kk) = k
        && view.kind_of(kk) == id.punctuation
        && view.text_is(kk, ",")
    {
        j = view.next_non_trivia(kk + 1)?;
    } else if view.text_is(j, "type") {
        j = k?;
    }
    (view.kind_of(j) == id.operator && view.text_is(j, "*")).then_some(j)
}

const CONST_BINDING_PREC: i32 = 25;

/// `promote_js_const_bindings`: names bound by `const` (incl. destructuring) and `import * …` stars.
pub(super) fn promote_js_const_bindings(input: &[u16], s: &Stream, k: &mut Claims) {
    let id = ids();
    if !k.has(id.identifier) || !k.has(id.keyword) || !k.has(id.operator) || !k.has(id.punctuation) {
        return;
    }
    let constant = k.ensure(id.constant);
    let module_star_prec = precedence_for("constant");
    let view = TokenView::new(input, &s.tokens, &k.vocab, TRIVIA);
    let n = view.count;
    let mut emit: Vec<(usize, i32)> = Vec::new();
    for i in 0..n {
        if view.is_trivia(i) || view.kind_of(i) != id.keyword {
            continue;
        }
        if view.text_is(i, "import") || view.text_is(i, "export") {
            if let Some(star) = module_star_after(&view, i, id) {
                emit.push((star, module_star_prec));
            }
            continue;
        }
        if !view.text_is(i, "const") {
            continue;
        }
        // destructuring depth; whether each open bracket is `{` (where `key:` is the source, not a binding).
        let mut depth = 0usize;
        let mut is_object_pattern: Vec<bool> = Vec::new();
        let mut angle_depth = 0usize;
        let mut at_binding_start = true;
        let mut skipping_rhs = false;
        let mut skip_base_depth = 0usize;
        let Some(mut k) = view.next_non_trivia(i + 1) else {
            continue;
        };
        'walk: while k < n {
            if view.is_trivia(k) {
                k += 1;
                continue;
            }
            let kind = view.kind_of(k);
            if kind == id.punctuation {
                for &ch in &input[s.start(k)..s.end(k)] {
                    match ch {
                        0x7b | 0x5b => {
                            depth += 1;
                            is_object_pattern.push(ch == 0x7b);
                            at_binding_start = true;
                        }
                        0x28 => {
                            depth += 1;
                            is_object_pattern.push(false);
                            at_binding_start = false;
                        }
                        0x7d | 0x5d | 0x29 => {
                            if depth == 0 {
                                break 'walk;
                            }
                            depth -= 1;
                            is_object_pattern.pop();
                            if skipping_rhs && depth < skip_base_depth {
                                skipping_rhs = false;
                            }
                            at_binding_start = false;
                        }
                        0x2c => {
                            if skipping_rhs && depth == skip_base_depth && angle_depth == 0 {
                                skipping_rhs = false;
                            }
                            if !skipping_rhs {
                                at_binding_start = true;
                            }
                        }
                        0x3b => {
                            if depth == 0 {
                                break 'walk;
                            }
                        }
                        0x3a => {
                            if depth > 0 && is_object_pattern.last() == Some(&true) {
                                at_binding_start = true;
                            } else if !skipping_rhs {
                                skipping_rhs = true;
                                skip_base_depth = depth;
                            }
                        }
                        _ => at_binding_start = false,
                    }
                }
                k += 1;
                continue;
            }
            if kind == id.operator {
                if view.text_is(k, "<") {
                    angle_depth += 1;
                } else if view.text_is(k, ">") {
                    angle_depth = angle_depth.saturating_sub(1);
                } else if view.text_is(k, ">>") {
                    angle_depth = angle_depth.saturating_sub(2);
                } else if view.text_is(k, ">>>") {
                    angle_depth = angle_depth.saturating_sub(3);
                } else if view.text_is(k, "=") && !skipping_rhs {
                    skipping_rhs = true;
                    skip_base_depth = depth;
                } else if view.text_is(k, "...") && !skipping_rhs {
                    at_binding_start = true;
                    k += 1;
                    continue;
                }
                at_binding_start = false;
                k += 1;
                continue;
            }
            if kind == id.keyword {
                // `for (const x of xs)`: stop before the iterable.
                if depth == 0 && (view.text_is(k, "of") || view.text_is(k, "in")) {
                    break;
                }
                at_binding_start = false;
                k += 1;
                continue;
            }
            if kind == id.identifier && !skipping_rhs && at_binding_start {
                let in_object_pattern = depth > 0 && is_object_pattern.last() == Some(&true);
                let is_source_key = in_object_pattern
                    && view
                        .next_non_trivia(k + 1)
                        .is_some_and(|nx| view.kind_of(nx) == id.punctuation && view.text_is(nx, ":"));
                if !is_source_key {
                    emit.push((k, CONST_BINDING_PREC));
                }
            }
            at_binding_start = false;
            k += 1;
        }
    }
    for (t, p) in emit {
        k.emit(t, constant, p);
    }
}

const NAMESPACE_PREC: i32 = 46;

/// `promote_js_namespaces`: `import * as X`, `export * as X`, `namespace X`, `module X`.
pub(super) fn promote_js_namespaces(input: &[u16], s: &Stream, k: &mut Claims) {
    let id = ids();
    if !k.has(id.identifier) || !k.has(id.keyword) {
        return;
    }
    let namespace = k.ensure(id.namespace);
    let view = TokenView::new(input, &s.tokens, &k.vocab, TRIVIA);
    let mut emit = Vec::new();
    for i in 0..view.count {
        if view.is_trivia(i) || view.kind_of(i) != id.keyword {
            continue;
        }
        if view.text_is(i, "import") || view.text_is(i, "export") {
            let Some(j) = module_star_after(&view, i, id) else {
                continue;
            };
            let Some(as_) = view.next_non_trivia(j + 1) else {
                continue;
            };
            if view.kind_of(as_) != id.keyword || !view.text_is(as_, "as") {
                continue;
            }
            if let Some(name) = view.next_non_trivia(as_ + 1)
                && view.kind_of(name) == id.identifier
            {
                emit.push(name);
            }
            continue;
        }
        if (view.text_is(i, "namespace") || view.text_is(i, "module"))
            && let Some(name) = view.next_non_trivia(i + 1)
            && view.kind_of(name) == id.identifier
        {
            emit.push(name);
        }
    }
    for t in emit {
        k.emit(t, namespace, NAMESPACE_PREC);
    }
}

// ---------------------------------------------------------------------------
// parameters
// ---------------------------------------------------------------------------

fn param_walk() -> Params {
    Params {
        default_introducer: Some("="),
        transparent_texts_for_type: vec![("operator", vec!["..."]), ("keyword", MEMBER_LEADING_KEYWORDS.to_vec())],
        ..Params::into("p")
    }
}

const MEMBER_BRACE_KINDS: &[&str] = &["class", "object", "interface"];

fn member_method_rule(type_name: &str, value: Option<&[&str]>) -> Rule {
    let r = Rule::new(type_name);
    let r = match value {
        Some(v) => r.value(v),
        None => r,
    };
    r.at_start()
        .frame_kinds(MEMBER_BRACE_KINDS)
        .frame_direct()
        .when(params(Params {
            skip_generics: true,
            ..param_walk()
        }))
        .captures(&[("p", "parameter")])
}

/// `promote_js_parameters`.
pub(super) fn promote_js_parameters() -> Pass {
    rewrite_types(
        vec![
            Rule::new("keyword")
                .value(&["function"])
                .when(seq(vec![
                    optional(ty_text("operator", &["*"])),
                    optional(any_of(vec![ty("identifier"), ty("function")])),
                    params(Params {
                        skip_generics: true,
                        ..param_walk()
                    }),
                ]))
                .captures(&[("p", "parameter")]),
            member_method_rule("identifier", None),
            member_method_rule("function", None),
            member_method_rule("keyword", Some(MEMBER_LEADING_KEYWORDS)),
            Rule::new("punctuation")
                .when(params(Params {
                    find_open: FindOpen::Arrow,
                    skip_ts_return_type: true,
                    skip_in_type_position: true,
                    ..param_walk()
                }))
                .captures(&[("p", "parameter")]),
            Rule::new("identifier")
                .when(ty_text("operator", &["=>"]))
                .to("parameter"),
            Rule::new("function").when(ty_text("operator", &["=>"])).to("parameter"),
        ],
        TRIVIA,
    )
}

pub(super) fn promote_js_constants() -> Pass {
    promote_by_upper_snake_case("identifier", "constant")
}

pub(super) fn function_variables() -> Pass {
    rewrite_types(function_variable_rules(), TRIVIA)
}

pub(super) fn passes() -> Vec<Pass> {
    vec![
        frame_track(js_frame_spec()),
        classify_reserved_names(),
        promote_js_constants(),
        function_variables(),
        Pass::claim(promote_js_const_bindings),
        Pass::claim(claim_property_scope()),
        Pass::claim(class_name_promoter),
        promote_js_parameters(),
        Pass::claim(promote_js_namespaces),
        embed_groups(),
    ]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Javascript, "javascript");
    }
}
