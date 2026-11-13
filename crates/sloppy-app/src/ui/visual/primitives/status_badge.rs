//! owner: D2-WP3 — 20 §7.1–7.6: status_badge

use rune::{El, el, text};
pub use sloppy_core::types::diff::FileStatus;

use crate::ui::visual::current::t;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::type_ as ty;

/// 16×16 letter badge (M/A/D/R/C) in the status colour, tooltip = the status word.
pub fn status_badge(status: FileStatus) -> El {
    let t = t();
    let (letter, word, c) = match status {
        FileStatus::Modified => ("M", "modified", t.r#mod),
        FileStatus::Added => ("A", "added", t.add),
        FileStatus::Deleted => ("D", "deleted", t.del),
        FileStatus::Renamed => ("R", "renamed", t.r#move),
        FileStatus::Copied => ("C", "copied", t.r#move),
    };
    el().size(16.0, 16.0)
        .center()
        .radius(t.radius(Radius::Calc {
            base: Box::new(Radius::Md),
            minus: 1.0,
        }))
        .border(1.0, alpha(c, 40.0))
        .fill(alpha(c, 10.0))
        .help(word)
        .child(text(letter).font(ty::BADGE).color(c))
}
