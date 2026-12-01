//! owner: D7-WP5 — 70 §7.1, §7.19: Avatar and gh_markdown (Headless).

use rune::{Cx, El, col};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::pr::{avatar, gh_markdown};

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    col()
        .w(600.0)
        .child(avatar(s, "https://avatars.githubusercontent.com/u/1", 20.0).key("a1"))
        .child(avatar(s, "", 16.0).key("a2"))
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

thread_local!(static SHOT: std::cell::RefCell<Option<rune::Image>> = const { std::cell::RefCell::new(None) });

fn with_image(_: &AppState, _: &mut Cx<AppState>) -> El {
    use sloppy_app::ui::chat::markdown::{MarkdownOpts, markdown};
    let shot = SHOT.with(|s| s.borrow().clone());
    let opts = MarkdownOpts {
        streaming: false,
        highlight: false,
        selectable: true,
        images: Some(std::rc::Rc::new(move |_: &str| shot.clone())),
        base_size: Some(13.0),
        schemes: None,
        on_ref: None,
        diagrams: None,
    };
    col().w_full().child(col().key("md").child(markdown(
        "before\n\n![shot](<https://github.com/x.png>)\n\nthe end",
        opts,
    )))
}

/// An image narrower than the text left a blank under the description as tall as it would be at full width; a
/// wider one is still scaled down to the text's width at its own ratio.
#[test]
fn an_image_takes_its_own_height_and_no_more() {
    sloppy_core::init_for_tests();
    let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
    for ((w, h), drawn) in [((200u32, 100u32), [200.0, 100.0]), ((1600, 800), [800.0, 400.0])] {
        let img = cache.rgba(w, h, vec![0u8; (w * h * 4) as usize]);
        img.wait().unwrap();
        SHOT.with(|s| *s.borrow_mut() = Some(img));
        let mut hl = Headless::new(AppState::default(), with_image, (800.0, 2000.0));
        hl.frame();
        hl.frame();
        let rect = |v: serde_json::Value| [2, 3, 1].map(|i| v["rect"][i].as_f64().unwrap());
        let tree = hl.tree().to_string();
        let at = tree.find(r#""role":"image","rect":["#).expect("the image is drawn");
        let nums: Vec<f64> = tree[at + 23..]
            .split(']')
            .next()
            .unwrap()
            .split(',')
            .map(|n| n.parse().unwrap())
            .collect();
        assert_eq!(nums[2..], drawn, "{w}x{h} is drawn at its ratio");
        let [_, md_h, md_y] = rect(hl.find_key("md").unwrap());
        let [_, end_h, end_y] = rect(hl.find_text("the end").unwrap());
        assert!(
            (md_y + md_h - (end_y + end_h)).abs() < 1.0,
            "{w}x{h}: nothing under the last line"
        );
    }
}
