//! owner: D5-WP6 — 50 §7.10: Steps
//! The reader's open/folded choice is kept here per `key` (gap D5-WP0-7). The toggle is keyed `key`,
//! the open list `{key}/steps`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use rune::{El, Spring, SpringPair, Transition, Tx, col, row};

use rune_motion::motion::DEFAULT;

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
    /// the transcript it's in is being written. Pressed then, it isn't held in place: the transcript keeps
    /// following its end, where what's written comes in. Otherwise its line stays under the pointer
    pub live: bool,
    pub children: Vec<El>,
}

thread_local! {
    // ponytail: never pruned; a few bytes per Steps ever shown
    static CHOSEN: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

/// What a disclosure opens, as an accordion: a clip that's always there, as tall as what's in it, so it opens
/// from nothing to that on the layout's spring, what's under it moving down with its lower edge, and closes the
/// same way over what was in it, which stays drawn until it has.
pub fn unfold(content: Option<El>) -> El {
    let fade = Transition::opacity().springs(SpringPair::new(Spring::smooth(0.15, 0.0), DEFAULT));
    col()
        .clip_rounded(0.0)
        .motion(DEFAULT)
        .children(content.map(|c| c.transition(fade)))
}

pub fn steps(p: Steps) -> El {
    let t = t();
    let chosen = CHOSEN.with_borrow(|c| c.get(&p.key).copied());
    let open = chosen.unwrap_or(p.working || p.prefer_open);
    let (key, live) = (p.key.clone(), p.live);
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
        .on_press_tx(move |_: &mut AppState, tx: &mut Tx| {
            CHOSEN.with_borrow_mut(|c| c.insert(key.clone(), !open));
            // what's pressed stays under the pointer as it opens and closes: a transcript at its end follows its
            // end, and the line pressed moved up by what it opened. Not while it's written: holding the line
            // stops it following, and the end is what's read then
            if !live {
                tx.keep_on_screen(key.clone());
            }
        });
    let list = open.then(|| {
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
    });
    col().mb(10.0).items_stretch().child(toggle).child(unfold(list))
}
