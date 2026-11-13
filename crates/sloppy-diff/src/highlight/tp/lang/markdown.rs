//! owner: D3a-WP4 — 30 §6.6 markdown reclassifiers (`@twinkleplop/markdown@0.1.4` `src/reclassifiers.ts`):
//! compound_styles. Fences stay `raw_code_block` (not retokenised).

use super::super::reclass::Pass;
use super::super::reclass::prims::compound_compose;

pub(super) fn passes() -> Vec<Pass> {
    vec![compound_compose(
        &[
            ("bold_open", "bold_close", "bold"),
            ("italic_open", "italic_close", "italic"),
            ("strike_open", "strike_close", "strike"),
            ("code_open", "code_close", "code"),
            ("link_text_open", "link_text_close", "link_text"),
            ("autolink_open", "autolink_close", "autolink"),
        ],
        true,
        " ",
        true,
    )]
}

#[cfg(test)]
mod tests {
    use crate::highlight::Language;

    #[test]
    fn corpus_final() {
        super::super::corpus::check(Language::Markdown, "markdown");
    }

    #[test]
    fn nested_styles_compose() {
        let got = super::super::tokenize(Language::Markdown, "**a *b* c**").unwrap();
        assert!(got.iter().any(|t| t.2 == "bold italic"), "{got:?}");
    }
}
