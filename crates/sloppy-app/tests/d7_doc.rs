//! owner: D7-WP5 — 70 §7.1, §7.19: Avatar and gh_markdown (Headless).

use rune::{Cx, El, col};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::pr::{avatar, gh_markdown};

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    col()
        .w(600.0)
        .child(avatar(s, cx, "https://avatars.githubusercontent.com/u/1", 20.0).key("a1"))
        .child(avatar(s, cx, "", 16.0).key("a2"))
        .child(gh_markdown(
            s,
            cx,
            "Hello **there**\n\n```rust\nfn main() {}\n```\n\n- [x] done",
            12.5,
        ))
}

#[test]
fn avatars_are_blank_circles_until_loaded_and_markdown_renders() {
    sloppy_core::init_for_tests();
    // no `Images` (as before `setup`): nothing is fetched, the circle stays blank
    let h = Headless::new(AppState::default(), view, (800.0, 600.0));
    let a1 = h.find_key("a1").unwrap();
    assert_eq!(
        (a1["rect"][2].as_f64(), a1["rect"][3].as_f64()),
        (Some(20.0), Some(20.0))
    );
    assert_eq!(h.find_key("a2").unwrap()["rect"][2].as_f64(), Some(16.0));
    let tree = h.tree().to_string();
    for t in ["Hello", "there", "fn main() {}", "done"] {
        assert!(tree.contains(t), "{t}");
    }
}
