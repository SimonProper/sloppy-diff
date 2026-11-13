//! owner: D3a-WP4 — 30 §6.6 per-language pipelines: `create_language(compile(grammar), reclassifiers)` for all
//! 16 languages. Each `lang/<name>.rs` exposes `passes()`, its package's reclassifier list in pipeline order
//! (fidelity is always "high", so `tag(..)`/`always(..)` entries are plain passes).

mod bash;
mod cpp;
mod css;
mod go;
mod html;
mod javascript;
mod json;
mod markdown;
mod python;
mod rust;
mod sql;
mod svelte;
mod toml;
mod tsx;
mod typescript;
mod yaml;

use std::sync::{Arc, OnceLock};

use super::reclass::embed::LanguageFn;
use super::reclass::{self, Pass, Stream, Sym, sym};
use super::{LANGS, byte_offsets, compiled, vm};
use crate::highlight::{HighlightError, Language};

struct Pipeline {
    /// grammar token type index → interned name.
    syms: Vec<Sym>,
    passes: Vec<Pass>,
}

fn passes(lang: Language) -> Vec<Pass> {
    match lang {
        Language::Bash => bash::passes(),
        Language::Cpp => cpp::passes(),
        Language::Css => css::passes(),
        Language::Go => go::passes(),
        Language::Html => html::passes(),
        Language::Javascript => javascript::passes(),
        Language::Json => json::passes(),
        Language::Markdown => markdown::passes(),
        Language::Python => python::passes(),
        Language::Rust => rust::passes(),
        Language::Sql => sql::passes(),
        Language::Svelte => svelte::passes(),
        Language::Toml => toml::passes(),
        Language::Tsx => tsx::passes(),
        Language::Typescript => typescript::passes(),
        Language::Yaml => yaml::passes(),
    }
}

fn pipeline(lang: Language) -> Result<&'static Pipeline, HighlightError> {
    static CACHE: [OnceLock<Pipeline>; LANGS] = [const { OnceLock::new() }; LANGS];
    let g = compiled(lang)?;
    Ok(CACHE[lang as usize].get_or_init(|| Pipeline {
        syms: g.token_types.iter().map(|t| sym(t)).collect(),
        passes: passes(lang),
    }))
}

/// The package's `tokenize()(input)` over UTF-16 units: lex, then run the reclassifier pipeline.
pub(crate) fn run_units(lang: Language, units: &[u16]) -> Result<Stream, HighlightError> {
    let p = pipeline(lang)?;
    let mut tokens = vm::tokenize(units, compiled(lang)?).map_err(HighlightError)?;
    for t in tokens.iter_mut().step_by(3) {
        *t = p.syms[*t as usize];
    }
    let s = Stream {
        tokens,
        vocab: p.syms.clone(),
        frames: None,
        failure: None,
    };
    let mut s = reclass::run(units, s, &p.passes);
    match s.failure.take() {
        Some(error) => Err(error),
        None => Ok(s),
    }
}

/// `lang`'s pipeline as an embedding `LanguageFn` (html/svelte `<script>`, `<style>`, `{…}`).
pub(crate) fn language_fn(lang: Language) -> LanguageFn {
    Arc::new(move |units: &[u16]| {
        run_units(lang, units).unwrap_or_else(|error| Stream {
            failure: Some(error),
            ..Stream::default()
        })
    })
}

/// The reclassified (`final`) token stream of `text`: `(start, end, type name)` with UTF-8 byte offsets.
pub(crate) fn tokenize(lang: Language, text: &str) -> Result<Vec<(usize, usize, &'static str)>, HighlightError> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let s = run_units(lang, &units)?;
    let at = byte_offsets(text);
    Ok((0..s.count())
        .map(|i| (at[s.start(i)] as usize, at[s.end(i)] as usize, reclass::name(s.ty(i))))
        .collect())
}

#[cfg(test)]
pub(crate) mod corpus {
    //! T-CORPUS-<lang>, reclassifier half: exact equality with `final` in `tests/corpus/<lang>.json`.
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Row {
        name: String,
        input: String,
        #[serde(rename = "final")]
        want: Vec<(usize, usize, String)>,
    }

    /// Compare every token with `final`, embedded bodies included.
    pub(crate) fn diff(lang: Language, file: &str) -> Vec<String> {
        let path = format!("{}/tests/corpus/{file}.json", env!("CARGO_MANIFEST_DIR"));
        let rows: Vec<Row> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut failures = Vec::new();
        for row in rows {
            let want = row.want;
            let got: Vec<(usize, usize, String)> = tokenize(lang, &row.input)
                .unwrap()
                .into_iter()
                .map(|(s, e, t)| (s, e, t.to_string()))
                .collect();
            if got != want {
                let at = got
                    .iter()
                    .zip(&want)
                    .position(|(a, b)| a != b)
                    .unwrap_or(got.len().min(want.len()));
                failures.push(format!(
                    "{file} {}: first difference at token {at}: got {:?}, want {:?}",
                    row.name,
                    got.get(at),
                    want.get(at)
                ));
            }
        }
        failures
    }

    /// Asserts exact equality with `final` for every row.
    pub(crate) fn check(lang: Language, file: &str) {
        let failures = diff(lang, file);
        assert!(
            failures.is_empty(),
            "{} rows differ:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}
