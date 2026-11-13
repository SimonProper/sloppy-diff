//! owner: D5-WP1 — 50 §6.9: first_line, display_markdown, dialect rules
//! The display cut (old `display_markdown`) is `threads::display_text`; the dialect pre-pass is D5-WP5's
//! `ui/chat/markdown.rs`.

use std::sync::LazyLock;

use regex::Regex;

/// D5-R44.
pub fn first_line(md: &str) -> String {
    static ESCAPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([!-/:-@\[-`{-~])").unwrap());
    let line = md.split('\n').next().unwrap_or("");
    ESCAPED
        .replace_all(line.strip_suffix('\\').unwrap_or(line), "$1")
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_line_without_markdown_escapes() {
        assert_eq!(first_line("Why \\*this\\*?\nmore"), "Why *this*?");
        assert_eq!(first_line("hard break\\\nnext"), "hard break");
        assert_eq!(first_line("a\\\\b \\x"), "a\\b \\x");
        assert_eq!(first_line(""), "");
    }
}
