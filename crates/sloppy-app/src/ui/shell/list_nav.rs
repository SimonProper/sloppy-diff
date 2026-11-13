//! owner: D1-WP7 — 10 §6.11 R107: list_nav

use rune::{Key, KeyEvent};

/// Arrow/Enter navigation over a list (D1-R107).
pub struct ListNav<'a> {
    pub active: usize,
    pub count: usize,
    /// The list the moved-to row is revealed in. `list_nav` has no `Tx`, so the caller does it
    /// after `on_move`: `tx.scroll_into_view_in(list_key, row)` (GAP(D1-WP7-2)).
    pub list_key: Option<&'a str>,
    pub on_move: &'a mut dyn FnMut(usize),
    pub on_enter: &'a mut dyn FnMut(),
}

/// Returns whether it consumed the key.
pub fn list_nav(key: &KeyEvent, nav: ListNav) -> bool {
    let step = match key.key {
        Key::Enter => {
            (nav.on_enter)();
            return true;
        }
        Key::Down => 1,
        // -1 mod count
        Key::Up => nav.count.saturating_sub(1),
        _ => return false,
    };
    if nav.count > 0 {
        (nav.on_move)((nav.active + step) % nav.count);
    }
    true
}
