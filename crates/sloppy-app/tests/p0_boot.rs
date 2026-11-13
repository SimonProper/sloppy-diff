//! owner: P0 — 04 §2.10: the skeleton's root view mounts headlessly (`--tree` needs a Metal device; this doesn't)

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::stub::placeholder;

fn view(_: &AppState, _: &mut Cx<AppState>) -> El {
    placeholder("App")
}

#[test]
fn placeholder_app_mounts() {
    let h = Headless::new(AppState::default(), view, (1440.0, 900.0));
    let stub = h.find_key("stub/App").expect("the placeholder is in the tree");
    assert_eq!(stub["label"], "App");
    assert!(h.find_text("App").is_some());
    assert_eq!(h.tree()["viewport"], serde_json::json!([1440.0, 900.0]));
}
