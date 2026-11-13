//! owner: D3a-WP5 — 30 §9.5 generated `token_ranges` goldens for typescript.

use sloppy_diff::{Language, token_ranges};

fn pieces(src: &str) -> Vec<(String, &'static str)> {
    pieces_in(Language::Typescript, src)
}

fn pieces_in(lang: Language, src: &str) -> Vec<(String, &'static str)> {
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
fn arrow_const_with_template() {
    assert_eq!(
        pieces("export const formatPrice = (n: number) => `$${n.toFixed(2)}`;"),
        want(&[
            ("export", "keyword"),
            ("const", "keyword"),
            ("formatPrice", "function"),
            ("=", "operator"),
            ("(", "punctuation"),
            ("n", "parameter"),
            (":", "punctuation"),
            ("number", "type"),
            (")", "punctuation"),
            ("=>", "operator"),
            ("`$", "template"),
            ("${", "punctuation"),
            ("n", "identifier"),
            (".", "punctuation"),
            ("toFixed", "function"),
            ("(", "punctuation"),
            ("2", "number"),
            (")}", "punctuation"),
            ("`", "template"),
            (";", "punctuation"),
        ])
    );
}

#[test]
fn reduce_with_arrow_parameters() {
    assert_eq!(
        pieces("\treturn items.reduce((total, item) => total + item.price * item.qty, 0);"),
        want(&[
            ("return", "keyword"),
            ("items", "identifier"),
            (".", "punctuation"),
            ("reduce", "function"),
            ("((", "punctuation"),
            ("total", "parameter"),
            (",", "punctuation"),
            ("item", "parameter"),
            (")", "punctuation"),
            ("=>", "operator"),
            ("total", "identifier"),
            ("+", "operator"),
            ("item", "identifier"),
            (".", "punctuation"),
            ("price", "identifier"),
            ("*", "operator"),
            ("item", "identifier"),
            (".", "punctuation"),
            ("qty", "identifier"),
            (",", "punctuation"),
            ("0", "number"),
            (");", "punctuation"),
        ])
    );
}

#[test]
fn const_binding_is_constant() {
    assert_eq!(
        pieces("const s = \"a  b\";"),
        want(&[
            ("const", "keyword"),
            ("s", "constant"),
            ("=", "operator"),
            ("\"a  b\"", "string"),
            (";", "punctuation"),
        ])
    );
}

#[test]
fn block_comment_splits_at_close() {
    let src = "/* a\nb */ x";
    let got: Vec<(usize, usize, &str)> = token_ranges(Language::Typescript, src)
        .unwrap()
        .into_iter()
        .map(|(s, e, t)| (s, e, t.as_str()))
        .collect();
    assert_eq!(got, vec![(0, 7, "comment"), (7, 9, "comment"), (10, 11, "identifier")]);
}

// NEW goldens (verified against the old app's @twinkleplop packages under Node): embeds and TS-only
// passes the corpus barely reaches.

#[test]
fn js_css_template_and_jsdoc() {
    assert_eq!(
        pieces_in(
            Language::Javascript,
            "const s = css`a { color: ${c}; }`;\n/** @param {string} name the name\n * @returns {Map<string, Foo[]>} x */\nfunction f(name) {}"
        ),
        want(&[
            ("const", "keyword"),
            ("s", "constant"),
            ("=", "operator"),
            ("css", "identifier"),
            ("`", "template"),
            ("a", "selector"),
            ("{", "punctuation"),
            ("color", "property"),
            (":", "punctuation"),
            ("${", "punctuation"),
            ("c", "identifier"),
            ("}", "punctuation"),
            (";", "punctuation"),
            ("}", "punctuation"),
            ("`", "template"),
            (";", "punctuation"),
            ("/**", "comment"),
            (" ", "comment"),
            ("@param", "keyword"),
            (" ", "comment"),
            ("{", "punctuation"),
            ("string", "type"),
            ("}", "punctuation"),
            (" ", "comment"),
            ("name", "parameter"),
            (" the name\n * ", "comment"),
            ("@returns", "keyword"),
            (" ", "comment"),
            ("{", "punctuation"),
            ("Map", "type"),
            ("<", "punctuation"),
            ("string", "type"),
            (",", "punctuation"),
            (" ", "comment"),
            ("Foo", "type"),
            ("[]>}", "punctuation"),
            (" x ", "comment"),
            ("*/", "comment"),
            ("function", "keyword"),
            ("f", "function"),
            ("(", "punctuation"),
            ("name", "parameter"),
            (")", "punctuation"),
            ("{}", "punctuation"),
        ])
    );
}

#[test]
fn ts_html_template_tuple_labels_generics_type_imports_heritage() {
    assert_eq!(
        pieces(
            "const t = html`<p class=\"${cls}\">hi</p>`;\ntype P = [start: number, end?: number];\nfunction* g<T extends Base>(a: T): Promise<T> {}\nimport type { A, B as C } from \"m\";\nclass K extends pkg.Base implements I, J {}"
        ),
        want(&[
            ("const", "keyword"),
            ("t", "constant"),
            ("=", "operator"),
            ("html", "identifier"),
            ("`", "template"),
            ("<", "punctuation"),
            ("p", "tag_name"),
            ("class", "attr_name"),
            ("=", "operator"),
            ("\"", "string"),
            ("${", "punctuation"),
            ("cls", "identifier"),
            ("}", "punctuation"),
            ("\"", "string"),
            (">", "punctuation"),
            ("</", "punctuation"),
            ("p", "tag_name"),
            (">", "punctuation"),
            ("`", "template"),
            (";", "punctuation"),
            ("type", "keyword"),
            ("P", "type"),
            ("=", "operator"),
            ("[", "punctuation"),
            ("start", "property"),
            (":", "punctuation"),
            ("number", "type"),
            (",", "punctuation"),
            ("end", "property"),
            ("?", "operator"),
            (":", "punctuation"),
            ("number", "type"),
            ("];", "punctuation"),
            ("function", "keyword"),
            ("*", "keyword"),
            ("g", "function"),
            ("<", "punctuation"),
            ("T", "type"),
            ("extends", "keyword"),
            ("Base", "type"),
            (">", "punctuation"),
            ("(", "punctuation"),
            ("a", "identifier"),
            (":", "punctuation"),
            ("T", "type"),
            ("):", "punctuation"),
            ("Promise", "type"),
            ("<", "punctuation"),
            ("T", "type"),
            (">", "punctuation"),
            ("{}", "punctuation"),
            ("import", "keyword"),
            ("type", "keyword"),
            ("{", "punctuation"),
            ("A", "type"),
            (",", "punctuation"),
            ("B", "type"),
            ("as", "keyword"),
            ("C", "type"),
            ("}", "punctuation"),
            ("from", "keyword"),
            ("\"m\"", "string"),
            (";", "punctuation"),
            ("class", "keyword"),
            ("K", "class_name"),
            ("extends", "keyword"),
            ("pkg", "identifier"),
            (".", "punctuation"),
            ("Base", "class_name"),
            ("implements", "keyword"),
            ("I", "class_name"),
            (",", "punctuation"),
            ("J", "class_name"),
            ("{}", "punctuation"),
        ])
    );
}

/// Every type name the JS-family pipelines emit maps to a `TokenType` (no `Err` from `token_ranges`).
#[test]
fn every_corpus_input_has_token_types() {
    for (lang, file) in [
        (Language::Javascript, "javascript"),
        (Language::Typescript, "typescript"),
        (Language::Tsx, "tsx"),
    ] {
        let path = format!("{}/tests/corpus/{file}.json", env!("CARGO_MANIFEST_DIR"));
        let rows: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for row in rows {
            let input = row["input"].as_str().unwrap();
            assert!(token_ranges(lang, input).is_ok(), "{file} {}", row["name"]);
        }
    }
}
