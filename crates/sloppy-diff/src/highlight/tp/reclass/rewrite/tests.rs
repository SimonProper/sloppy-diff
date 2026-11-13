use super::super::{run, utf16};
use super::*;

fn stream(toks: &[(&str, &str)]) -> (Vec<u16>, Stream) {
    let mut input = String::new();
    let mut s = Stream::default();
    for (t, text) in toks {
        let a = input.encode_utf16().count() as u32;
        input.push_str(text);
        let b = input.encode_utf16().count() as u32;
        s.tokens.extend([sym(t), a, b]);
        s.ensure(sym(t));
        input.push(' ');
    }
    (utf16(&input), s)
}

fn types(s: &Stream) -> Vec<&'static str> {
    (0..s.count()).map(|i| name(s.ty(i))).collect()
}

#[test]
fn function_call_and_trivia() {
    let (u, s) = stream(&[
        ("identifier", "f"),
        ("comment", "/*c*/"),
        ("punctuation", "("),
        ("identifier", "x"),
        ("punctuation", ")"),
    ]);
    let pass = rewrite_types(
        vec![Rule::new("identifier").when(balanced_parens('(', ')')).to("function")],
        &["comment"],
    );
    let out = run(&u, s, &[pass]);
    assert_eq!(
        types(&out),
        ["function", "comment", "punctuation", "identifier", "punctuation"]
    );
}

#[test]
fn captures_in_repeat_and_any_of_backtracking() {
    let (u, s) = stream(&[
        ("keyword", "let"),
        ("identifier", "a"),
        ("punctuation", ","),
        ("identifier", "b"),
        ("punctuation", ";"),
    ]);
    let rule = Rule::new("keyword")
        .when(seq(vec![
            repeat(capture("n", ty("identifier")), Some(ty_text("punctuation", &[","]))),
            any_of(vec![ty_text("punctuation", &[":"]), ty_text("punctuation", &[";"])]),
        ]))
        .captures(&[("n", "variable")]);
    let out = run(&u, s, &[rewrite_types(vec![rule], &[])]);
    assert_eq!(
        types(&out),
        ["keyword", "variable", "punctuation", "variable", "punctuation"]
    );
}

#[test]
fn before_matches_suffixes_and_not_fails_closed() {
    let (u, s) = stream(&[("punctuation", "({"), ("identifier", "k"), ("punctuation", ":")]);
    let before = Rule::new("identifier")
        .before(ty_text("punctuation", &["{"]))
        .when(ty_text("punctuation", &[":"]))
        .to("property");
    let out = run(&u, s.clone(), &[rewrite_types(vec![before], &[])]);
    assert_eq!(types(&out)[1], "property");
    let unknown = Rule::new("identifier").when(not(ty("nope"))).to("constant");
    let out = run(&u, s, &[rewrite_types(vec![unknown], &[])]);
    assert_eq!(types(&out)[1], "identifier");
}

/// Verified with core@0.2.1 rewrite_types: compile `when` before appending this rule's
/// targets, while later rules may resolve those names even if the first rule never fires.
#[test]
fn not_resolves_vocabulary_in_rule_order() {
    let (u, mut s) = stream(&[("identifier", "x"), ("identifier", "y")]);
    s.ensure(sym("punctuation"));
    let self_target = Rule::new("identifier").when(not(ty("function"))).to("function");
    let out = run(&u, s.clone(), &[rewrite_types(vec![self_target], &[])]);
    assert_eq!(types(&out), ["identifier", "identifier"]);

    let earlier = Rule::new("identifier")
        .when(ty_text("punctuation", &["!"]))
        .to("function");
    let later = Rule::new("identifier").when(not(ty("function"))).to("constant");
    let out = run(&u, s, &[rewrite_types(vec![earlier, later], &[])]);
    assert_eq!(types(&out), ["constant", "constant"]);
}

#[test]
fn params_first_ident_and_carry_pending() {
    let (u, s) = stream(&[
        ("keyword", "function"),
        ("identifier", "f"),
        ("punctuation", "("),
        ("identifier", "a"),
        ("punctuation", ","),
        ("operator", "..."),
        ("identifier", "b"),
        ("punctuation", ")"),
    ]);
    let mut p = Params::into("p");
    p.transparent_texts_for_type = vec![("operator", vec!["..."])];
    let rule = Rule::new("keyword")
        .when(seq(vec![ty("identifier"), params(p)]))
        .captures(&[("p", "parameter")]);
    let out = run(&u, s, &[rewrite_types(vec![rule], &[])]);
    assert_eq!(types(&out)[3], "parameter");
    assert_eq!(types(&out)[6], "parameter");

    let (u, s) = stream(&[
        ("keyword", "func"),
        ("punctuation", "("),
        ("identifier", "x"),
        ("punctuation", ","),
        ("identifier", "y"),
        ("identifier", "int"),
        ("punctuation", ")"),
    ]);
    let mut p = Params::into("p");
    p.strategy = Strategy::CarryPending;
    let rule = Rule::new("keyword").when(params(p)).captures(&[("p", "parameter")]);
    let out = run(&u, s, &[rewrite_types(vec![rule], &[])]);
    assert_eq!(
        types(&out),
        [
            "keyword",
            "punctuation",
            "parameter",
            "punctuation",
            "parameter",
            "identifier",
            "punctuation"
        ]
    );
}

#[test]
fn type_span_skips_member_keys() {
    let (u, s) = stream(&[
        ("punctuation", ":"),
        ("punctuation", "{"),
        ("identifier", "a"),
        ("punctuation", ":"),
        ("identifier", "T"),
        ("punctuation", "}"),
        ("punctuation", ";"),
    ]);
    let rule = Rule::new("punctuation")
        .value(&[":"])
        .when(type_span(TypeSpan::into("t")))
        .captures(&[("t", "type")]);
    let out = run(&u, s, &[rewrite_types(vec![rule], &[])]);
    assert_eq!(types(&out)[2], "identifier");
    assert_eq!(types(&out)[4], "type");
}
