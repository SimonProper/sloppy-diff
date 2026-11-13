//! owner: D3a-WP3 — 30 §6.6 "The twinkleplop port" (S8), R62 lexer half
//! Grammar data (grammar.rs) → compiled tables (compile.rs) → tokenizer VM on UTF-16 units (vm.rs).
//! `lex` is the lexer-only stream (the 30 §6.6 rule 6 stopgap); D3a-WP4 adds reclass/ and lang/ on top of
//! `compiled` + `vm::tokenize`.

pub(crate) mod compile;
pub(crate) mod grammar;
pub(crate) mod lang;
pub(crate) mod reclass;
pub(crate) mod vm;

use std::sync::OnceLock;

use super::{HighlightError, Language};
use compile::Compiled;

const LANGS: usize = 16;

/// The compiled grammar of `lang`, built once.
pub(crate) fn compiled(lang: Language) -> Result<&'static Compiled, HighlightError> {
    static CACHE: [OnceLock<Result<Compiled, String>>; LANGS] = [const { OnceLock::new() }; LANGS];
    CACHE[lang as usize]
        .get_or_init(|| compile::compile(&grammar::Grammar::parse(grammar::raw(lang))?))
        .as_ref()
        .map_err(|e| HighlightError(e.clone()))
}

/// UTF-16 index → UTF-8 byte offset of `text`, `len_utf16 + 1` entries. An index inside a surrogate pair maps
/// to the pair's start (tools/twinkleplop/corpus.mjs does the same).
pub(crate) fn byte_offsets(text: &str) -> Vec<u32> {
    let mut at = Vec::with_capacity(text.len() + 1);
    for (byte, ch) in text.char_indices() {
        at.extend(std::iter::repeat_n(byte as u32, ch.len_utf16()));
    }
    at.push(text.len() as u32);
    at
}

/// The reclassified token stream `token_ranges` reads (lex → reclassify, D3a-WP4 via the INT ruling on gap
/// D3a-WP7). A compound markdown style (`"bold italic"`) keeps its first part that is a `TokenType`
/// (GAP(D3a-WP4-1), accepted by INT: a `LineToken` holds one type; the old CSS applied every class).
pub(crate) fn tokens(lang: Language, text: &str) -> Result<Vec<(usize, usize, &'static str)>, HighlightError> {
    let mut out = lang::tokenize(lang, text)?;
    // ponytail: outermost compound style wins; merged TokenStyle in D2 if needed
    for t in &mut out {
        if t.2.contains(' ') {
            let name: &'static str = t.2;
            t.2 = name
                .split(' ')
                .find(|p| super::TokenType::from_name(p).is_some())
                .unwrap_or(name);
        }
    }
    Ok(out)
}

/// The lexer-only token stream of `text`: `(start, end, type name)` with byte offsets.
pub(crate) fn lex(lang: Language, text: &str) -> Result<Vec<(usize, usize, &'static str)>, HighlightError> {
    let g = compiled(lang)?;
    let units: Vec<u16> = text.encode_utf16().collect();
    let tokens = vm::tokenize(&units, g).map_err(HighlightError)?;
    let at = byte_offsets(text);
    Ok(tokens
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[ty, start, end]| {
            (
                at[start as usize] as usize,
                at[end as usize] as usize,
                g.token_types[ty as usize].as_str(),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests;
