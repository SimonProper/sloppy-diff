use rune::Mods;

use super::*;

fn ev(key: Key, shift: bool) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    }
}

#[test]
fn limit_clamps_and_rounds() {
    assert_eq!(limit(10.0, 72.0, Some(404.0)), 72.0);
    assert_eq!(limit(1000.0, 72.0, Some(404.0)), 404.0);
    assert_eq!(limit(150.4, 72.0, None), 150.0);
    assert_eq!(limit(f32::INFINITY, 72.0, None), f32::INFINITY);
    // min wins over a max below it
    assert_eq!(limit(150.0, 360.0, Some(200.0)), 360.0);
}

#[test]
fn keys_step_and_reset() {
    let lim = |px: f32| limit(px, 100.0, Some(500.0));
    assert_eq!(
        key_size(&ev(Key::Right, false), 200.0, true, false, lim),
        Some(Some(216.0))
    );
    assert_eq!(
        key_size(&ev(Key::Left, true), 200.0, true, false, lim),
        Some(Some(136.0))
    );
    // reverse swaps less and more
    assert_eq!(
        key_size(&ev(Key::Left, false), 200.0, true, true, lim),
        Some(Some(216.0))
    );
    assert_eq!(
        key_size(&ev(Key::Down, false), 200.0, false, false, lim),
        Some(Some(216.0))
    );
    assert_eq!(key_size(&ev(Key::Right, false), 200.0, false, false, lim), None);
    assert_eq!(
        key_size(&ev(Key::Home, false), 200.0, true, false, lim),
        Some(Some(100.0))
    );
    assert_eq!(
        key_size(&ev(Key::End, false), 200.0, true, false, lim),
        Some(Some(500.0))
    );
    assert_eq!(key_size(&ev(Key::Escape, false), 200.0, true, false, lim), Some(None));
    assert_eq!(key_size(&ev(Key::Enter, false), 200.0, true, false, lim), Some(None));
    assert_eq!(
        key_size(&ev(Key::Text("a".into()), false), 200.0, true, false, lim),
        None
    );
}

#[test]
fn horizontal_handle_bounds_resets_and_tracks_dragging() {
    use crate::testing::Headless;
    use rune::{Cx, col, text};

    fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
        let mut p = ResizeProps::new(
            "height-panel",
            "Resize the commit and file lists",
            s.page.commits_height,
            |s| &mut s.page.commits_height,
        );
        // D1-R120: the caller bounds the handle by its parent, less `reserve`
        p.max = rune::memo::layout_size("height-parent").map(|r| r[1] - p.reserve);
        p.dragging = s.page.ready;
        p.bind_dragging = Some(|s| &mut s.page.ready);
        col()
            .key("height-parent")
            .w_full()
            .h_full()
            .child(
                text("commits")
                    .key("height-panel")
                    .w_full()
                    .h(s.page.commits_height.unwrap_or(200.0)),
            )
            .child(resize_handle("d1-wp6-height", p))
    }
    store().remove("d1-wp6-height");
    let mut h = Headless::new(AppState::default(), view, (600.0, 500.0));
    h.click("resize/d1-wp6-height");
    assert_eq!(
        h.state().page.commits_height,
        None,
        "plain clicks preserve natural size"
    );
    h.key("down");
    assert_eq!(h.state().page.commits_height, Some(216.0));
    h.key("shift+up");
    assert_eq!(h.state().page.commits_height, Some(152.0));
    h.key("end");
    assert_eq!(h.state().page.commits_height, Some(404.0), "parent minus reserve");
    h.key("home");
    assert_eq!(h.state().page.commits_height, Some(72.0));
    h.key("enter");
    assert_eq!(h.state().page.commits_height, None);
    assert_eq!(stored_size("d1-wp6-height"), None);
    h.rt.settle_all();
    h.frame();
    h.rt.frame(1.0); // start a new pointer gesture, beyond the double-click interval
    let (x, y) = h.rt.find("resize/d1-wp6-height").unwrap();
    h.rt.pointer_down(x, y);
    h.frame();
    assert!(h.state().page.ready);
    h.rt.pointer_move(x, y + 50.0);
    h.frame();
    assert_eq!(h.state().page.commits_height, Some(250.0));
    assert_eq!(stored_size("d1-wp6-height"), None);
    h.rt.pointer_up(x, y + 50.0);
    h.frame();
    assert!(!h.state().page.ready);
    assert_eq!(stored_size("d1-wp6-height"), Some(250.0));
    // Reset on a second press, without turning its release back into a resize.
    h.rt.settle_all();
    h.frame();
    h.click("resize/d1-wp6-height");
    h.click("resize/d1-wp6-height");
    assert_eq!(h.state().page.commits_height, None);
    assert_eq!(stored_size("d1-wp6-height"), None);
}
