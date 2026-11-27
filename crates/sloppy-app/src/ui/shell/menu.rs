//! owner: D1-WP4 — 10 §6.1 R9: menus, close_tab

use rune::{MenuItem, Tx};

use super::router::reload;
use crate::AppState;

/// The old `window.closeTab` (D1-R98); File ▸ Close Tab (⌘W). False when `here` isn't closable.
pub fn close_tab(s: &mut AppState, tx: &mut Tx) -> bool {
    // D1-R98: `here`, `keys` and `close(here)` are the WorktreeStrip's (D1-WP5)
    super::strip::close_here(s, tx)
}

/// D1-R9: the custom macOS menu items. Edit and Window ▸ Minimize/Close come from `standard_menus()`;
/// zoom (⌘+ / ⌘− / ⌘0) is not ported (U5).
// POST-V1(PV1): off macOS there is no menu bar: `on_key` `mod+w` → close_tab, `mod+shift+w` → close_window.
pub fn menu_items() -> Vec<MenuItem<AppState>> {
    let key = |k: &str| k.parse().expect("a valid key equivalent");
    vec![
        MenuItem::new("Close Tab", |s, tx| {
            close_tab(s, tx);
        })
        .menu("File")
        .key_equivalent(key("cmd+w")),
        MenuItem::new("Close Window", |_, tx| tx.close_window())
            .menu("File")
            .key_equivalent(key("cmd+shift+w")),
        MenuItem::new("Reload", |s: &mut AppState, _| {
            let b = s.shell.bridge().clone();
            reload(s, &b, true);
        })
        .menu("View")
        .key_equivalent(key("cmd+r")),
        MenuItem::new("Toggle Full Screen", |_, tx| tx.toggle_full_screen())
            .menu("View")
            .key_equivalent(key("ctrl+cmd+f")),
        MenuItem::new("Zoom", |_, tx| tx.toggle_maximized()).menu("Window"),
    ]
    .into_iter()
    .chain(go_menu())
    .collect()
}

/// Go ▸ the navigation every page shares: tabs, places, items. A menu's key equivalent reaches the app before
/// a focused field, so ⌃⌘H moves to the previous place from the composer too. Each runs the action the page
/// attached under that id, so it does nothing where there's none.
fn go_menu() -> Vec<MenuItem<AppState>> {
    use crate::actions::{go, run_id};
    // a menu item takes a fn, not a closure: one per id, in `go::MENU`'s order
    let runs: [fn(&mut AppState, &mut Tx); 6] = [
        |s, tx| _ = run_id(s, tx, go::TAB_NEXT),
        |s, tx| _ = run_id(s, tx, go::TAB_PREVIOUS),
        |s, tx| _ = run_id(s, tx, go::PLACE_NEXT),
        |s, tx| _ = run_id(s, tx, go::PLACE_PREVIOUS),
        |s, tx| _ = run_id(s, tx, go::ITEM_NEXT),
        |s, tx| _ = run_id(s, tx, go::ITEM_PREVIOUS),
    ];
    go::MENU
        .iter()
        .zip(runs)
        .map(|(&(_, title, chord), run)| {
            MenuItem::new(title, run)
                .menu("Go")
                .key_equivalent(chord.parse().expect("a valid key equivalent"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn key_equivalents_parse() {
        assert_eq!(super::menu_items().len(), 11);
    }
}
