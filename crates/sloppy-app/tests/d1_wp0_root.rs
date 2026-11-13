//! owner: D1-WP0 — 04 §7 M0: the shell's root view mounts on a default AppState without reaching a todo!()

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::root;

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    root(s, cx)
}

#[test]
fn root_mounts_the_page() {
    let h = Headless::new(AppState::default(), view, (1440.0, 900.0));
    assert_eq!(h.state().shell.location(), &Location::new(Route::Diff));
    assert!(h.find_key("page").is_some());
}
