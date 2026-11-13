//! owner: C-WP4 — 02 §3.10 (behaviour D2)

use serde::{Deserialize, Serialize};

/// Stored as "light" / "dark"; System is the absent key, never a stored "system" (D2 N1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// prefs `sloppy-diff:themes`; `vars` = declarations as a style attribute holds them, in Shape order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomTheme {
    pub id: String,
    pub label: String,
    /// built-in it was copied from
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vars: Option<String>,
}

/// themes.ts Roles: required UI roles, optional move/sidebar, and every TokenRole except Fg/Add/Del/Mod.
/// Static data, no serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roles {
    pub canvas: &'static str,
    pub surface: &'static str,
    pub subtle: &'static str,
    pub line: &'static str,
    pub fg: &'static str,
    pub muted: &'static str,
    pub faint: &'static str,
    pub add: &'static str,
    pub del: &'static str,
    pub r#mod: &'static str,
    pub r#move: Option<&'static str>,
    pub sidebar: Option<&'static str>,
    pub boolean: &'static str,
    pub comment: &'static str,
    pub variable: &'static str,
    pub keyword: &'static str,
    pub number: &'static str,
    pub operator: &'static str,
    pub punct: &'static str,
    pub regex: &'static str,
    pub string: &'static str,
    pub attribute: &'static str,
    pub builtin: &'static str,
    pub r#type: &'static str,
    pub constant: &'static str,
    pub decorator: &'static str,
    pub namespace: &'static str,
    pub parameter: &'static str,
    pub property: &'static str,
    pub function: &'static str,
    pub escape: &'static str,
    pub tag: &'static str,
    pub heading: &'static str,
}

/// --radius, fonts, --float, --raised, …: ORDERED (name, value) pairs.
pub type Shape = &'static [(&'static str, &'static str)];

/// Static data, no serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ThemeDef {
    pub id: &'static str,
    pub label: &'static str,
    pub dark: bool,
    pub about: &'static str,
    pub credit: Option<&'static str>,
    pub roles: Roles,
    pub shape: Shape,
}
