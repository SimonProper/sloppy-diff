//! owner: D5-WP7 — 50 §7.9: LinesChip
//! Keys: the pill `key`, its label button `{key}/jump`, the × `{key}/remove`.

use std::rc::Rc;

use rune::{El, Tx, row, text};
use sloppy_chat::short_lines;
use sloppy_core::types::Anchor;

use crate::AppState;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{t, ty};

pub type OnAnchor = Rc<dyn Fn(&mut AppState, &mut Tx, &Anchor)>;
pub type On = Rc<dyn Fn(&mut AppState, &mut Tx)>;

/// Lines added to a chat: `L12–15 cart.ts`, pressing it shows them; × takes them out again.
pub fn lines_chip(key: impl Into<String>, a: &Anchor, on_jump: Option<OnAnchor>, on_remove: Option<On>) -> El {
    let th = t();
    let key = key.into();
    let base = a.path.rsplit('/').next().unwrap_or_default();
    let anchor = a.clone();
    let mut label = row()
        .key(format!("{key}/jump"))
        .role("button")
        .focusable(true)
        .min_w(0.0)
        .shrink()
        .pl(10.0)
        .pr(if on_remove.is_some() { 2.0 } else { 10.0 })
        .hover_group()
        .help(format!("Show {} of {} in the diff", a.label, a.path))
        .child(
            text(format!("{} {base}", short_lines(&a.label)))
                .font(ty::META.features(ty::TNUM))
                .color(th.muted)
                .group_color(th.fg)
                .truncate(),
        );
    if let Some(on) = on_jump {
        label = label.on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx, &anchor));
    }
    let mut pill = row()
        .key(key.clone())
        .h(24.0)
        .gap(2.0)
        .items_center()
        .min_w(0.0)
        .radius(th.radius(Radius::Full))
        .border(1.0, th.line)
        .child(label);
    if let Some(on) = on_remove {
        pill = pill.child(
            row()
                .key(format!("{key}/remove"))
                .role("button")
                .focusable(true)
                .label(format!("Remove {} of {}", a.label, a.path))
                .size(16.0, 16.0)
                .mr(4.0)
                .center()
                .radius(8.0)
                .hover(th.subtle)
                .hover_group()
                .child(text("×").font(ty::META).color(th.muted).group_color(th.fg))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx)),
        );
    }
    pill
}
