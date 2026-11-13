//! owner: D2-WP3 — 20 §7.6: file_icon
//! A file's type as a mark in a square, or a folded page. Rune has no inherited colour, so
//! `file_icon` draws in the window's foreground; `file_icon_in` takes the parent's colour.

use rune::{Color, El, TextStyle, el, text};

use crate::ui::visual::icons::leak_icon;

/// The mark for `path` (20 §7.6 table, first match wins), on its lowercased extension.
pub fn mark(path: &str) -> Option<&'static str> {
    let path = path.to_lowercase();
    let (_, ext) = path.rsplit_once('.')?;
    Some(match ext {
        "ts" | "tsx" | "cts" | "ctsx" | "mts" | "mtsx" => "TS",
        "js" | "jsx" | "cjs" | "cjsx" | "mjs" | "mjsx" => "JS",
        "svelte" => "S",
        "h" | "hh" | "hpp" | "hxx" => "H",
        "cc" | "cpp" | "cxx" => "C+",
        "c" => "C",
        "m" | "mm" => "M",
        "json" => "{}",
        "md" => "MD",
        "css" | "scss" => "#",
        "html" => "<>",
        "py" => "PY",
        "rs" => "RS",
        "go" => "GO",
        "sh" | "zsh" | "bash" => "$",
        _ => return None,
    })
}

pub fn file_icon(path: &str) -> El {
    file_icon_in(path, None)
}

/// [`file_icon`] in `color` (CSS `currentColor`); None = the window's foreground.
pub fn file_icon_in(path: &str, color: Option<Color>) -> El {
    let ink = |e: El| match color {
        Some(c) => e.color(c),
        None => e,
    };
    let Some(m) = mark(path) else {
        return ink(rune::icon(crate::ui::visual::icons::file_page(), 14.0)).a11y_hidden();
    };
    let square = leak_icon(
        "file-mark",
        14.0,
        r#"<rect width="14" height="14" rx="3" opacity="0.14"/>"#.into(),
    );
    let size = if m.chars().count() > 1 { 6.5 } else { 8.0 };
    el().size(14.0, 14.0)
        .center()
        .a11y_hidden()
        .child(ink(rune::icon(square, 14.0)).absolute(0.0, 0.0))
        // the mark's middle sits at y 7.4 of 14
        .child(ink(text(m).font(TextStyle::new(size, 700.0).lh(size))).offset(0.0, 0.4))
}
