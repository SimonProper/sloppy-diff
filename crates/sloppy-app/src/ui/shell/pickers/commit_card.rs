//! owner: D1-WP7 — 10 §7.9: CommitCard

use rune::{El, col, row, text};
use sloppy_core::js::locale_date_string;
use sloppy_core::types::CommitInfo;

use super::ago;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{t, ty};

/// The single-commit card above the files (D1-R131 row `commit-card`). The host gives it the
/// page column's width.
pub fn commit_card(commit: &CommitInfo) -> El {
    let t = t();
    let meta = |s: &str| text(s).font(ty::SMALL).color(t.faint);
    let mut line = row()
        .flex_wrap()
        .center_y()
        .gaps(8.0, 4.0)
        .mt(12.0)
        .child(text(commit.author.clone()).font(ty::SMALL).color(t.muted))
        .child(meta("·"))
        .child(meta(&format!("{} ago", ago(&commit.date))).help(locale_date_string(&commit.date)))
        .child(meta("·"))
        .child(
            row()
                .radius(t.radius(Radius::Sm))
                .fill(t.subtle)
                .px(4.0)
                .child(text(commit.sha.clone()).font(ty::META.mono()).color(t.accent)),
        );
    let note = match commit.parents.len() {
        0 => Some("first commit, compared against an empty tree"),
        1 => None,
        _ => Some("merge commit, compared against its first parent"),
    };
    if let Some(note) = note {
        line = line.child(meta("·")).child(meta(note));
    }
    let mut card = col()
        .key("commit-card")
        .w_full()
        .radius(t.radius(Radius::Xxl))
        .border(1.0, t.line)
        .fill(t.surface)
        .px(16.0)
        .py(14.0)
        .child(text(commit.subject.clone()).font(ty::SUBJECT).color(t.fg).wrap());
    if !commit.body.is_empty() {
        card = card.child(
            text(commit.body.clone())
                .font(ty::ROW.lh(12.5 * ty::LEADING_RELAXED))
                .color(t.muted)
                .wrap()
                .max_w(768.0)
                .mt(8.0),
        );
    }
    card.child(line)
}
