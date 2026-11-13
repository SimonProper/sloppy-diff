//! owner: orb-theme — 20 §7.7 ThemeToggle and the light /theme page: picking a theme changes
//! `t()` and persists.

use std::rc::Rc;

use rune::{Cx, El, Tx, col};
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::DiffViewState;
use sloppy_app::ui::visual::*;
use sloppy_core::prefs::{Prefs, keys};

fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("orb_theme_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

#[derive(Default)]
struct S {
    theme: ThemeStore,
    sample: DiffViewState,
    customized: bool,
}

fn toggle_view(s: &S, cx: &mut Cx<S>) -> El {
    begin_frame(&s.theme, cx);
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(theme_toggle(
            s,
            cx,
            (|s: &S| &s.theme, |s: &mut S| &mut s.theme),
            Rc::new(|s: &mut S, _: &mut Tx| s.customized = true),
        ))
        .children(PopoverStack::layer())
}

fn page_view(s: &S, cx: &mut Cx<S>) -> El {
    begin_frame(&s.theme, cx);
    col().key("root").w_full().h_full().child(theme_editor(
        s,
        cx,
        (|s: &S| &s.theme, |s: &mut S| &mut s.theme),
        (|s: &S| &s.sample, |s: &mut S| &mut s.sample),
        Rc::new(|_: &mut S, _: &mut Tx| {}),
    ))
}

#[test]
fn the_toggle_picks_a_theme_and_it_persists() {
    let prefs = temp_prefs("toggle");
    let s = S {
        theme: ThemeStore::with_prefs(prefs),
        ..S::default()
    };
    let mut h = Headless::new(s, toggle_view, (800.0, 1200.0));
    h.frame();
    let before = t().canvas;
    h.click("theme-toggle/trigger");
    h.frame();
    assert!(h.find_key("theme-toggle/mode-light").is_some(), "the popover opened");
    h.click("theme-toggle/themes/trigger");
    h.frame();
    assert!(
        h.find_key("theme-toggle/theme/vesper").is_some(),
        "the theme list opened"
    );
    h.click("theme-toggle/theme/vesper");
    h.frame();
    assert_eq!(t().id, "vesper");
    assert_ne!(t().canvas, before, "the colours changed");
    assert!(
        !h.state().theme.toggle.open && !h.state().theme.toggle.themes_open,
        "both close"
    );
    assert!(h.find_key("theme-toggle/theme/vesper").is_none());
    assert_eq!(
        prefs.get::<String>(keys::THEME_DARK).as_deref(),
        Some("vesper"),
        "persisted"
    );
    assert_eq!(
        ThemeStore::load(prefs).shown(true),
        "vesper",
        "a new window reads it back"
    );

    // a mode item: set_mode, the popover closes
    h.click("theme-toggle/trigger");
    h.frame();
    h.click("theme-toggle/mode-light");
    h.frame();
    assert_eq!(h.state().theme.mode(), ThemeMode::Light);
    assert_ne!(t().id, "vesper");
    h.click("theme-toggle/trigger");
    h.frame();
    h.click("theme-toggle/customize");
    assert!(h.state().customized);
}

#[test]
fn the_theme_page_lists_picks_and_shows_the_sample() {
    let prefs = temp_prefs("page");
    let s = S {
        theme: ThemeStore::with_prefs(prefs),
        ..S::default()
    };
    let mut h = Headless::new(s, page_view, (1440.0, 900.0));
    h.frame();
    let built_ins = h.state().theme.all().len();
    assert!(built_ins >= 16, "every built-in is listed: {built_ins}");
    for c in h.state().theme.all() {
        assert!(h.find_key(&format!("theme-page/theme/{}", c.id)).is_some(), "{}", c.id);
    }
    assert!(h.find_key("theme-page/sample").is_some());
    let light = h.state().theme.sides()[0].2[1].id.clone();
    h.click(&format!("theme-page/theme/{light}"));
    h.frame();
    assert_eq!(t().id, light);
    assert_eq!(prefs.get::<String>(keys::THEME_LIGHT).as_deref(), Some(light.as_str()));
}
