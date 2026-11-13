//! owner: D1-WP7 — 10 §6.11 R104–R110: repo/ref/commit pickers

use std::collections::HashMap;

use rune::{El, TextStyle, el, row, text};

use crate::ui::visual::theme::Radius;
use crate::ui::visual::{t, ty};

pub mod commit_card;
pub mod commit_list;
pub mod ref_picker;
pub mod repo_button;
pub mod repo_list;

/// `Shell.pickers`: each picker's state by its `id`.
#[derive(Default)]
pub struct PickersState {
    pub(crate) refs: HashMap<String, ref_picker::RefPickerState>,
    pub(crate) commit_lists: HashMap<String, commit_list::CommitListState>,
    pub(crate) repo_lists: HashMap<String, repo_list::RepoListState>,
    /// the mode bar's RepoButton popover
    pub(crate) repo_button_open: bool,
}

/// 10.5 px regular (counts, footers).
pub(crate) const SMALL_10_5: TextStyle = TextStyle::new(10.5, 400.0).lh(10.5 * 1.5);
/// 10 px monospace (ref and branch badges).
pub(crate) const BADGE_MONO: TextStyle = TextStyle::new(10.0, 400.0).mono().lh(15.0);

/// A 1 px `line` rule across its parent (the old border-top / border-bottom).
pub(crate) fn rule() -> El {
    el().h(1.0).w_full().fill(t().line).a11y_hidden()
}

/// A badge: radius sm, border `line`, padding x 4, mono 10 `muted`.
pub(crate) fn badge(s: &str) -> El {
    let t = t();
    row()
        .radius(t.radius(Radius::Sm))
        .border(1.0, t.line)
        .px(4.0)
        .child(text(s).font(BADGE_MONO).color(t.muted).truncate())
}

/// The empty list's `Press ↵ to {verb} {query}` (12 `muted`, the query mono `fg`).
pub(crate) fn press_enter(verb: &str, query: &str) -> El {
    let t = t();
    let words = |s: &str| text(s).font(ty::UI).color(t.muted);
    row()
        .center()
        .gap(4.0)
        .flex_wrap()
        .child(words("Press"))
        .child(
            row()
                .radius(t.radius(Radius::Sm))
                .border(1.0, t.line)
                .px(4.0)
                .child(text("↵").font(ty::META.mono()).color(t.muted)),
        )
        .child(words(&format!("to {verb}")))
        .child(text(query).font(ty::UI.mono()).color(t.fg))
}

/// The empty list's line: 12 `muted`, padding y 24, centred.
pub(crate) fn empty_note(content: El) -> El {
    row().w_full().py(24.0).px(12.0).center().child(content)
}

/// `time_ago` against the wall clock.
pub(crate) fn ago(iso: &str) -> String {
    sloppy_core::types::time_ago(iso, sloppy_core::json::now_ms())
}
