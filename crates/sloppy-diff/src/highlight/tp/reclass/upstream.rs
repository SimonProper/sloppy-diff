//! owner: D3a-WP4 — upstream core 0.2.1 `reclassifier.test.ts` cases for the parts no WP4 corpus exercises
//! (anchor frame/signal gates, `params`, `type_span`), on the same toy grammars.

use super::frame::{
    Angles, AtStartSpec, BRACKET_BRACE, BraceKindRule, BraceKindScan, BraceKindSpec, FrameSpec, FrameTable, ScanStep,
    ScanTo, StmtFlagSpec, TernarySpec, frame_track,
};
use super::rewrite::*;
use super::{Pass, Stream, name, run, sym, utf16};
use crate::highlight::tp::{compile, grammar, vm};

fn run_toy(grammar_json: &str, src: &str, passes: &[Pass]) -> Vec<(String, &'static str)> {
    let g = compile::compile(&grammar::Grammar::parse(grammar_json).unwrap()).unwrap();
    let units = utf16(src);
    let syms: Vec<u32> = g.token_types.iter().map(|t| sym(t)).collect();
    let mut tokens = vm::tokenize(&units, &g).unwrap();
    for t in tokens.iter_mut().step_by(3) {
        *t = syms[*t as usize];
    }
    let s = run(
        &units,
        Stream {
            tokens,
            vocab: syms,
            frames: None,
            failure: None,
        },
        passes,
    );
    (0..s.count())
        .map(|i| (String::from_utf16_lossy(&units[s.start(i)..s.end(i)]), name(s.ty(i))))
        .collect()
}

fn ty_of(t: &[(String, &'static str)], text: &str) -> &'static str {
    t.iter()
        .find(|x| x.0 == text)
        .unwrap_or_else(|| panic!("{text} not in {t:?}"))
        .1
}

const TOY: &str = r#"{"name":"toy","states":{"root":{"rules":[
  {"match":["const","let","var"],"boundary":true,"token":"keyword"},
  {"match":["function","async"],"boundary":true,"token":"keyword"},
  {"match":["true","false"],"boundary":true,"token":"boolean"},
  {"match":"/*","token":"comment","state":"comment"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["=>","==="],"token":"operator"},
  {"match":["=","+","-","*",":"],"token":"operator"},
  {"match":["(",")","{","}","[","]",",",";"],"token":"punctuation"},
  {"match":[" ","\t","\n"]}]},
 "comment":{"rules":[{"match":"*/","token":"comment","exit":true},{"any":true,"token":"comment"}]}}}"#;

fn std_brackets() -> FrameSpec {
    FrameSpec::standard()
}

fn gate_tracker() -> Pass {
    let mut spec = std_brackets();
    spec.brace_kinds = Some(BraceKindSpec {
        body_markers: vec![("keyword", "function", "class")],
        prev_rules: vec![BraceKindRule {
            prev_type: "operator",
            prev_texts: Some(vec!["=>"]),
            kind: "block",
            ..Default::default()
        }],
        default_kind: "object",
        start_kind: Some("block"),
        ..Default::default()
    });
    spec.at_start = Some(AtStartSpec {
        reset_chars: ",;",
        ..Default::default()
    });
    frame_track(spec)
}

fn gated() -> Pass {
    rewrite_types(
        vec![
            Rule::new("identifier")
                .at_start()
                .frame_kinds(&["object"])
                .when(ty_text("operator", &[":"]))
                .to("boolean"),
        ],
        &["comment"],
    )
}

#[test]
fn frame_gates() {
    let t = run_toy(TOY, "x = { a : 1 , b : 2 }", &[gate_tracker(), gated()]);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "b")), ("boolean", "boolean"));
    let t = run_toy(TOY, "x = { a c : 1 }", &[gate_tracker(), gated()]);
    assert_eq!(ty_of(&t, "c"), "identifier");
    let t = run_toy(TOY, "function f { a : 1 }", &[gate_tracker(), gated()]);
    assert_eq!(ty_of(&t, "a"), "identifier");
    let t = run_toy(TOY, "x = { a : f ( c , b : 1 ) }", &[gate_tracker(), gated()]);
    assert_eq!(ty_of(&t, "b"), "boolean");
    let t = run_toy(TOY, "x = { a : 1 }", &[gated()]);
    assert_eq!(ty_of(&t, "a"), "identifier");
    let top = rewrite_types(
        vec![
            Rule::new("identifier")
                .frame_kinds(&["top"])
                .when(ty_text("operator", &[":"]))
                .to("boolean"),
        ],
        &["comment"],
    );
    let t = run_toy(TOY, "a : 1 ; x = { b : 2 }", &[gate_tracker(), top]);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "b")), ("boolean", "identifier"));
}

const SIG: &str = r#"{"name":"sig","states":{"root":{"rules":[
  {"match":["let","const","if"],"boundary":true,"token":"keyword"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["?","="],"token":"operator"},
  {"match":["(",")","{","}",",",";",":"],"token":"punctuation"},
  {"match":[" ","\t","\n"]}]}}}"#;

fn sig_tracker() -> Pass {
    let mut spec = std_brackets();
    spec.bracket = None;
    spec.ternary = Some(TernarySpec {
        qmark_type: "operator",
        qmark_text: "?",
        colon_char: ':',
    });
    spec.stmt_flags = vec![StmtFlagSpec {
        name: "var_decl",
        arm: ("keyword", vec!["let", "const"]),
        clear: Some(("keyword", vec!["if"])),
        clear_chars: ";",
        clear_on_brace_close: true,
    }];
    frame_track(spec)
}

fn colons(src: &str, rule: Rule, tracker: Pass) -> Vec<&'static str> {
    let rule = rule.value(&[":"]).when(ty("identifier")).to("boolean");
    run_toy(SIG, src, &[tracker, rewrite_types(vec![rule], &["comment"])])
        .into_iter()
        .filter(|t| t.0 == ":")
        .map(|t| t.1)
        .collect()
}

#[test]
fn signal_gates() {
    let p = || Rule::new("punctuation");
    assert_eq!(
        colons("a ? b : c ; x : y", p().ternary_colon(false), sig_tracker()),
        ["punctuation", "boolean"]
    );
    assert_eq!(
        colons("a ? b : c ; x : y", p().ternary_colon(true), sig_tracker()),
        ["boolean", "punctuation"]
    );
    assert_eq!(
        colons("let a : b ; c : d", p().stmt_flags_all(&["var_decl"]), sig_tracker()),
        ["boolean", "punctuation"]
    );
    assert_eq!(
        colons("let a : b ; c : d", p().stmt_flags_none(&["var_decl"]), sig_tracker()),
        ["punctuation", "boolean"]
    );
    assert_eq!(
        colons(
            "let a = b ? c : d , e : f",
            p().ternary_colon(false).stmt_flags_all(&["var_decl"]),
            sig_tracker()
        ),
        ["punctuation", "boolean"]
    );
    assert_eq!(
        colons("let a : b", p().stmt_flags_all(&["no_such_flag"]), sig_tracker()),
        ["punctuation"]
    );
    let mut plain = std_brackets();
    plain.bracket = None;
    assert_eq!(
        colons("x : y", p().ternary_colon(false), frame_track(plain)),
        ["punctuation"]
    );
}

const PTOY: &str = r#"{"name":"ptoy","states":{"root":{"rules":[
  {"match":["function","func","class","pub","ro"],"boundary":true,"token":"keyword"},
  {"match":"/*","token":"comment","state":"comment"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["=>","...","<",">","*","="],"token":"operator"},
  {"match":["((","({","})","))","]("],"token":"punctuation"},
  {"match":["(",")","{","}","[","]",",",";",":","."],"token":"punctuation"},
  {"match":[" ","\n"]}]},
 "comment":{"rules":[{"match":"*/","token":"comment","exit":true},{"any":true,"token":"comment"}]}}}"#;

fn ptrack() -> Pass {
    let mut spec = std_brackets();
    spec.brace_kinds = Some(BraceKindSpec {
        body_markers: vec![("keyword", "class", "class")],
        default_kind: "object",
        start_kind: Some("block"),
        ..Default::default()
    });
    spec.at_start = Some(AtStartSpec {
        reset_chars: ",;",
        rearm_after_close_kinds: Some(vec!["class"]),
        ..Default::default()
    });
    frame_track(spec)
}

fn prun(src: &str, rules: Vec<Rule>, with_frames: bool) -> Vec<(String, &'static str)> {
    let rw = rewrite_types(rules, &["comment"]);
    if with_frames {
        run_toy(PTOY, src, &[ptrack(), rw])
    } else {
        run_toy(PTOY, src, &[rw])
    }
}

fn js_walk() -> Params {
    let mut p = Params::into("p");
    p.default_introducer = Some("=");
    p.transparent_texts_for_type = vec![("operator", vec!["..."])];
    p
}

#[test]
fn params_first_ident() {
    let rules = || {
        vec![
            Rule::new("keyword")
                .value(&["function"])
                .when(seq(vec![
                    optional(ty_text("operator", &["*"])),
                    optional(ty("identifier")),
                    params(js_walk()),
                ]))
                .captures(&[("p", "parameter")]),
        ]
    };
    let t = prun("function f(a, b = 1, ...rest) {}", rules(), false);
    for (x, want) in [
        ("a", "parameter"),
        ("b", "parameter"),
        ("rest", "parameter"),
        ("1", "number"),
        ("f", "identifier"),
    ] {
        assert_eq!(ty_of(&t, x), want, "{x}");
    }
    let t = prun("function g(({x}), y) {}", rules(), false);
    assert_eq!((ty_of(&t, "x"), ty_of(&t, "y")), ("identifier", "parameter"));
    let t = prun("function h(a, b", rules(), false);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "b")), ("parameter", "parameter"));

    let mut g = js_walk();
    g.skip_generics = true;
    let t = prun(
        "function f<T>(a) {}",
        vec![
            Rule::new("keyword")
                .value(&["function"])
                .when(seq(vec![optional(ty("identifier")), params(g)]))
                .captures(&[("p", "parameter")]),
        ],
        false,
    );
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "T")), ("parameter", "identifier"));
}

#[test]
fn params_arrow() {
    let rules = || {
        let mut a = js_walk();
        a.find_open = FindOpen::Arrow;
        a.skip_ts_return_type = true;
        vec![Rule::new("punctuation").when(params(a)).captures(&[("p", "parameter")])]
    };
    let t = prun("f((a) => a)", rules(), false);
    assert_eq!(t[2], ("a".to_string(), "parameter"));
    assert_eq!(t[5], ("a".to_string(), "identifier"));
    let t = prun("f(b, c)", rules(), false);
    assert_eq!((ty_of(&t, "b"), ty_of(&t, "c")), ("identifier", "identifier"));
    let t = prun("(a) : T => a", rules(), false);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "T")), ("parameter", "identifier"));
}

#[test]
fn params_frame_direct() {
    let member = |direct: bool| {
        let r = Rule::new("identifier")
            .at_start()
            .frame_kinds(&["object"])
            .when(params(js_walk()))
            .captures(&[("p", "parameter")]);
        vec![if direct { r.frame_direct() } else { r }]
    };
    let t = prun("y = { m(a) {} }", member(true), true);
    assert_eq!(ty_of(&t, "a"), "parameter");
    let t = prun("y = { m : f(a, b(c)) }", member(true), true);
    assert_eq!(ty_of(&t, "c"), "identifier");
    let t = prun("y = { m : f(a, b(c)) }", member(false), true);
    assert_eq!(ty_of(&t, "c"), "parameter");
}

#[test]
fn params_carry_pending() {
    let go = || {
        let mut p = Params::into("p");
        p.strategy = Strategy::CarryPending;
        p.find_open = FindOpen::Scan;
        p
    };
    let rules = || {
        vec![
            Rule::new("keyword")
                .value(&["func"])
                .when(seq(vec![ty("identifier"), params(go())]))
                .captures(&[("p", "parameter")]),
            Rule::new("keyword")
                .value(&["func"])
                .when(seq(vec![
                    params(go()),
                    optional(seq(vec![ty("identifier"), params(go())])),
                ]))
                .captures(&[("p", "parameter")]),
        ]
    };
    let t = prun("func f(x, y int) {}", rules(), false);
    assert_eq!(
        [ty_of(&t, "x"), ty_of(&t, "y"), ty_of(&t, "int")],
        ["parameter", "parameter", "identifier"]
    );
    let t = prun("func g(int, string) {}", rules(), false);
    assert_eq!([ty_of(&t, "int"), ty_of(&t, "string")], ["identifier", "identifier"]);
    let t = prun("func (r T) m(a B) {}", rules(), false);
    assert_eq!(
        [ty_of(&t, "r"), ty_of(&t, "a"), ty_of(&t, "m")],
        ["parameter", "parameter", "identifier"]
    );
    let t = prun("func h[T any](x T) {}", rules(), false);
    assert_eq!(ty_of(&t, "x"), "parameter");
    let t = prun("func(x int) {}", rules(), false);
    assert_eq!(ty_of(&t, "x"), "parameter");
}

#[test]
fn params_transparent_texts() {
    let rules = || {
        let mut m = js_walk();
        m.transparent_texts_for_type = vec![("operator", vec!["..."]), ("keyword", vec!["pub", "ro"])];
        vec![
            Rule::new("keyword")
                .value(&["function"])
                .when(seq(vec![optional(ty("identifier")), params(m)]))
                .captures(&[("p", "parameter")]),
        ]
    };
    let t = prun("function f(pub a, ro b, pub ro c) {}", rules(), false);
    assert_eq!([ty_of(&t, "a"), ty_of(&t, "b"), ty_of(&t, "c")], ["parameter"; 3]);
    assert!(
        t.iter()
            .filter(|x| x.0 == "pub" || x.0 == "ro")
            .all(|x| x.1 == "keyword")
    );
    let t = prun("function f(pub: T) {}", rules(), false);
    assert_eq!(ty_of(&t, "T"), "identifier");
    let t = prun("function f(a, pub b) {}", rules(), false);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "b")), ("parameter", "parameter"));
    let t = prun("function f(pub a = 1) {}", rules(), false);
    assert_eq!((ty_of(&t, "a"), ty_of(&t, "1")), ("parameter", "number"));

    let mut p = Params::into("p");
    p.transparent_texts_for_type = vec![("modifier", vec!["pub"]), ("operator", vec!["..."])];
    let t = prun(
        "function f(...rest) {}",
        vec![
            Rule::new("keyword")
                .value(&["function"])
                .when(seq(vec![optional(ty("identifier")), params(p)]))
                .captures(&[("p", "parameter")]),
        ],
        false,
    );
    assert_eq!(ty_of(&t, "rest"), "parameter");
}

const SPAN: &str = r#"{"name":"span","states":{"root":{"rules":[
  {"match":["let","return","void","this"],"boundary":true,"token":"keyword"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["=>","?:"],"token":"operator"},
  {"match":["=","?","<",">","+","|"],"token":"operator"},
  {"match":["(",")","{","}","[","]",",",";",":","."],"token":"punctuation"},
  {"match":[" ","\t","\n"]}]}}}"#;

fn srun(src: &str, rules: Vec<Rule>) -> Vec<String> {
    run_toy(SPAN, src, &[rewrite_types(rules, &["comment"])])
        .into_iter()
        .filter(|t| t.1 == "type")
        .map(|t| t.0)
        .collect()
}

fn span_rule(f: impl FnOnce(&mut TypeSpan)) -> Vec<Rule> {
    let mut t = TypeSpan::into("types");
    f(&mut t);
    vec![
        Rule::new("punctuation")
            .value(&[":"])
            .when(type_span(t))
            .captures(&[("types", "type")]),
    ]
}

fn d() -> Vec<Rule> {
    span_rule(|_| {})
}

#[test]
fn type_span_walks() {
    assert_eq!(srun("x : a . b ; c", d()), ["a", "b"]);
    assert_eq!(srun("x : a = b ;", d()), ["a"]);
    assert_eq!(srun("x : a = b ;", span_rule(|t| t.exit_on_eq = false)), ["a", "b"]);
    assert_eq!(srun("x : a , b ;", d()), ["a"]);
    assert_eq!(srun("x : a , b ;", span_rule(|t| t.exit_on_comma = false)), ["a", "b"]);
    assert_eq!(srun("x : ( a : b , c : d ) => e ;", d()), ["b", "d", "e"]);
    assert_eq!(srun("x : a => b ;", d()), ["a"]);
    assert_eq!(srun("x : { a : b } | c ;", d()), ["b", "c"]);
    assert_eq!(srun("x : [ a : b , c ? : d , e ?: f ] ;", d()), ["b", "d", "f"]);
    assert_eq!(srun("x : [ a : b , ... c : d ] ;", d()), ["b", "d"]);
    assert_eq!(srun("x : [ a , b ] ;", d()), ["a", "b"]);
    assert_eq!(srun("x : [ a ? b : c ] ;", d()), ["a", "b", "c"]);
    assert_eq!(srun("x : a [ b ] ;", d()), ["a", "b"]);
    assert_eq!(
        srun("x : a + b ;", span_rule(|t| t.value_op_terminators = vec!["+"])),
        ["a"]
    );
    assert_eq!(
        srun(
            "x : a return b ;",
            span_rule(|t| t.stmt_keyword_terminators = vec!["return"])
        ),
        ["a"]
    );
    assert_eq!(srun("x : a < b , c > d ;", d()), ["a", "b", "c", "d"]);
    assert_eq!(srun("x : a > b ;", d()), ["a", "b"]);
    assert_eq!(srun("x : a ? b ;", span_rule(|t| t.exit_on_qmark = true)), ["a"]);
    assert_eq!(srun("x : a ? b ;", d()), ["a", "b"]);
    assert_eq!(srun("f ( x : a ) b ;", d()), ["a"]);
    assert_eq!(srun("x : a b", d()), ["a", "b"]);
}

#[test]
fn type_span_angles_braces_and_suffix_anchors() {
    let angle = |verify: bool| {
        let mut t = TypeSpan::into("types");
        t.enter_angle = true;
        t.exit_on_comma = false;
        t.verify_generic_args = verify;
        let r = Rule::new("operator")
            .value(&["<"])
            .when(type_span(t))
            .captures(&[("types", "type")]);
        vec![if verify { r.before(ty("identifier")) } else { r }]
    };
    assert_eq!(srun("f < a , b > c ;", angle(false)), ["a", "b"]);
    assert_eq!(srun("f < a , b > ( )", angle(true)), ["a", "b"]);
    assert!(srun("x < y ; z > w ;", angle(true)).is_empty());

    let closer = || {
        span_rule(|t| {
            t.brace_exit_on_closer = true;
            t.type_terminal_keywords = vec!["void", "this"];
        })
    };
    assert_eq!(srun("f ( ) : a { b ; }", closer()), ["a"]);
    assert!(srun("f ( ) : void { b ; }", closer()).is_empty());
    assert_eq!(srun("x : { a : b } ;", closer()), ["b"]);

    let suffix = || {
        let mut t = TypeSpan::into("types");
        t.brace_exit_on_closer = true;
        vec![
            Rule::new("punctuation")
                .value_ends_with(&["):"])
                .when(type_span(t))
                .captures(&[("types", "type")]),
        ]
    };
    assert_eq!(srun("f ( x ): a { b }", suffix()), ["a"]);
    assert!(srun("x : a ;", suffix()).is_empty());
}

fn frames_of(grammar_json: &str, src: &str, tracker: Pass) -> std::sync::Arc<super::frame::FrameTable> {
    let g = compile::compile(&grammar::Grammar::parse(grammar_json).unwrap()).unwrap();
    let units = utf16(src);
    let syms: Vec<u32> = g.token_types.iter().map(|t| sym(t)).collect();
    let mut tokens = vm::tokenize(&units, &g).unwrap();
    for t in tokens.iter_mut().step_by(3) {
        *t = syms[*t as usize];
    }
    let s = run(
        &units,
        Stream {
            tokens,
            vocab: syms,
            frames: None,
            failure: None,
        },
        &[tracker],
    );
    s.frames.unwrap()
}

const KINDS: &str = r#"{"name":"kinds_toy","states":{"root":{"rules":[
  {"match":["class","interface","do","else"],"boundary":true,"token":"keyword"},
  {"match":["=>","<",">>",">"],"token":"operator"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"match":["(",")","{","}","[","]",",",";",":","="],"token":"punctuation"},
  {"match":[" ","\n"]}]}}}"#;

fn prev_rule(
    t: &'static str,
    texts: Option<Vec<&'static str>>,
    last: Option<&'static str>,
    kind: &'static str,
) -> BraceKindRule {
    BraceKindRule {
        prev_type: t,
        prev_texts: texts,
        prev_last_char_in: last,
        kind,
        ..Default::default()
    }
}

fn kinds_tracker() -> Pass {
    let mut spec = std_brackets();
    spec.brace_kinds = Some(BraceKindSpec {
        body_markers: vec![("keyword", "class", "class"), ("keyword", "interface", "interface")],
        pending_in_angles_kind: Some("type_literal"),
        marker_reset_chars: ";,:",
        angles: Some(Angles {
            ty: "operator",
            open: "<",
            closes: vec![(">", 1), (">>", 2)],
            reset_chars: ";",
        }),
        prev_rules: vec![
            prev_rule("operator", Some(vec!["=>"]), None, "block"),
            prev_rule("punctuation", Some(vec![":"]), None, "type_literal"),
            prev_rule("keyword", Some(vec!["do", "else"]), None, "block"),
            prev_rule("punctuation", None, Some(")"), "block"),
        ],
        default_kind: "object",
        start_kind: Some("block"),
    });
    spec.at_start = Some(AtStartSpec {
        reset_chars: ",;",
        rearm_after_close_kinds: Some(vec!["class", "interface"]),
        ..Default::default()
    });
    frame_track(spec)
}

fn kind(f: &FrameTable, i: usize) -> &'static str {
    f.kind_names[f.frames[i].kind as usize]
}

#[test]
fn frame_brace_kinds() {
    let k = |src: &str, i: usize| kind(&frames_of(KINDS, src, kinds_tracker()), i);
    assert_eq!(
        &frames_of(KINDS, "x", kinds_tracker()).kind_names[..3],
        ["top", "paren", "bracket"]
    );
    assert_eq!(k("class C { x }", 1), "class");
    assert_eq!(k("class C < T extends { x } > { y }", 1), "type_literal");
    assert_eq!(k("class C < T extends { x } > { y }", 2), "class");
    assert_eq!(k("interface I ( { x } )", 2), "object");
    assert_eq!(k("a => { x }", 1), "block");
    assert_eq!(k("a : { x }", 1), "type_literal");
    assert_eq!(k("do { x }", 1), "block");
    assert_eq!(k("f ( ) { x }", 2), "block");
    assert_eq!(k("a = { x }", 1), "object");
    assert_eq!(k("{ x }", 1), "block");
    assert_eq!(
        frames_of(KINDS, "class C { m ( ) { } n ( ) }", kinds_tracker()).at_start[8],
        1
    );
    let f = frames_of(KINDS, "a = { m ( ) { } b }", kinds_tracker());
    assert_eq!((kind(&f, 1), f.at_start[8]), ("object", 0));
    let f = frames_of(KINDS, "a ( { b } )", kinds_tracker());
    assert_eq!((f.frames[1].parent, f.frames[2].parent), (0, 1));
    assert_eq!(k("f ( a < b ; ) class C { x }", 2), "class");
    assert_eq!(k("do { a < b } class C { x }", 1), "block");
    assert_eq!(k("do { a < b } class C { x }", 2), "class");
    assert_eq!(k("class C < T extends { x ; y } > { z }", 1), "type_literal");
    assert_eq!(k("class C < T extends { x ; y } > { z }", 2), "class");
    assert_eq!(k("a = { class : b } c = { d : e }", 1), "object");
    assert_eq!(k("a = { class : b } c = { d : e }", 2), "object");
    assert_eq!(k("class C extends D { x }", 1), "class");
    assert_eq!(k("a = class { x }", 1), "class");
}

const SCAN: &str = r#"{"name":"scan_toy","states":{"root":{"rules":[
  {"match":["case","default","void","switch"],"boundary":true,"token":"keyword"},
  {"match":["=>","<",">"],"token":"operator"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["(",")","{","}","[","]",",",";",":",".","="],"token":"punctuation"},
  {"match":[" ","\n"]}]}}}"#;

fn step(ty: &'static str, texts: Option<Vec<&'static str>>, chars: Option<&'static str>) -> ScanStep {
    ScanStep { ty, texts, chars }
}

fn scan_tracker(max: Option<usize>) -> Pass {
    let ret = || BraceKindScan {
        over: vec![
            step("identifier", None, None),
            step("keyword", Some(vec!["void"]), None),
            step("operator", Some(vec!["<", ">"]), None),
            step("punctuation", None, Some(".[],")),
        ],
        to: ScanTo {
            ty: "punctuation",
            last_char_in: Some(":"),
            preceded_by_char_in: Some(")"),
            ..Default::default()
        },
        max,
    };
    let scanning = |t: &'static str, texts: Option<Vec<&'static str>>, last: Option<&'static str>| BraceKindRule {
        scan_back: Some(ret()),
        ..prev_rule(t, texts, last, "block")
    };
    let mut spec = std_brackets();
    spec.brace_kinds = Some(BraceKindSpec {
        prev_rules: vec![
            BraceKindRule {
                in_kinds: Some(vec!["block"]),
                scan_back: Some(BraceKindScan {
                    over: vec![
                        step("identifier", None, None),
                        step("number", None, None),
                        step("punctuation", None, Some(".")),
                    ],
                    to: ScanTo {
                        ty: "keyword",
                        texts: Some(vec!["case", "default"]),
                        ..Default::default()
                    },
                    max: None,
                }),
                ..prev_rule("punctuation", Some(vec![":"]), None, "block")
            },
            prev_rule("punctuation", Some(vec![":"]), None, "type_literal"),
            prev_rule("punctuation", None, Some(")"), "block"),
            scanning("identifier", None, None),
            scanning("keyword", Some(vec!["void"]), None),
            scanning("operator", Some(vec![">"]), None),
            scanning("punctuation", None, Some("]")),
        ],
        default_kind: "object",
        start_kind: Some("block"),
        ..Default::default()
    });
    spec.at_start = Some(AtStartSpec {
        reset_chars: ",;",
        ..Default::default()
    });
    frame_track(spec)
}

fn kinds_of(src: &str, tracker: Pass) -> Vec<&'static str> {
    let f = frames_of(SCAN, src, tracker);
    f.frames
        .iter()
        .filter(|fr| fr.bracket == BRACKET_BRACE)
        .map(|fr| f.kind_names[fr.kind as usize])
        .collect()
}

#[test]
fn frame_scan_back_and_in_kinds() {
    let k = |src: &str| kinds_of(src, scan_tracker(None));
    assert_eq!(k("f ( a ) : void { x }"), ["block"]);
    assert_eq!(k("f ( a ) : Result { x }"), ["block"]);
    assert_eq!(k("f ( a ) : Map < K , V > { x }"), ["block"]);
    assert_eq!(k("f ( a ) : Series [ u ] { x }"), ["block"]);
    assert_eq!(k("f(a): void {x}"), ["block"]);
    assert_eq!(k("a = { x }"), ["object"]);
    assert_eq!(k("f ( a ) . b { x }"), ["object"]);
    assert_eq!(k("f ( a ) : void = b { x }"), ["object"]);
    assert_eq!(k("f ( a ) : A , B , C , D { x }"), ["block"]);
    assert_eq!(
        kinds_of("f ( a ) : A , B , C , D { x }", scan_tracker(Some(3))),
        ["object"]
    );
    assert_eq!(k("switch ( k ) { case 1 : { x } }"), ["block", "block"]);
    assert_eq!(k("switch ( k ) { default : { x } }"), ["block", "block"]);
    assert_eq!(k("switch ( k ) { case U . B : { x } }"), ["block", "block"]);
    assert_eq!(k("a : { x }"), ["type_literal"]);
    assert_eq!(k("a = { default : { x } }"), ["object", "type_literal"]);
    assert_eq!(k("a = { case : { x } }"), ["object", "type_literal"]);
    let mut spec = std_brackets();
    spec.paren = None;
    spec.bracket = None;
    spec.brace_kinds = Some(BraceKindSpec {
        prev_rules: vec![BraceKindRule {
            in_kinds: Some(vec!["nope"]),
            ..prev_rule("punctuation", Some(vec![":"]), None, "block")
        }],
        default_kind: "object",
        ..Default::default()
    });
    assert_eq!(kinds_of("a : { x }", frame_track(spec)), ["object"]);
}

const SIG2: &str = r#"{"name":"sig","states":{"root":{"rules":[
  {"match":["let","const","if","return"],"boundary":true,"token":"keyword"},
  {"range":[["a","z"],["A","Z"]],"token":"identifier"},
  {"range":[["0","9"]],"token":"number"},
  {"match":["?","="],"token":"operator"},
  {"match":["(",")","{","}","[","]",",",";",":"],"token":"punctuation"},
  {"match":[" ","\t","\n"]}]}}}"#;

/// The signal byte of each token containing `:`, in order.
fn colon_signals(src: &str) -> Vec<u8> {
    let mut spec = std_brackets();
    spec.ternary = Some(TernarySpec {
        qmark_type: "operator",
        qmark_text: "?",
        colon_char: ':',
    });
    spec.stmt_flags = vec![StmtFlagSpec {
        name: "var_decl",
        arm: ("keyword", vec!["let", "const"]),
        clear: Some(("keyword", vec!["if", "return"])),
        clear_chars: ";",
        clear_on_brace_close: true,
    }];
    let f = frames_of(SIG2, src, frame_track(spec));
    assert_eq!(f.flag_names, ["var_decl"]);
    let texts = run_toy(SIG2, src, &[]);
    texts
        .iter()
        .enumerate()
        .filter(|(_, t)| t.0.contains(':'))
        .map(|(i, _)| f.signals[i])
        .collect()
}

#[test]
fn frame_signals() {
    const T: u8 = 1;
    const V: u8 = 2;
    let tern = |src: &str| colon_signals(src).iter().map(|s| s & T).collect::<Vec<_>>();
    let var = |src: &str| colon_signals(src).iter().map(|s| s & V).collect::<Vec<_>>();
    assert_eq!(tern("a ? b : c ; x : y"), [T, 0]);
    assert_eq!(tern("x ? f ( a ? b : c ) : d"), [T, T]);
    assert_eq!(tern("f ( a ? b ) : c"), [0]);
    assert_eq!(tern("x ? : T ; a ? b : c"), [0, T]);
    assert_eq!(tern("x ? ( ): T"), [T]);
    assert_eq!(tern("x ? f ( a ): b"), [T]);
    assert_eq!(var("let a : b ; c : d"), [V, 0]);
    assert_eq!(var("let a = f ( b : c ) : d"), [0, V]);
    assert_eq!(var("let a if b : c"), [0]);
    assert_eq!(var("let a = { b } : c"), [0]);
    let f = frames_of(SIG2, "a ( b )", frame_track(std_brackets()));
    assert!(f.signals.is_empty() && f.flag_names.is_empty());
}
