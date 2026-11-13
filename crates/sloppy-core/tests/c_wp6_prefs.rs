//! C-WP6 goldens: 02 §12 `Prefs`, plus C-R13 flush behaviour.

use std::path::PathBuf;

use sloppy_core::prefs::{Prefs, keys};
use sloppy_core::types::diff::Layout;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sloppy-c-wp6-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("sloppy-diff").join("prefs.json")
}

#[test]
fn bogus_value_reads_as_none() {
    let path = temp("bogus");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"layout": "bogus", "width": "full"}"#).unwrap();
    let p = Prefs::open(path);
    assert_eq!(p.get::<Layout>(keys::LAYOUT), None);
    assert_eq!(p.get_or(keys::LAYOUT, Layout::Split), Layout::Split);
    assert_eq!(p.get_str(keys::WIDTH).as_deref(), Some("full"));
    assert_eq!(p.get_str(keys::LAYOUT).as_deref(), Some("bogus"));
}

#[test]
fn set_then_remove_reads_none() {
    let p = Prefs::open(temp("remove"));
    p.set(keys::LAYOUT, &Layout::Unified);
    assert_eq!(p.get::<Layout>(keys::LAYOUT), Some(Layout::Unified));
    p.remove(keys::LAYOUT);
    assert_eq!(p.get::<Layout>(keys::LAYOUT), None);
}

#[test]
fn keys_with_prefix_returns_exactly_the_tweaks() {
    let p = Prefs::open(temp("prefix"));
    p.set_str(&keys::theme_css("a"), "--bg: red");
    p.set_str(&keys::theme_css("b"), "--bg: blue");
    p.set_str(&keys::theme_rules("a"), "x");
    p.set_str(keys::THEME, "dark");
    p.set(keys::THEMES, &Vec::<String>::new());
    let mut got = p.keys_with_prefix(keys::THEME_CSS_PREFIX);
    got.sort();
    assert_eq!(got, vec!["sloppy-diff:theme-css:a", "sloppy-diff:theme-css:b"]);
}

#[test]
fn corrupt_file_is_renamed_and_store_starts_empty() {
    for (name, body) in [("corrupt", "{not json"), ("array", "[1, 2]")] {
        let path = temp(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        let p = Prefs::open(path.clone());
        assert_eq!(p.get_str(keys::THEME), None);
        assert!(p.keys_with_prefix("").is_empty());
        assert!(!path.exists());
        assert_eq!(
            std::fs::read_to_string(path.with_file_name("prefs.json.corrupt")).unwrap(),
            body
        );
    }
}

#[test]
fn missing_file_starts_empty_and_flush_without_changes_writes_nothing() {
    let path = temp("missing");
    let p = Prefs::open(path.clone());
    assert!(p.keys_with_prefix("").is_empty());
    p.flush();
    assert!(!path.exists());
}

#[test]
fn set_flush_reopen_returns_the_value() {
    let path = temp("reopen");
    let p = Prefs::open(path.clone());
    p.set(keys::VIM, &true);
    p.set(keys::LAYOUT, &Layout::Unified);
    p.set(&keys::reviewed("r:a..b:t"), &vec!["h1", "h2"]);
    p.set(keys::SIDEBAR_WIDTH, &240.5);
    p.flush();
    let q = Prefs::open(path.clone());
    assert_eq!(q.get::<bool>(keys::VIM), Some(true));
    assert_eq!(q.get::<Layout>(keys::LAYOUT), Some(Layout::Unified));
    assert_eq!(
        q.get::<Vec<String>>(&keys::reviewed("r:a..b:t")),
        Some(vec!["h1".into(), "h2".into()])
    );
    assert_eq!(q.get::<f64>(keys::SIDEBAR_WIDTH), Some(240.5));
    // tab-indented, sorted keys, no trailing newline; no temp file left behind
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\n\t\"layout\": \"unified\",\n\t\"sidebar-width\": 240.5,\n\t\"sloppy-diff:reviewed:r:a..b:t\": [\n\t\t\"h1\",\n\t\t\"h2\"\n\t],\n\t\"vim\": true\n}"
    );
    assert!(!path.with_file_name("prefs.json.tmp").exists());
}

#[test]
fn writes_flush_in_the_background() {
    let path = temp("background");
    let p = Prefs::open(path.clone());
    p.set_str(keys::THEME, "dark");
    assert_eq!(p.get_str(keys::THEME).as_deref(), Some("dark"));
    for _ in 0..40 {
        if path.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(Prefs::open(path).get_str(keys::THEME).as_deref(), Some("dark"));
}
