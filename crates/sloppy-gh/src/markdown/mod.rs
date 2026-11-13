//! owner: D7-WP2 — 70 §6.6 R50–R55: github_markdown() → sanitised Markdown String

mod emit;
mod known;
mod passes;

/// D7-R50..R55: GitHub comment markdown (+ its bodyHTML) → sanitised CommonMark + GFM for rune-kit Markdown.
pub fn github_markdown(markdown: &str, github_html: &str) -> String {
    let k = known::known(github_html);
    emit::emit(&passes::to_html(markdown, &k), &k)
}
