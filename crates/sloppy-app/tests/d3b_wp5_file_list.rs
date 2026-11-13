//! owner: D3b-WP5 — 31 R62–R66: FileList tree/flat views, filter, folds, current row, pick (Headless).

use std::rc::Rc;

use rune::{Cx, El};
use serde_json::Value;
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::{FileListState, ListView, file_list};
use sloppy_core::prefs::{Prefs, keys};
use sloppy_core::types::{DiffFile, FileStatus};

struct S {
    fl: FileListState,
    files: Vec<DiffFile>,
    current: Option<String>,
    picked: Vec<String>,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    file_list(
        s,
        &s.files,
        s.current.as_deref(),
        (|s: &S| &s.fl, |s: &mut S| &mut s.fl),
        Rc::new(|s: &mut S, id: &str| s.picked.push(id.to_owned())),
    )
}

fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("d3b-wp5-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

fn file(i: usize, status: FileStatus, old: &str, new: &str, adds: u32, dels: u32) -> DiffFile {
    DiffFile {
        id: format!("file-{i}"),
        old_path: old.into(),
        new_path: new.into(),
        status,
        binary: false,
        hunks: vec![],
        additions: adds,
        deletions: dels,
        language: None,
        changes: None,
    }
}

fn fixture() -> Vec<DiffFile> {
    use FileStatus::*;
    vec![
        file(0, Modified, "src/lib/a.ts", "src/lib/a.ts", 3, 1),
        file(1, Added, "/dev/null", "src/lib/b.ts", 10, 0),
        file(2, Modified, "src/main.rs", "src/main.rs", 2, 2),
        file(3, Modified, "README.md", "README.md", 1, 0),
        file(4, Deleted, "old/gone.txt", "/dev/null", 0, 7),
        file(5, Renamed, "legacy/name.ts", "src/name.ts", 0, 0),
    ]
}

fn headless(name: &str, files: Vec<DiffFile>, current: Option<&str>) -> (Headless<S>, &'static Prefs) {
    let prefs = temp_prefs(name);
    let s = S {
        fl: FileListState::with_prefs(prefs),
        files,
        current: current.map(str::to_owned),
        picked: vec![],
    };
    (Headless::new(s, view, (300.0, 640.0)), prefs)
}

fn rect(h: &Headless<S>, key: &str) -> [f64; 4] {
    let e = h.find_key(key).unwrap_or_else(|| panic!("no element keyed {key}"));
    let r: Vec<f64> = e["rect"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    [r[0], r[1], r[2], r[3]]
}

fn has(h: &Headless<S>, key: &str) -> bool {
    h.find_key(key).is_some()
}

fn text_of(h: &Headless<S>, key: &str) -> String {
    h.find_key(key).unwrap()["text"].as_str().unwrap_or_default().to_owned()
}

/// Presses the centre of the first element whose text or label is `name` (segmented options).
fn click_named(h: &mut Headless<S>, name: &str) {
    let tree = h.tree();
    let e: &Value = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["text"] == name || e["label"] == name)
        .unwrap_or_else(|| panic!("nothing named {name:?}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    rest(h);
}

fn search(h: &mut Headless<S>, q: &str) {
    h.click("file-list/search#field");
    h.type_text(q);
    rest(h);
}

/// Removed rows fade out for a few frames before they leave the tree.
fn rest(h: &mut Headless<S>) {
    for _ in 0..30 {
        h.frame();
    }
}

// ---- R62/R64: views

#[test]
fn tree_view_by_default() {
    let (h, _) = headless("tree", fixture(), None);
    assert_eq!(h.state().fl.view, ListView::Tree);
    assert!(h.find_text("FILES · 6").is_some(), "the total, uppercase");
    // folders first (old, src, then src/lib inside src), then files; README last at the root
    let y = |k: &str| rect(&h, k)[1];
    assert!(y("fl-dir:old") < y("fl:file-4"));
    assert!(y("fl:file-4") < y("fl-dir:src"));
    assert!(y("fl-dir:src") < y("fl-dir:src/lib"));
    assert!(y("fl-dir:src/lib") < y("fl:file-0"));
    assert!(y("fl:file-0") < y("fl:file-1"));
    assert!(y("fl:file-1") < y("fl:file-2"));
    assert!(y("fl:file-2") < y("fl:file-3"));
    // indentation: 8 + depth × 12
    assert!(rect(&h, "fl-dir:src/lib")[0] == rect(&h, "fl-dir:src")[0]);
    // tree file rows show the name only; folder rows show the summed counts
    assert!(text_of_row(&h, "a.ts").ends_with("a.ts"));
    assert!(h.find_text("+13 −1").is_some(), "src/lib totals");
    assert!(h.find_text("+15 −3").is_some(), "src totals");
}

fn text_of_row(h: &Headless<S>, name: &str) -> String {
    h.find_text(name).unwrap()["text"].as_str().unwrap().to_owned()
}

#[test]
fn list_view_from_the_pref() {
    let prefs = temp_prefs("list-pref");
    prefs.set_str(keys::FILE_LIST_VIEW, "list");
    let s = S {
        fl: FileListState::with_prefs(prefs),
        files: fixture(),
        current: None,
        picked: vec![],
    };
    let h = Headless::new(s, view, (300.0, 640.0));
    assert_eq!(h.state().fl.view, ListView::List);
    assert!(!has(&h, "fl-dir:src"), "no folders in the list view");
    // input order, name then dir with the trailing slash trimmed
    let y = |k: &str| rect(&h, k)[1];
    assert!(y("fl:file-0") < y("fl:file-1") && y("fl:file-3") < y("fl:file-4"));
    // the name and its dir are two texts, the dir cut from its start (ui-paths)
    let texts = |name: &str| {
        let els = h.rt.elements();
        let at = els.iter().find(|e| e.text.as_deref() == Some(name)).expect(name);
        let row = &at.path[..at.path.rfind('/').unwrap()];
        els.iter()
            .filter(|e| {
                e.path.starts_with(row) && e.text.is_some() && !e.text.as_deref().unwrap().starts_with(['+', '−'])
            })
            .map(|e| e.text.clone().unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(texts("a.ts"), "a.ts src/lib");
    assert_eq!(texts("README.md"), "README.md");
    // deleted files show their old path
    assert_eq!(texts("gone.txt"), "gone.txt old");
}

#[test]
fn anything_but_list_is_the_tree() {
    let prefs = temp_prefs("other-pref");
    prefs.set_str(keys::FILE_LIST_VIEW, "flat");
    assert_eq!(FileListState::with_prefs(prefs).view, ListView::Tree);
}

#[test]
fn choosing_a_view_writes_the_pref() {
    let (mut h, prefs) = headless("choose", fixture(), None);
    click_named(&mut h, "Flat list");
    assert_eq!(h.state().fl.view, ListView::List);
    assert_eq!(prefs.get_str(keys::FILE_LIST_VIEW).as_deref(), Some("list"));
    assert!(!has(&h, "fl-dir:src"));
    click_named(&mut h, "Folder tree");
    assert_eq!(h.state().fl.view, ListView::Tree);
    assert_eq!(prefs.get_str(keys::FILE_LIST_VIEW).as_deref(), Some("tree"));
    assert!(has(&h, "fl-dir:src"));
}

// ---- R64: folds

#[test]
fn a_click_folds_and_unfolds_a_folder() {
    let (mut h, _) = headless("fold", fixture(), None);
    h.click("fl-dir:src/lib");
    rest(&mut h);
    assert!(h.state().fl.folded.contains("src/lib"));
    assert!(!has(&h, "fl:file-0") && !has(&h, "fl:file-1"));
    assert!(has(&h, "fl:file-2"), "siblings stay");
    h.click("fl-dir:src/lib");
    rest(&mut h);
    assert!(h.state().fl.folded.is_empty());
    assert!(has(&h, "fl:file-0"));
}

// ---- R63: filter

#[test]
fn filtering_shows_the_matches_and_a_status() {
    let (mut h, _) = headless("filter", fixture(), None);
    assert!(!has(&h, "file-list/status"));
    search(&mut h, " LIB ");
    assert_eq!(h.state().fl.query, " LIB ");
    assert_eq!(text_of(&h, "file-list/status"), "Showing 2 of 6 files");
    assert!(has(&h, "fl:file-0") && has(&h, "fl:file-1"));
    assert!(!has(&h, "fl:file-2") && !has(&h, "fl:file-3"));
    assert!(h.find_text("FILES · 6").is_some(), "the header keeps the total");
}

#[test]
fn the_filter_matches_old_paths_too() {
    let (mut h, _) = headless("old-path", fixture(), None);
    search(&mut h, "legacy");
    assert_eq!(text_of(&h, "file-list/status"), "Showing 1 of 6 files");
    assert!(has(&h, "fl:file-5"));
}

#[test]
fn search_folds_are_separate_and_reset_by_typing() {
    let (mut h, _) = headless("search-folds", fixture(), None);
    h.click("fl-dir:old");
    search(&mut h, "s");
    assert!(has(&h, "fl:file-0"));
    h.click("fl-dir:src/lib");
    rest(&mut h);
    assert!(h.state().fl.search_folded.contains("src/lib"));
    assert_eq!(h.state().fl.folded.len(), 1, "the normal folds are untouched");
    assert!(!has(&h, "fl:file-0"));
    search(&mut h, "r");
    assert!(h.state().fl.search_folded.is_empty(), "typing clears the search folds");
}

#[test]
fn no_match_and_no_files() {
    let (mut h, _) = headless("no-match", fixture(), None);
    search(&mut h, "zzz");
    assert_eq!(text_of(&h, "file-list/empty"), "No files match “zzz”.");
    assert_eq!(text_of(&h, "file-list/status"), "Showing 0 of 6 files");

    let (h, _) = headless("no-files", vec![], None);
    assert_eq!(text_of(&h, "file-list/empty"), "No changed files.");
    assert!(h.find_text("FILES · 0").is_some());
}

#[test]
fn escape_in_the_field_clears_the_query() {
    let (mut h, _) = headless("escape", fixture(), None);
    search(&mut h, "lib");
    h.key("escape");
    rest(&mut h);
    assert_eq!(h.state().fl.query, "");
    assert!(!has(&h, "file-list/status"));
    assert!(has(&h, "fl:file-2"));
}

#[test]
fn the_clear_button_clears_and_refocuses() {
    let (mut h, _) = headless("clear", fixture(), None);
    assert!(!has(&h, "file-list/clear"), "only while there is a query");
    search(&mut h, "lib");
    assert_eq!(h.find_key("file-list/clear").unwrap()["label"], "Clear file search");
    h.click("file-list/clear");
    rest(&mut h);
    assert_eq!(h.state().fl.query, "");
    assert!(!has(&h, "file-list/clear"));
    assert_eq!(h.find_key("file-list/search#field").unwrap()["focused"], true);
}

// ---- R64: pick

#[test]
fn a_click_picks_the_file() {
    let (mut h, _) = headless("pick", fixture(), None);
    h.click("fl:file-2");
    assert_eq!(h.state().picked, ["file-2"]);
}

// ---- R66: current file

#[test]
fn the_current_row_is_marked() {
    let (h, _) = headless("current", fixture(), Some("file-3"));
    let bar = rect(&h, "file-list/current");
    let row = rect(&h, "fl:file-3");
    assert_eq!(bar[0], row[0]);
    assert_eq!(bar[2], 2.0);
    assert_eq!(bar[1], row[1] + 6.0);
    assert_eq!(bar[3], row[3] - 12.0);
}

#[test]
fn the_list_scrolls_to_the_current_file() {
    let files: Vec<DiffFile> = (0..60)
        .map(|i| file(i, FileStatus::Modified, "", &format!("src/deep/f{i:02}.rs"), 1, 1))
        .collect();
    let (mut h, _) = headless("reveal", files, Some("file-59"));
    rest(&mut h);
    let list = rect(&h, "file-list-rows");
    let row = rect(&h, "fl:file-59");
    assert!(
        row[1] >= list[1] && row[1] + row[3] <= list[1] + list[3] + 0.5,
        "{row:?} in {list:?}"
    );

    // back up to the first file: it lands below the stuck folder rows (src/deep is one, compacted)
    h.updates().update(|s: &mut S, _| s.current = Some("file-0".into()));
    rest(&mut h);
    let list = rect(&h, "file-list-rows");
    let row = rect(&h, "fl:file-0");
    let folder = rect(&h, "fl-dir:src/deep");
    assert!(row[1] >= folder[1] + folder[3] - 0.5, "{row:?} under {folder:?}");
    assert!(row[1] + row[3] <= list[1] + list[3]);
}

#[test]
fn filter_uses_javascript_whitespace() {
    let (mut h, _) = headless("js-trim", fixture(), None);
    // JS trim includes BOM, whereas Rust str::trim does not (C-R24).
    search(&mut h, "\u{feff}LIB\u{feff}");
    assert_eq!(text_of(&h, "file-list/status"), "Showing 2 of 6 files");
    assert!(has(&h, "fl:file-0") && has(&h, "fl:file-1"));
}

#[test]
fn nested_sticky_folders_clear_the_current_row_and_remain_clickable() {
    let mut files = vec![
        file(0, FileStatus::Modified, "", "src/top.rs", 1, 0),
        file(1, FileStatus::Modified, "", "src/lib/top.rs", 1, 0),
        file(2, FileStatus::Modified, "", "src/lib/deep/top.rs", 1, 0),
    ];
    files.extend((3..63).map(|i| {
        file(
            i,
            FileStatus::Modified,
            "",
            &format!("src/lib/deep/more/f{i:02}.rs"),
            1,
            0,
        )
    }));
    let (mut h, _) = headless("nested-reveal", files, Some("file-62"));
    rest(&mut h);
    let list = rect(&h, "file-list-rows");
    for (depth, path) in ["src", "src/lib", "src/lib/deep"].iter().enumerate() {
        let folder = rect(&h, &format!("fl-dir:{path}"));
        assert!((folder[1] - list[1] - depth as f64 * 28.0).abs() < 0.5);
    }
    h.updates().update(|s: &mut S, _| s.current = Some("file-3".into()));
    rest(&mut h);
    let row = rect(&h, "fl:file-3");
    assert!(row[1] >= list[1] + 84.0 - 0.5, "{row:?} below three sticky folders");
    h.click("fl-dir:src");
    rest(&mut h);
    assert!(h.state().fl.folded.contains("src"));
    assert!(!has(&h, "fl:file-3"));
}

#[test]
fn current_reveal_moves_only_the_list_and_only_as_far_as_needed() {
    fn outer_view(s: &S, cx: &mut Cx<S>) -> El {
        rune::col()
            .h_full()
            .scroll(rune::ScrollSpec { stick_bottom: false })
            .child(rune::el().h(40.0))
            .child(rune::col().h(300.0).child(view(s, cx)))
            .child(rune::el().h(1000.0))
    }
    let prefs = temp_prefs("scoped-reveal");
    let mut fl = FileListState::with_prefs(prefs);
    fl.view = ListView::List;
    let state = S {
        fl,
        files: (0..60)
            .map(|i| file(i, FileStatus::Modified, "", &format!("f{i:02}.rs"), 1, 0))
            .collect(),
        current: None,
        picked: vec![],
    };
    let mut h = Headless::new(state, outer_view, (300.0, 400.0));
    let before = rect(&h, "file-list-rows");
    h.updates().update(|s: &mut S, _| s.current = Some("file-40".into()));
    rest(&mut h);
    let list = rect(&h, "file-list-rows");
    assert_eq!(list, before, "the outer page did not scroll");
    let row = rect(&h, "fl:file-40");
    assert!(
        (row[1] + row[3] - list[1] - list[3]).abs() < 0.5,
        "minimum downward reveal: {row:?} in {list:?}"
    );
    // A different current already visible in the list must leave the offset alone.
    let visible = rect(&h, "fl:file-39");
    h.updates().update(|s: &mut S, _| s.current = Some("file-39".into()));
    rest(&mut h);
    assert_eq!(rect(&h, "fl:file-39"), visible);
}
