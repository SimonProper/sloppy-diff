//! owner: D3a-WP4 — 30 §6.6 html reclassifiers (`@twinkleplop/html@0.1.4` `src/reclassifiers.ts`):
//! `raw_script` → javascript, `raw_style` → css, each with its own reclassifiers.

use super::super::reclass::Pass;
use super::super::reclass::embed::{EmbedEntry, embed_grammars};
use super::language_fn;
use crate::highlight::Language;

pub(super) fn passes() -> Vec<Pass> {
    vec![embed_grammars(vec![
        ("raw_script", EmbedEntry::of(language_fn(Language::Javascript))),
        ("raw_style", EmbedEntry::of(language_fn(Language::Css))),
    ])]
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::corpus;
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        corpus::check(Language::Html, "html");
    }

    #[test]
    fn script_and_style_are_embedded() {
        let got = super::super::tokenize(
            Language::Html,
            "<script>let a = 1;</script><style>a { color: red; }</style>",
        )
        .unwrap();
        assert!(got.contains(&(8, 11, "keyword")), "{got:?}");
        assert!(got.contains(&(38, 43, "property")), "{got:?}");
        assert!(!got.iter().any(|t| t.2.starts_with("raw_")), "{got:?}");
    }
}
