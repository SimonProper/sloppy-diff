use super::*;
use serde::Deserialize;

const ALL: [(Language, &str); LANGS] = [
    (Language::Bash, "bash"),
    (Language::Cpp, "cpp"),
    (Language::Css, "css"),
    (Language::Go, "go"),
    (Language::Html, "html"),
    (Language::Javascript, "javascript"),
    (Language::Json, "json"),
    (Language::Markdown, "markdown"),
    (Language::Python, "python"),
    (Language::Rust, "rust"),
    (Language::Sql, "sql"),
    (Language::Svelte, "svelte"),
    (Language::Toml, "toml"),
    (Language::Tsx, "tsx"),
    (Language::Typescript, "typescript"),
    (Language::Yaml, "yaml"),
];

#[derive(Deserialize)]
struct Row {
    name: String,
    input: String,
    lexed: Vec<(usize, usize, String)>,
}

/// T-CORPUS-<lang>, lexer half: exact equality with `lexed` for all 16 languages.
#[test]
fn corpus_lexed() {
    let mut failures = Vec::new();
    for (lang, name) in ALL {
        let path = format!("{}/tests/corpus/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let rows: Vec<Row> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(rows.len() >= 5, "{name}: {} rows", rows.len());
        for row in rows {
            let got: Vec<(usize, usize, String)> = lex(lang, &row.input)
                .unwrap()
                .into_iter()
                .map(|(s, e, t)| (s, e, t.to_string()))
                .collect();
            if got != row.lexed {
                let at = got
                    .iter()
                    .zip(&row.lexed)
                    .position(|(a, b)| a != b)
                    .unwrap_or(got.len().min(row.lexed.len()));
                failures.push(format!(
                    "{name} {}: first difference at token {at}: got {:?}, want {:?}",
                    row.name,
                    got.get(at),
                    row.lexed.get(at)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} rows differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Every grammar compiles; `verify` is clean for all of them (T-CPP-1 is the cpp case).
#[test]
fn t_cpp_1_and_all_grammars_verify() {
    for (lang, name) in ALL {
        let g = grammar::Grammar::parse(grammar::raw(lang)).unwrap();
        assert_eq!(compile::verify(&g), vec![], "{name}");
        compiled(lang).unwrap();
    }
}

#[test]
fn verify_reports_unused_and_undefined_states() {
    let g = grammar::Grammar::parse(
        r#"{"states":{"main":{"rules":[{"match":"a","token":"x","state":"nope"}]},"lost":{"fallback":"gone"}}}"#,
    )
    .unwrap();
    use compile::Issue::*;
    assert_eq!(
        compile::verify(&g),
        vec![
            InvalidTransition {
                state: "main".into(),
                target: "nope".into(),
                rule: Some(0)
            },
            InvalidTransition {
                state: "lost".into(),
                target: "gone".into(),
                rule: None
            },
            UnusedState { state: "lost".into() },
        ]
    );
}

/// T-CPP-3: ordered, non-overlapping, non-empty tokens inside the input.
#[test]
fn t_cpp_3_tokens_are_ordered() {
    let src = [
        "#include <map>",
        "template <typename T> struct Box { T v; };",
        "auto r = R\"x(a)b)x\"; auto s = \"unterminated",
        "int n = 1'0 + 0x1p-3; // done",
        "/* open comment",
    ]
    .join("\n");
    let mut last = 0;
    let tokens = lex(Language::Cpp, &src).unwrap();
    assert!(!tokens.is_empty());
    for (start, end, _) in tokens {
        assert!(start >= last && end > start, "{start}..{end} after {last}");
        last = end;
    }
    assert!(last <= src.len());
}

#[test]
fn byte_offsets_follow_utf16() {
    assert_eq!(byte_offsets("aé😀b"), vec![0, 1, 3, 3, 7, 8]);
}
