//! owner: C-WP8 — 02 §12 `Location`, `DiffRequest::from_location`

use std::path::PathBuf;

use sloppy_app::nav::{DiffRequest, Location, Route};
use sloppy_core::env::{override_var, test_lock};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{ChangeMode, DiffMode};

fn loc(params: &[(&str, &str)]) -> Location {
    let mut l = Location::new(Route::Diff);
    for (k, v) in params {
        l.set(k, v);
    }
    l
}

/// A Prefs read from a file holding `json` (no write, so no flush thread).
fn prefs_with(name: &str, json: &str) -> Prefs {
    let dir = std::env::temp_dir().join(format!("c_wp8_nav_{}_{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("prefs.json");
    std::fs::write(&path, json).unwrap();
    Prefs::open(path)
}

fn empty_prefs() -> Prefs {
    Prefs::open(PathBuf::from("/nonexistent/c_wp8/prefs.json"))
}

#[test]
fn parse_href_decodes_and_keeps_empty_values() {
    let l = Location::parse_href("/?repo=%2Fa+b&pr=").unwrap();
    assert_eq!(l.route, Route::Diff);
    assert_eq!(l.get("repo"), Some("/a b"));
    assert!(l.has("pr"));
    assert_eq!(l.get("pr"), Some(""));
    assert_eq!(l.param("pr"), "");
    assert_eq!(l.get("nope"), None);
    assert_eq!(l.param("nope"), "");
}

#[test]
fn set_after_deletes_appends() {
    let mut l = Location::parse_href("/?branch=a&commits=b").unwrap();
    l.delete("branch");
    l.delete("commits");
    l.set("commit", "x");
    assert_eq!(l.to_href(), "/?commit=x");
}

#[test]
fn set_replaces_first_in_place_and_removes_the_rest() {
    let mut l = Location::parse_href("/?a=1&b=2&a=3&c=4").unwrap();
    l.set("a", "9");
    assert_eq!(l.to_href(), "/?a=9&b=2&c=4");
    l.delete("b");
    assert_eq!(l.to_href(), "/?a=9&c=4");
}

#[test]
fn to_href_without_params_is_slash() {
    assert_eq!(Location::new(Route::Diff).to_href(), "/");
    assert_eq!(Location::new(Route::Theme).to_href(), "/theme");
    assert_eq!(Location::new(Route::Agents).to_href(), "/agents");
}

#[test]
fn to_href_agents_encodes_like_url_search_params() {
    let mut l = Location::new(Route::Agents);
    l.set("repo", "/r");
    l.set("new", "");
    assert_eq!(l.to_href(), "/agents?repo=%2Fr&new=");
    let mut l = Location::new(Route::Diff);
    l.set("q", "a b*-._~é&=");
    assert_eq!(l.to_href(), "/?q=a+b*-._%7E%C3%A9%26%3D");
}

#[test]
fn parse_href_round_trips_and_rejects_unknown_paths() {
    for href in [
        "/",
        "/theme",
        "/agents",
        "/agents?repo=%2Fr&new=",
        "/?repo=%2Fa+b&pr=&view=guide",
    ] {
        assert_eq!(Location::parse_href(href).unwrap().to_href(), href);
    }
    assert_eq!(Location::parse_href("/agents?new").unwrap().get("new"), Some(""));
    assert_eq!(Location::parse_href("/?").unwrap(), Location::new(Route::Diff));
    assert_eq!(Location::parse_href("/nope"), None);
    assert_eq!(Location::parse_href("?repo=x"), None);
}

#[test]
fn from_location_mode() {
    let prefs = empty_prefs();
    let cases: &[(&[(&str, &str)], DiffMode)] = &[
        (&[], DiffMode::Worktree),
        (&[("pr", "")], DiffMode::Pr),
        (&[("branch", "x"), ("pr", "1")], DiffMode::Pr),
        (&[("branch", "x"), ("commit", "y")], DiffMode::Branch),
        (&[("commit", "y"), ("to", "z")], DiffMode::Commit),
        (&[("to", "z")], DiffMode::Range),
        (&[("from", "a")], DiffMode::Worktree),
    ];
    for (params, mode) in cases {
        let req = DiffRequest::from_location(&loc(params), &prefs, false);
        assert_eq!(req.mode, *mode, "{params:?}");
    }
}

#[test]
fn from_location_change_mode() {
    let empty = empty_prefs();
    let mode =
        |params: &[(&str, &str)], prefs: &Prefs| DiffRequest::from_location(&loc(params), prefs, false).change_mode;
    assert_eq!(mode(&[("changes", "lines")], &empty), ChangeMode::Lines);
    assert_eq!(mode(&[("changes", "bogus")], &empty), ChangeMode::Tokens);
    assert_eq!(mode(&[], &empty), ChangeMode::Tokens);
    let lines = prefs_with("lines", r#"{"changes":"lines"}"#);
    assert_eq!(mode(&[], &lines), ChangeMode::Lines);
    // an empty param falls through to the pref (JS `||`)
    assert_eq!(mode(&[("changes", "")], &lines), ChangeMode::Lines);
    assert_eq!(mode(&[("changes", "tokens")], &lines), ChangeMode::Tokens);
}

#[test]
fn from_location_inputs_and_repo() {
    let _lock = test_lock();
    let prefs = empty_prefs();
    let req = DiffRequest::from_location(&loc(&[("repo", "/r"), ("from", "a"), ("on", "main")]), &prefs, true);
    assert_eq!(req.repo, "/r");
    assert_eq!(req.inputs.from, "a");
    assert_eq!(req.inputs.on, "main");
    assert_eq!(req.inputs.to, "");
    assert!(req.force);

    let _env = override_var("REPO", Some("/env"));
    assert_eq!(DiffRequest::from_location(&loc(&[]), &prefs, false).repo, "/env");
    assert_eq!(
        DiffRequest::from_location(&loc(&[("repo", "")]), &prefs, false).repo,
        "/env"
    );
    drop(_env);
    let _env = override_var("REPO", None);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(
        DiffRequest::from_location(&loc(&[]), &prefs, false).repo,
        cwd.to_string_lossy()
    );
}

#[test]
fn requests_differing_only_in_force_are_equal() {
    let prefs = empty_prefs();
    let l = loc(&[("repo", "/r"), ("to", "z")]);
    let a = DiffRequest::from_location(&l, &prefs, true);
    let b = DiffRequest::from_location(&l, &prefs, false);
    assert_eq!(a, b);
    // view and ask are not load inputs
    let mut l2 = l.clone();
    l2.set("view", "map");
    l2.set("ask", "t1");
    assert_eq!(a, DiffRequest::from_location(&l2, &prefs, false));
    l2.set("changes", "lines");
    assert_ne!(a, DiffRequest::from_location(&l2, &prefs, false));
}
