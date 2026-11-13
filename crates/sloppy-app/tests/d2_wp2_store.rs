//! owner: D2-WP2 — 20 §9.2 (theme.svelte.test.ts + added cases), D2-R19–R22

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rune::{Cx, El, text};
use sloppy_app::testing::Headless;
use sloppy_app::ui::visual::store::join_vars;
use sloppy_app::ui::visual::*;
use sloppy_core::prefs::{Prefs, keys};

/// A fresh Prefs in its own temp dir (writes flush there).
fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("d2_wp2_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

#[test]
fn a_custom_theme_is_a_copy_picked_on_its_side_and_given_up_when_deleted() {
    let prefs = temp_prefs("golden");
    let mut theme = ThemeStore::with_prefs(prefs);
    theme.set_mode(ThemeMode::Light);
    prefs.set_str(&keys::theme_css("vesper"), "--fg: #fff;");
    prefs.set_str(&keys::theme_rules("vesper"), "::selection { color: red }");

    let id = theme.create("vesper", false);
    assert!(id.starts_with("custom-") && id.len() == 15, "{id}");
    assert_eq!(theme.side_of(&id), ThemeSide::Dark);
    let vars = theme.find(&id).unwrap().vars.unwrap();
    assert!(vars.contains("--canvas: #101010"), "{vars}");
    assert!(vars.ends_with("--fg: #fff;"), "{vars}");
    assert!(prefs.get_str(&keys::theme_css(&id)).is_none());
    assert_eq!(
        prefs.get_str(&keys::theme_rules(&id)).as_deref(),
        Some("::selection { color: red }")
    );

    theme.pick(&id, false);
    assert_eq!(theme.mode(), ThemeMode::Dark);
    assert_eq!(theme.shown(false), id);
    assert_eq!(theme.picked_for(ThemeSide::Light), "light");
    assert_eq!(prefs.get_str(keys::THEME_DARK).as_deref(), Some(id.as_str()));

    theme.remove(&id);
    assert_eq!(theme.shown(false), "dark");
    assert!(prefs.get_str(&keys::theme_rules(&id)).is_none());
    assert!(prefs.get_str(keys::THEME_DARK).is_none());
}

#[test]
fn picking_the_default_while_light_clears_the_key() {
    let prefs = temp_prefs("pick_light");
    let mut theme = ThemeStore::with_prefs(prefs);
    theme.set_mode(ThemeMode::Light);
    theme.pick("solarized-light", false);
    assert_eq!(prefs.get_str(keys::THEME_LIGHT).as_deref(), Some("solarized-light"));
    let v = theme.version();
    theme.pick("light", false);
    assert!(prefs.get_str(keys::THEME_LIGHT).is_none());
    assert_eq!(theme.mode(), ThemeMode::Light);
    assert!(theme.version() > v);
}

#[test]
fn picking_a_dark_theme_while_system_dark_keeps_system() {
    let prefs = temp_prefs("pick_system");
    let mut theme = ThemeStore::with_prefs(prefs);
    assert_eq!(theme.mode(), ThemeMode::System);
    theme.pick("nord", true);
    assert_eq!(theme.mode(), ThemeMode::System);
    assert!(prefs.get_str(keys::THEME).is_none());
    assert_eq!(theme.shown(true), "nord");
    assert_eq!(theme.shown(false), "light");
}

#[test]
fn load_reads_every_key() {
    let prefs = temp_prefs("load");
    prefs.set_str(keys::THEME, "blue");
    prefs.set_str(keys::THEME_DARK, "vesper");
    prefs.set_str(keys::THEME_LIGHT, "nord"); // a dark one picked for light: ignored
    let theme = ThemeStore::load(prefs);
    assert_eq!(theme.mode(), ThemeMode::Light, "an unknown mode loads as Light");
    assert!(!theme.is_dark(true));
    assert_eq!(theme.picked_for(ThemeSide::Dark), "vesper");
    assert_eq!(theme.picked_for(ThemeSide::Light), "light");

    prefs.set_str(keys::THEME, "dark");
    prefs.set_str(keys::THEMES, "not json");
    let theme = ThemeStore::load(prefs);
    assert_eq!(theme.mode(), ThemeMode::Dark);
    assert_eq!(theme.all().len(), 16, "a bad custom list loads as []");
    prefs.remove(keys::THEME);
    assert_eq!(ThemeStore::load(prefs).mode(), ThemeMode::System);
}

#[test]
fn join_vars_drops_empty_parts() {
    assert_eq!(
        join_vars(&[Some("a: 1"), None, Some("  "), Some("b: 2;")]),
        "a: 1; b: 2;"
    );
}

#[test]
fn a_copy_of_light_freezes_the_copied_values() {
    let mut theme = ThemeStore::with_prefs(temp_prefs("copy_light"));
    let id = theme.create("light", false);
    let t = theme.find(&id).unwrap();
    assert_eq!(t.label, "Sloppy Light copy");
    assert_eq!(t.from, "light");
    let want = "--canvas: #fafafa; --surface: #ffffff; --subtle: #f4f4f4; --line: #e6e6e6; --fg: #0a0a0a; \
                --muted: #6e6e6e; --faint: #a6a6a6; --add: #1a7f37; --del: #cf222e; --mod: #9a6700; \
                --move: #8250df; --radius: 0.625rem; --float: 0 8px 30px -12px rgb(0 0 0 / 0.25); --twp-boolean: #0550ae";
    let vars = t.vars.unwrap();
    assert!(vars.starts_with(want), "{vars}");
    assert_eq!(theme.side_of(&id), ThemeSide::Light);
}

#[test]
fn all_sides_find_and_built_ins() {
    let mut theme = ThemeStore::with_prefs(temp_prefs("sides"));
    let all = theme.all();
    assert_eq!(all.len(), 16);
    assert_eq!(
        (all[0].id.as_str(), all[0].label.as_str(), all[0].from.as_str()),
        ("light", "Sloppy Light", "light")
    );
    assert_eq!(all[1].id, "dark");
    let a = theme.create("vesper", false);
    let b = theme.create("light", false);
    let [(l, ll, light), (d, dl, dark)] = theme.sides();
    assert_eq!((l, ll, d, dl), (ThemeSide::Light, "Light", ThemeSide::Dark, "Dark"));
    assert_eq!(light[0].id, "light");
    assert_eq!(dark[0].id, "dark");
    assert_eq!(light.last().unwrap().id, b);
    assert_eq!(dark.last().unwrap().id, a);
    assert_eq!(light.len() + dark.len(), 18);
    assert!(theme.is_built_in("vesper") && !theme.is_built_in(&a) && !theme.is_built_in("nope"));
    assert_eq!(theme.side_of("nope"), ThemeSide::Light);
    assert!(theme.find("nope").is_none());
}

#[test]
fn rename_and_tweaks_and_rules() {
    let prefs = temp_prefs("crud");
    let mut theme = ThemeStore::with_prefs(prefs);
    let id = theme.create("nord", false);
    let v = theme.version();
    theme.rename(&id, "");
    assert_eq!(theme.find(&id).unwrap().label, "");
    assert_eq!(theme.version(), v, "rename doesn't re-resolve");
    let stored: Vec<CustomTheme> = prefs.get(keys::THEMES).unwrap();
    assert_eq!(stored[0].label, "");
    theme.rename("vesper", "x");
    assert_eq!(theme.find("vesper").unwrap().label, "Vesper");

    theme.set_tweaks(&id, Some("--canvas: #123456;".into()));
    assert_eq!(theme.tweaks(&id).as_deref(), Some("--canvas: #123456;"));
    assert!(theme.version() > v);
    theme.set_rules(&id, Some("::selection { color: red }".into()));
    assert_eq!(theme.rules(&id).as_deref(), Some("::selection { color: red }"));
    theme.remove(&id);
    assert!(theme.tweaks(&id).is_none() && theme.rules(&id).is_none());
    assert!(prefs.get_str(&keys::theme_css(&id)).is_none());
}

#[test]
fn resolve_draws_the_shown_theme_with_its_tweaks_and_caches() {
    let mut theme = ThemeStore::with_prefs(temp_prefs("resolve"));
    let light = theme.resolve(false);
    assert_eq!(light.id, "light");
    assert!(std::rc::Rc::ptr_eq(&light, &theme.resolve(false)), "cached");
    assert_eq!(theme.resolve(true).id, "dark");

    theme.pick("vesper", false);
    let t = theme.resolve(false);
    assert_eq!((t.id.as_str(), t.from.as_str(), t.dark), ("vesper", "vesper", true));
    assert_eq!(t.canvas, css::color("#101010").unwrap());

    let id = theme.create("vesper", false);
    theme.pick(&id, false);
    theme.set_tweaks(&id, Some("--canvas: #123456;".into()));
    theme.set_rules(&id, Some("::selection { background: #ff0000 }".into()));
    let t = theme.resolve(false);
    assert_eq!((t.id.as_str(), t.from.as_str()), (id.as_str(), "vesper"));
    assert_eq!(t.canvas, css::color("#123456").unwrap());
    assert_eq!(t.selection, css::color("#ff0000").unwrap());
}

#[test]
fn preview_wins_over_mode_pick_and_the_os() {
    let mut theme = ThemeStore::with_prefs(temp_prefs("preview"));
    theme.set_mode(ThemeMode::System);
    theme.set_preview(Some("solarized-light".into()));
    assert_eq!(theme.resolve(true).id, "solarized-light");
    assert_eq!(theme.resolve(false).id, "solarized-light");
    theme.set_preview(None);
    assert_eq!(theme.resolve(true).id, "dark");
}

#[test]
fn one_store_per_prefs_and_changes_reach_every_window() {
    let prefs = temp_prefs("sync");
    let mut a = ThemeStore::with_prefs(prefs);
    let b = ThemeStore::with_prefs(prefs);
    let woken = Arc::new(AtomicUsize::new(0));
    let w = woken.clone();
    b.on_change(move || {
        w.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(b.resolve(false).id, "light");
    a.pick("solarized-light", false);
    assert_eq!(woken.load(Ordering::SeqCst), 1);
    assert_eq!(b.version(), a.version());
    assert_eq!(
        b.resolve(false).id,
        "solarized-light",
        "b's cache follows the shared version"
    );
    a.set_mode(ThemeMode::Dark);
    assert_eq!(woken.load(Ordering::SeqCst), 2);
    assert_eq!(b.mode(), ThemeMode::Dark);
}

#[test]
fn default_store_keeps_its_keys_in_memory() {
    let mut theme = ThemeStore::default();
    let id = theme.create("nord", false);
    theme.set_tweaks(&id, Some("--fg: #fff;".into()));
    assert_eq!(theme.tweaks(&id).as_deref(), Some("--fg: #fff;"));
    theme.pick(&id, false);
    assert_eq!(theme.shown(false), id);
}

#[derive(Default)]
struct S {
    theme: ThemeStore,
}

fn view(s: &S, cx: &mut Cx<S>) -> El {
    begin_frame(&s.theme, cx);
    text(format!("{} {}", t().id, t().canvas == css::color("#101010").unwrap())).key("root")
}

#[test]
fn begin_frame_installs_the_resolved_theme() {
    let mut s = S::default();
    s.theme.set_mode(ThemeMode::Light); // headless reports system_dark = true
    let mut h = Headless::new(s, view, (400.0, 300.0));
    h.frame();
    assert!(h.find_text("light false").is_some(), "{}", h.tree());
    h.updates().update(|s: &mut S, tx| {
        s.theme.pick("vesper", false);
        tx.instant();
    });
    h.frame();
    assert!(h.find_text("vesper true").is_some());
    assert_eq!(t().id, "vesper");
}
