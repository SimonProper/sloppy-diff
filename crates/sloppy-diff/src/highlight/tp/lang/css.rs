//! owner: D3a-WP6 — 30 §6.6 css reclassifiers (`@twinkleplop/css@0.1.4` `src/reclassifiers.ts`):
//! function_call_rules (an `identifier` right before `(` is a `function`).

use super::super::reclass::Pass;
use super::super::reclass::rewrite::{Rule, rewrite_types, seq, ty_text};

pub(super) fn passes() -> Vec<Pass> {
    vec![rewrite_types(
        vec![
            Rule::new("identifier")
                .when(seq(vec![ty_text("punctuation", &["("])]))
                .to("function"),
        ],
        &["comment"],
    )]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Css, "css");
    }

    /// The `<style>` bodies of the html/svelte corpus rows: exact `final` tokens inside every body.
    #[test]
    fn embedded_style_bodies_match_final() {
        let mut bodies = 0;
        for (lang, file) in [(Language::Html, "html"), (Language::Svelte, "svelte")] {
            let path = format!("{}/tests/corpus/{file}.json", env!("CARGO_MANIFEST_DIR"));
            let rows: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            for row in rows {
                let input = row["input"].as_str().unwrap();
                let want: Vec<(usize, usize, String)> = serde_json::from_value(row["final"].clone()).unwrap();
                let got = super::super::tokenize(lang, input).unwrap();
                for (a, b, _) in super::super::super::lex(lang, input)
                    .unwrap()
                    .into_iter()
                    .filter(|t| t.2 == "raw_style")
                {
                    let inside = |s: usize, e: usize| s >= a && e <= b;
                    let want: Vec<_> = want
                        .iter()
                        .filter(|t| inside(t.0, t.1))
                        .map(|t| (t.0, t.1, t.2.as_str()))
                        .collect();
                    let got: Vec<_> = got.iter().filter(|t| inside(t.0, t.1)).copied().collect();
                    assert_eq!(got, want, "{file} {}", row["name"]);
                    bodies += 1;
                }
            }
        }
        assert!(bodies > 0);
    }
}
