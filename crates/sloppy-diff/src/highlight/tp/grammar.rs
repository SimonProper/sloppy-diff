//! owner: D3a-WP3 — 30 §6.6 grammar JSON loading, assets/twinkleplop/<lang>.json (port rule 1)
//! The raw grammars dumped by tools/twinkleplop/dump.mjs, parsed into core's `Grammar` shape (types.ts).

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Language;

/// `Grammar`: states in definition order (the first is the entry state).
#[derive(Debug, Clone)]
pub(crate) struct Grammar {
    pub name: Option<String>,
    pub states: Vec<(String, State)>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct State {
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub fallback: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Rule {
    #[serde(rename = "match", default)]
    pub matches: Option<OneOrMany<String>>,
    #[serde(default)]
    pub range: Option<OneOrMany<[Bound; 2]>>,
    #[serde(default)]
    pub match_within: Option<Within>,
    #[serde(default)]
    pub any: bool,
    #[serde(default)]
    pub boundary: bool,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub exit: bool,
    #[serde(default)]
    pub seal: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Within {
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub escape: Option<String>,
    #[serde(default)]
    pub multiline: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum OneOrMany<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> OneOrMany<T> {
    pub fn as_slice(&self) -> &[T] {
        match self {
            OneOrMany::One(one) => std::slice::from_ref(one),
            OneOrMany::Many(many) => many,
        }
    }
}

/// A range end: a code unit, or a string whose first UTF-16 unit is used (`charCodeAt(0)`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Bound {
    Code(u32),
    Char(String),
}

impl Bound {
    /// `None` for `""` (JS gets NaN there, and the range covers nothing).
    pub fn code(&self) -> Option<u32> {
        match self {
            Bound::Code(c) => Some(*c),
            Bound::Char(s) => s.encode_utf16().next().map(u32::from),
        }
    }
}

impl Grammar {
    pub fn parse(json: &str) -> Result<Grammar, String> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            name: Option<String>,
            states: Map<String, Value>, // serde_json preserve_order keeps definition order
        }
        let raw: Raw = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let states = raw
            .states
            .into_iter()
            .map(|(name, v)| {
                let state: State = serde_json::from_value(v).map_err(|e| format!("state {name:?}: {e}"))?;
                Ok((name, state.normalized()))
            })
            .collect::<Result<_, String>>()?;
        Ok(Grammar { name: raw.name, states })
    }
}

impl State {
    /// JS tests these fields for truthiness, so `""` counts as absent.
    fn normalized(mut self) -> State {
        let none_if_empty = |s: &mut Option<String>| {
            if s.as_deref() == Some("") {
                *s = None;
            }
        };
        none_if_empty(&mut self.fallback);
        for rule in &mut self.rules {
            none_if_empty(&mut rule.token);
            none_if_empty(&mut rule.state);
            if let Some(OneOrMany::One(m)) = &rule.matches
                && m.is_empty()
            {
                rule.matches = None;
            }
        }
        self
    }
}

/// The dumped `raw_grammar` JSON of `lang`.
pub(crate) fn raw(lang: Language) -> &'static str {
    match lang {
        Language::Bash => include_str!("../../../assets/twinkleplop/bash.json"),
        Language::Cpp => include_str!("../../../assets/twinkleplop/cpp.json"),
        Language::Css => include_str!("../../../assets/twinkleplop/css.json"),
        Language::Go => include_str!("../../../assets/twinkleplop/go.json"),
        Language::Html => include_str!("../../../assets/twinkleplop/html.json"),
        Language::Javascript => include_str!("../../../assets/twinkleplop/javascript.json"),
        Language::Json => include_str!("../../../assets/twinkleplop/json.json"),
        Language::Markdown => include_str!("../../../assets/twinkleplop/markdown.json"),
        Language::Python => include_str!("../../../assets/twinkleplop/python.json"),
        Language::Rust => include_str!("../../../assets/twinkleplop/rust.json"),
        Language::Sql => include_str!("../../../assets/twinkleplop/sql.json"),
        Language::Svelte => include_str!("../../../assets/twinkleplop/svelte.json"),
        Language::Toml => include_str!("../../../assets/twinkleplop/toml.json"),
        Language::Tsx => include_str!("../../../assets/twinkleplop/tsx.json"),
        Language::Typescript => include_str!("../../../assets/twinkleplop/typescript.json"),
        Language::Yaml => include_str!("../../../assets/twinkleplop/yaml.json"),
    }
}
