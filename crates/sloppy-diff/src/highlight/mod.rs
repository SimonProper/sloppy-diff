//! owner: D3a-WP7 — 30 §6.6 D3a-R60..R69: languages, the twinkleplop port behind `token_ranges`, highlight_*

pub mod token;
pub(crate) mod tp;

pub use token::{Language, LineToken, TokenRole, TokenType, role_of};

use std::borrow::Borrow;
use std::sync::OnceLock;

use regex::Regex;
use sloppy_core::js::is_js_space;
use sloppy_core::types::{DiffFile, FileStatus, LineKind};
use sloppy_git::read_file_at;

/// Whole old/new file texts, for html/svelte blocks that open before the hunk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sources {
    pub old: Option<String>,
    pub new: Option<String>,
}

/// A tokeniser failure; every caller treats it like "no grammar".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightError(pub String);

impl std::fmt::Display for HighlightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HighlightError {}

pub fn detect_language(path: &str) -> Option<Language> {
    use Language::*;
    let name = path.rsplit('/').next().unwrap_or(path);
    match name {
        ".bashrc" | ".zshrc" => return Some(Bash),
        ".prettierrc" => return Some(Json),
        _ => {}
    }
    let dot = name.rfind('.').filter(|&d| d > 0)?;
    Some(match name[dot + 1..].to_lowercase().as_str() {
        "sh" | "bash" | "zsh" => Bash,
        "c" | "h" | "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => Cpp,
        "css" | "scss" | "pcss" => Css,
        "go" => Go,
        "html" | "htm" => Html,
        "js" | "mjs" | "cjs" => Javascript,
        "json" | "jsonc" => Json,
        "md" | "markdown" => Markdown,
        "py" => Python,
        "rs" => Rust,
        "sql" => Sql,
        "svelte" => Svelte,
        "toml" => Toml,
        "jsx" | "tsx" => Tsx,
        "ts" | "mts" | "cts" => Typescript,
        "yml" | "yaml" => Yaml,
        _ => return None,
    })
}

/// `from_name(name)`, else `detect_language("code." + name)`.
pub fn fence_language(name: &str) -> Option<Language> {
    Language::from_name(name).or_else(|| detect_language(&format!("code.{name}")))
}

/// Every token the twinkleplop port emits: byte offsets, in order, non-overlapping.
pub fn token_ranges(lang: Language, text: &str) -> Result<Vec<(usize, usize, TokenType)>, HighlightError> {
    tp::tokens(lang, text)?
        .into_iter()
        .map(|(start, end, name)| {
            let ty = TokenType::from_name(name).ok_or_else(|| HighlightError(format!("unknown token type {name}")))?;
            Ok((start, end, ty))
        })
        .collect()
}

/// `token_ranges(...).ok()`.
pub fn highlight_block(lang: Language, text: &str) -> Option<Vec<(usize, usize, TokenType)>> {
    token_ranges(lang, text).ok()
}

/// `lead + lines.join("\n")` tokenised in one go, each token cut at every `\n` into per-line pieces; the lead's
/// line is dropped. `None` when the tokeniser fails (D3a-R63).
fn highlight_lines<S: Borrow<str>>(lines: &[S], lang: Language, lead: &str) -> Option<Vec<Vec<LineToken>>> {
    if lines.is_empty() {
        return Some(vec![]);
    }
    let text = format!("{lead}{}", lines.join("\n"));
    let tokens = token_ranges(lang, &text).ok()?;
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let end_of = |r: usize| starts.get(r + 1).map_or(text.len(), |next| next - 1);
    let mut rows = vec![Vec::new(); starts.len()];
    let mut row = 0;
    for (start, end, ty) in tokens {
        while row + 1 < starts.len() && starts[row + 1] <= start {
            row += 1;
        }
        let mut r = row;
        loop {
            let (from, to) = (start.max(starts[r]), end.min(end_of(r)));
            if from < to {
                rows[r].push(LineToken {
                    start: (from - starts[r]) as u32,
                    end: (to - starts[r]) as u32,
                    ty,
                });
            }
            if r + 1 >= starts.len() || starts[r + 1] >= end {
                break;
            }
            r += 1;
        }
    }
    rows.drain(..usize::from(!lead.is_empty()));
    // a line holding a `\n` would shift every row after it: give up, as the old app did
    (rows.len() == lines.len()).then_some(rows)
}

/// One `Vec<LineToken>` per line; one empty Vec per line without a grammar.
pub fn highlight_text(path: &str, lines: &[String]) -> Vec<Vec<LineToken>> {
    detect_language(path)
        .and_then(|lang| highlight_lines(lines, lang, ""))
        .unwrap_or_else(|| vec![Vec::new(); lines.len()])
}

/// Sets `language` and every line's `tokens` (D3a-R65).
pub fn highlight_file(file: &mut DiffFile, sources: Option<&Sources>) {
    let lang = detect_language(&file.new_path);
    file.language = lang.map(|l| l.as_str().to_string());
    let old_src = sources.and_then(|s| s.old.as_deref());
    let new_src = sources.and_then(|s| s.new.as_deref());
    for hunk in &mut file.hunks {
        // each side on its own, so the tokeniser only sees code that really existed
        let side = |skip: LineKind, source: Option<&str>, start: u32| {
            let lines: Vec<&str> = hunk
                .lines
                .iter()
                .filter(|l| l.kind != skip)
                .map(|l| l.text.as_str())
                .collect();
            highlight_lines(&lines, lang?, &open_block(source, start))
        };
        let mut old = side(LineKind::Add, old_src, hunk.old_start)
            .unwrap_or_default()
            .into_iter();
        let mut new = side(LineKind::Del, new_src, hunk.new_start)
            .unwrap_or_default()
            .into_iter();
        for line in &mut hunk.lines {
            line.tokens = match line.kind {
                LineKind::Del => old.next(),
                LineKind::Ctx => {
                    old.next();
                    new.next()
                }
                LineKind::Add => new.next(),
            }
            .unwrap_or_default();
        }
    }
}

/// In runs of 16 files; Svelte/Html read both sides for their open blocks (D3a-R66).
pub async fn highlight_files(root: &str, from: &str, to: &str, files: &mut [DiffFile]) {
    for run in files.chunks_mut(16) {
        futures::future::join_all(run.iter_mut().map(|file| async move {
            let embeds = matches!(detect_language(&file.new_path), Some(Language::Svelte | Language::Html));
            if !embeds || file.binary {
                return highlight_file(file, None);
            }
            let old = async {
                if file.status == FileStatus::Added {
                    return None;
                }
                let rev = if from.is_empty() { "HEAD" } else { from };
                read_file_at(root, rev, &file.old_path).await.ok().flatten()
            };
            let new = async {
                if file.status == FileStatus::Deleted {
                    return None;
                }
                read_file_at(root, to, &file.new_path).await.ok().flatten()
            };
            let (old, new) = tokio::join!(old, new);
            highlight_file(file, Some(&Sources { old, new }));
        }))
        .await;
    }
}

/// The `<script…>` / `<style…>` tag still open before `line`, plus "\n"; "" otherwise (D3a-R64).
pub fn open_block(source: Option<&str>, line: u32) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let Some(source) = source.filter(|s| !s.is_empty()) else {
        return String::new();
    };
    // the first `line - 1` lines, as JS `split('\n', line - 1)`; `line == 0` keeps them all
    let before = match line {
        0 => source,
        1 => "",
        n => source
            .match_indices('\n')
            .nth(n as usize - 2)
            .map_or(source, |(i, _)| &source[..i]),
    };
    // ASCII-only case folding on the name, as JS `/i` without `u`
    let tag = TAG.get_or_init(|| Regex::new(r"<(/?)(?i-u:script|style)(?-u:\b)[^>]*>").unwrap());
    match tag.captures_iter(before).last() {
        Some(c) if c[1].is_empty() => {
            let mut open = String::new();
            for ch in c[0].chars() {
                if !is_js_space(ch) {
                    open.push(ch);
                } else if !open.ends_with(' ') {
                    open.push(' ');
                }
            }
            open + "\n"
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every type a grammar can emit is a `TokenType`, so `token_ranges` never fails on a name.
    #[test]
    fn every_grammar_type_is_a_token_type() {
        for lang in [
            Language::Bash,
            Language::Cpp,
            Language::Css,
            Language::Go,
            Language::Html,
            Language::Javascript,
            Language::Json,
            Language::Markdown,
            Language::Python,
            Language::Rust,
            Language::Sql,
            Language::Svelte,
            Language::Toml,
            Language::Tsx,
            Language::Typescript,
            Language::Yaml,
        ] {
            for name in &tp::compiled(lang).unwrap().token_types {
                assert!(TokenType::from_name(name).is_some(), "{lang:?}: {name}");
            }
        }
    }

    #[test]
    fn open_block_line_zero_reads_everything() {
        assert_eq!(open_block(Some("x\n<style a>"), 0), "<style a>\n");
        assert_eq!(open_block(Some("x\n<style a>"), 2), "");
        assert_eq!(open_block(Some("<style>\n</style>"), 9), "");
    }

    #[test]
    fn highlight_lines_drops_the_lead_and_rejects_newlines_in_lines() {
        let rows = highlight_lines(&["a"], Language::Typescript, "x y\n").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0].start, 0);
        assert_eq!(highlight_lines(&["a\nb"], Language::Typescript, ""), None);
    }
}
