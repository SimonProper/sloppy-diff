//! owner: D3a-WP4 — 30 §6.6 svelte reclassifiers (`@twinkleplop/svelte@0.1.4` `src/reclassifiers.ts`):
//! block/directive braces `{#…}` `{:…}` `{/…}` `{@…}` → punctuation, then `raw_script` and
//! `raw_svelte_expression` → javascript, `raw_style` → css.

use super::super::reclass::Pass;
use super::super::reclass::embed::{EmbedEntry, embed_grammars};
use super::super::reclass::prims::{MatchedBracket, matched_bracket};
use super::language_fn;
use crate::highlight::Language;

pub(super) fn passes() -> Vec<Pass> {
    let js = language_fn(Language::Javascript);
    vec![
        matched_bracket(MatchedBracket {
            open_type: "expression",
            open_text: "{",
            close_type: "expression",
            close_text: "}",
            post_open_required: Some(("punctuation", &["#", ":", "/", "@"])),
            retag_open_to: Some("punctuation"),
            retag_close_to: Some("punctuation"),
        }),
        embed_grammars(vec![
            ("raw_script", EmbedEntry::of(js.clone())),
            ("raw_style", EmbedEntry::of(language_fn(Language::Css))),
            ("raw_svelte_expression", EmbedEntry::of(js)),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::corpus;
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        corpus::check(Language::Svelte, "svelte");
    }

    #[test]
    fn block_braces_become_punctuation() {
        let got = super::super::tokenize(Language::Svelte, "{#if a}x{/if} {b}").unwrap();
        assert_eq!(got[0], (0, 1, "punctuation"), "{got:?}");
        assert!(
            got.contains(&(15, 16, "identifier")) || got.contains(&(15, 16, "variable")),
            "{got:?}"
        );
    }
}
