//! owner: D3a-WP6 — 30 §9.5 generated `token_ranges` goldens for python and rust, through the public API.

use sloppy_diff::{Language, token_ranges};

fn pieces(lang: Language, src: &str) -> Vec<(String, &'static str)> {
    token_ranges(lang, src)
        .unwrap()
        .into_iter()
        .map(|(s, e, t)| (src[s..e].to_string(), t.as_str()))
        .collect()
}

fn want(rows: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
    rows.iter().map(|&(t, ty)| (t.to_string(), ty)).collect()
}

#[test]
fn python_def_with_default_and_comment() {
    assert_eq!(
        pieces(Language::Python, "def f(a, b=1):\n    return a  # hi"),
        want(&[
            ("def", "keyword"),
            ("f", "function"),
            ("(", "punctuation"),
            ("a", "parameter"),
            (",", "punctuation"),
            ("b", "parameter"),
            ("=", "operator"),
            ("1", "number"),
            ("):", "punctuation"),
            ("return", "keyword"),
            ("a", "identifier"),
            ("# hi", "comment"),
        ])
    );
}

#[test]
fn rust_fn_with_typed_let_and_call() {
    assert_eq!(
        pieces(Language::Rust, "fn main() { let x: u32 = foo(1); }"),
        want(&[
            ("fn", "keyword"),
            ("main", "function"),
            ("()", "punctuation"),
            ("{", "punctuation"),
            ("let", "keyword"),
            ("x", "identifier"),
            (":", "punctuation"),
            ("u32", "class_name"),
            ("=", "operator"),
            ("foo", "function"),
            ("(", "punctuation"),
            ("1", "number"),
            (");", "punctuation"),
            ("}", "punctuation"),
        ])
    );
}
