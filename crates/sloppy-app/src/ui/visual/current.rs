//! owner: D2-WP2 — 20 §6.7: t(), begin_frame (relocated from mod.rs, 04 §1 rule 3)

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

use rune::Cx;

use super::store::ThemeStore;
use super::theme::Theme;

thread_local! {
    static CURRENT: RefCell<Option<Rc<Theme>>> = const { RefCell::new(None) };
}

/// The theme drawing this frame. Set once per view run by the root view (D1).
/// Before the first `begin_frame` it is `Theme::light()`.
pub fn t() -> Rc<Theme> {
    CURRENT.with(|c| c.borrow_mut().get_or_insert_with(|| Rc::new(Theme::light())).clone())
}

/// Resolves (cached) and installs `t()`.
pub fn begin_frame(store: &ThemeStore, cx: &Cx<impl Any>) {
    let theme = store.resolve(cx.system_dark());
    CURRENT.with(|c| *c.borrow_mut() = Some(theme));
    // gaps/D2-WP6.md 1: the animation thread has no Cx
    super::anim::set_reduced_motion(cx.is_reduced_motion());
}
