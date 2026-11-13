//! owner: D5-WP6 — 50 §7.10: Steps
//! The reader's open/folded choice is kept here per `key` (gap D5-WP0-7). The toggle is keyed `key`,
//! the open list `{key}/steps`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use rune::{El, Spring, SpringPair, Transition, col, row};

use crate::AppState;
use crate::ui::visual::icons::{Icon, icon};
use crate::ui::visual::primitives::tool_text::tool_text_in;
use crate::ui::visual::t;
use crate::ui::visual::type_ as ty;

#[derive(Default)]
pub struct Steps {
    /// unique per instance: the reader's open/closed choice is kept under it
    pub key: String,
    pub summary: String,
    pub working: bool,
    pub prefer_open: bool,
    pub children: Vec<El>,
}

thread_local! {
    // ponytail: never pruned; a few bytes per Steps ever shown
    static CHOSEN: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

pub fn steps(p: Steps) -> El {
    let t = t();
    let chosen = CHOSEN.with_borrow(|c| c.get(&p.key).copied());
    let open = chosen.unwrap_or(p.working || p.prefer_open);
    let key = p.key.clone();
    let toggle = row()
        .key(p.key.clone())
        .role("button")
        .focusable(true)
        .expanded(open)
        .h(26.0)
        .ml(-2.0)
        .pl(2.0)
        .pr(6.0)
        .gap(7.0)
        .items_center()
        .radius(6.0)
        .self_start()
        .hover_group()
        .child(
            icon(Icon::ChevronRight, 12.0, t.muted)
                .group_color(t.fg)
                .icon_rotation(if open { FRAC_PI_2 } else { 0.0 }),
        )
        .child(tool_text_in(&p.summary, ty::UI, Some(t.muted)).group_color(t.fg))
        .on_press(move |_: &mut AppState| {
            CHOSEN.with_borrow_mut(|c| c.insert(key.clone(), !open));
        });
    let mut out = col().mb(10.0).items_stretch().child(toggle);
    if open {
        let unfold = Transition::offset(0.0, -3.0)
            .combined(Transition::opacity())
            .springs(SpringPair::new(Spring::smooth(0.15, 0.0), Spring::NONE));
        out = out.child(
            row()
                .key(format!("{}/steps", p.key))
                .mt(4.0)
                .mb(4.0)
                .ml(7.0)
                .items_stretch()
                .child(col().w(1.0).fill(t.line).a11y_hidden())
                .child(
                    col()
                        .pl(14.0)
                        .gap(8.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .shrink()
                        .children(p.children),
                )
                .transition(unfold),
        );
    }
    out
}
