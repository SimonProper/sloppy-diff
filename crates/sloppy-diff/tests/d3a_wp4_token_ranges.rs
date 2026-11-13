//! owner: D3a-WP4 — 30 §9.5 generated `token_ranges` goldens for the WP4 languages (svelte, bash, json,
//! markdown, html) and T-CPP-3 through the public API. The typescript/python/rust rows belong to WP5/WP6.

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
fn svelte_interpolation_in_attribute() {
    let src = "<div class=\"relative my-2 {div_css}\">\n    <label class=\"whitespace-nowrap\">{label}</label>";
    assert_eq!(
        pieces(Language::Svelte, src),
        want(&[
            ("<", "punctuation"),
            ("div", "tag_name"),
            ("class", "attr_name"),
            ("=", "operator"),
            ("\"relative my-2 ", "string"),
            ("{", "expression"),
            ("div_css", "identifier"),
            ("}", "expression"),
            ("\"", "string"),
            (">", "punctuation"),
            ("<", "punctuation"),
            ("label", "tag_name"),
            ("class", "attr_name"),
            ("=", "operator"),
            ("\"whitespace-nowrap\"", "string"),
            (">", "punctuation"),
            ("{", "expression"),
            ("label", "identifier"),
            ("}", "expression"),
            ("</", "punctuation"),
            ("label", "tag_name"),
            (">", "punctuation"),
        ])
    );
}

#[test]
fn bash_variable_in_string() {
    assert_eq!(
        pieces(Language::Bash, "rm -rf \"$DIR\"/cache"),
        want(&[
            ("rm", "identifier"),
            ("-", "operator"),
            ("rf", "identifier"),
            ("\"", "string"),
            ("$DIR", "variable"),
            ("\"", "string"),
            ("/", "operator"),
            ("cache", "identifier"),
        ])
    );
}

#[test]
fn json_literals() {
    assert_eq!(
        pieces(Language::Json, "{\"a\": 1, \"b\": [true, null]}"),
        want(&[
            ("{", "punctuation"),
            ("\"a\"", "string"),
            (":", "punctuation"),
            ("1", "number"),
            (",", "punctuation"),
            ("\"b\"", "string"),
            (":", "punctuation"),
            ("[", "punctuation"),
            ("true", "boolean"),
            (",", "punctuation"),
            ("null", "keyword"),
            ("]}", "punctuation"),
        ])
    );
}

#[test]
fn markdown_heading_emphasis_fence() {
    assert_eq!(
        pieces(Language::Markdown, "# Title\n\nSome *em* text\n```ts\nlet a = 1;\n```"),
        want(&[
            ("#", "heading_marker"),
            (" Title", "heading"),
            ("*", "italic"),
            ("em", "italic"),
            ("*", "italic"),
            ("```", "code_fence"),
            ("ts", "code_language"),
            ("\nlet a = 1;\n", "raw_code_block"),
            ("```", "code_fence"),
        ])
    );
}

#[test]
fn html_script_and_style_are_embedded() {
    assert_eq!(
        pieces(
            Language::Html,
            "<script>let a = 1;</script><style>a { color: red; }</style>"
        ),
        want(&[
            ("<", "punctuation"),
            ("script", "tag_name"),
            (">", "punctuation"),
            ("let", "keyword"),
            ("a", "identifier"),
            ("=", "operator"),
            ("1", "number"),
            (";", "punctuation"),
            ("</", "punctuation"),
            ("script", "tag_name"),
            ("><", "punctuation"),
            ("style", "tag_name"),
            (">", "punctuation"),
            ("a", "selector"),
            ("{", "punctuation"),
            ("color", "property"),
            (":", "punctuation"),
            ("red", "identifier"),
            (";", "punctuation"),
            ("}", "punctuation"),
            ("</", "punctuation"),
            ("style", "tag_name"),
            (">", "punctuation"),
        ])
    );
}

/// A nested markdown style maps to one `TokenType` (GAP(D3a-WP4-1)) instead of failing the whole block.
#[test]
fn markdown_nested_styles_still_highlight() {
    let got = pieces(Language::Markdown, "**a *b* c**");
    assert!(got.iter().any(|(t, ty)| t == "b" && *ty == "bold"), "{got:?}");
}

/// T-CPP-3 through `token_ranges`: ordered, non-empty, inside the text.
#[test]
fn t_cpp_3_token_ranges_are_ordered() {
    let src = "#include <map>\ntemplate <typename T> struct Box { T v; };\nauto r = R\"x(a)b)x\"; auto s = \"unterminated\nint n = 1'0 + 0x1p-3; // done\n/* open comment";
    let tokens = token_ranges(Language::Cpp, src).unwrap();
    let mut last = 0;
    for &(s, e, _) in &tokens {
        assert!(s >= last && e > s, "{s}..{e} after {last}");
        last = e;
    }
    assert!(last <= src.len());
}

/// The lexer's depth ceiling in an embedded body must fail the host, as an upstream
/// exception does; returning a partly highlighted successful stream hides the failure.
#[test]
fn embedding_failure_fails_the_host() {
    let nested = "`a${".repeat(300);
    assert!(token_ranges(Language::Javascript, &nested).is_err());
    for lang in [Language::Html, Language::Svelte] {
        assert!(token_ranges(lang, &format!("<script>{nested}</script>")).is_err());
    }
}
