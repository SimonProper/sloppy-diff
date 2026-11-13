//! owner: D2-WP3 — 20 §7.6: tool_text
//! A tool call as progress shows it: "Reading <path>" puts the path in a chip with its file icon,
//! cut from its start so the file name shows. Rune has no inherited font or colour:
//! `tool_text` uses `ty::UI` in the window's foreground, `tool_text_in` the parent's.

use rune::{Color, El, TextStyle, row, text};

use super::file_icon::file_icon_in;
use crate::ui::visual::current::t;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

pub fn tool_text(text_: &str) -> El {
    tool_text_in(text_, ty::UI, None)
}

/// The path of `^(Reading) (.+)$` (JS `.` stops at line breaks).
pub fn reading(text_: &str) -> Option<&str> {
    text_
        .strip_prefix("Reading ")
        .filter(|p| !p.is_empty() && !p.contains(['\n', '\r', '\u{2028}', '\u{2029}']))
}

/// [`tool_text`] in the parent's `font` and `color` (None = the window's foreground).
pub fn tool_text_in(text_: &str, font: TextStyle, color: Option<Color>) -> El {
    let ink = |e: El| match color {
        Some(c) => e.color(c),
        None => e,
    };
    let Some(path) = reading(text_) else {
        return ink(text(text_).font(font)).truncate().help(text_).min_w(0.0).shrink();
    };
    let t = t();
    let chip = row()
        .items_center()
        .gap(4.0)
        .min_w(0.0)
        .shrink()
        .radius(t.radius(Radius::Calc {
            base: Box::new(Radius::Md),
            minus: 1.0,
        }))
        .border(1.0, t.line)
        .fill(t.surface)
        .pt(1.0)
        .pr(6.0)
        .pb(1.0)
        .pl(4.0)
        .help(path)
        .child(file_icon_in(path, color))
        .child(ink(text(path).font(font)).truncate_head().min_w(0.0).shrink());
    row()
        .items_center()
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .child(ink(text("Reading").font(font)))
        .child(chip)
}
