//! owner: INT — M5 (04 §7): PR review, Headless. The `gh` runner is a stub script first on PATH (the real `gh` never
//! runs; `cli.rs`' own stub is `cfg(test)` to sloppy-gh) answering from `sloppy-gh/tests/fixtures/pr.json`.
//! Listed in `tests/fixtures.rs` (overview, `?pr=`, list) and `tests/app.rs` (marks, card, posting: they need the
//! real `place_threads` and the real write path, which the fixture switch replaces).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune::{Cx, El, ScrollSpec, col, el};
use serde_json::{Value, json};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::ThreadsConfig;
use sloppy_app::ui::pr::comment_field::{FieldProps, comment_field};
use sloppy_app::ui::pr::comments::{pr_of, seed, send_reply};
use sloppy_app::ui::pr::{pr_overview, review_card, review_mark};
use sloppy_core::types::{DiffFile, Layout, PullRequest, ReviewThread};

fixture_only! {
    use sloppy_app::nav::{Location, Route};
    use sloppy_app::ui::pr::{ListSel, PrListProps, pr_list};
    use sloppy_app::ui::shell::router::window_key;
    use sloppy_app::ui::shell::{Nav, root};
    use sloppy_core::types::PrView;
}

/// Real-mode tests run in `app.rs` only: the switch is process-wide and `fixtures.rs` turns it on.
fn fixture_binary() -> bool {
    fixture_only! { return true; }
    #[allow(unreachable_code)]
    false
}

fn press_text(h: &mut Headless<AppState>, label: &str) {
    let tree = h.tree();
    let e = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["text"] == label)
        .cloned()
        .expect(label);
    let r: Vec<f32> = (0..4).map(|i| e["rect"][i].as_f64().unwrap() as f32).collect();
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

fn raw_pr() -> PullRequest {
    sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone())
}

fn has(h: &Headless<AppState>, t: &str) -> bool {
    h.find_text(t).is_some()
}

fn connect(mut h: Headless<AppState>) -> Headless<AppState> {
    let b = Bridge::for_test(h.updates());
    h.state_mut().shell.connect(b.clone(), || true);
    h.with_pending(move || b.pending())
}

// ---------------------------------------------------------------- `?pr=<n>`: the overview

thread_local! {
    static PR: std::cell::RefCell<Option<PullRequest>> = const { std::cell::RefCell::new(None) };
}

fn href() -> std::rc::Rc<dyn Fn(u64) -> sloppy_app::nav::Location> {
    std::rc::Rc::new(|_| sloppy_app::nav::Location::new(sloppy_app::nav::Route::Diff))
}

fn overview_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    PR.with_borrow(|pr| {
        col()
            .w(1000.0)
            .child(pr_overview(s, cx, pr.as_ref().unwrap(), &[], &href()))
    })
}

/// 70 §9.8 case 1, the markdown joined by `\n`, with no GitHub HTML.
const HOSTILE: &str = concat!(
    "<p class=\"fixed inset-0\" id=\"page\" style=\"color:red\" onclick=\"x()\">Hi</p>\n",
    "<script>alert(1)</script>\n",
    "<a href=\"javascript:alert(1)\">bad</a>\n",
    "<input type=\"text\" value=\"x\">\n",
    "<img src=\"https://evil.example/track.gif\">\n",
    "<img src=\"http://private-user-images.githubusercontent.com/1.png\">\n",
    "<img src=\"https://github.com.evil.example/x.png\">\n",
    "<video src=\"https://evil.example/v.mp4\"></video>\n",
    "<details><summary>Notes</summary><p>kept</p></details>",
);

fixture_only! {
    #[test]
    fn overview_shows_the_title_and_the_sanitised_body() {
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        let mut raw = sloppy_gh::fake::RAW.clone();
        raw.body = HOSTILE.into();
        raw.body_html = String::new();
        let pr = sloppy_gh::to_pull_request(raw);
        assert_eq!(pr.body_md, "Hi\n\nbad\n\n**Notes**\n\nkept");
        PR.set(Some(pr.clone()));
        let mut h = connect(Headless::new(AppState::default(), overview_view, (1100.0, 1400.0)));
        h.settle();
        assert!(has(&h, &format!("{} #{}", pr.title, pr.number)));
        for kept in ["Hi", "bad", "Notes", "kept"] {
            assert!(has(&h, kept), "{kept}");
        }
        let tree = h.tree().to_string();
        for gone in ["alert", "evil.example", "Video", "![", "<script"] {
            assert!(!tree.contains(gone), "{gone} survived the sanitiser");
        }
    }

    fn app_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        root(s, cx)
    }

    #[test]
    fn query_pr_opens_the_overview() {
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 900.0)));
        h.rt.on_key = Some(window_key);
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "17066");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        assert_eq!(h.state().shell.location().param("pr"), "17066");
        let title = sloppy_gh::fake::RAW.title.clone();
        assert!(has(&h, &format!("{title} #17066")), "{}", h.tree());
    }

    fn list_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let prs = vec![sloppy_core::types::PrSummary {
            number: 7,
            title: "Fix the cart".into(),
            author: "ada".into(),
            head_ref_name: "feat-7".into(),
            base_ref_name: "main".into(),
            is_draft: false,
            updated_at: "2026-11-01T10:00:00Z".into(),
            review_decision: None,
            mine: false,
            requested: true,
            reviewed: None,
            stack: None,
        }];
        let props = PrListProps {
            prs: Some(Some(Box::leak(prs.into_boxed_slice()))),
            href: std::rc::Rc::new(|_| Location::new(Route::Diff)),
            compact: false,
            current: None,
            worktree: std::rc::Rc::new(|_| None),
        };
        col().w(900.0).h(800.0).child(pr_list(s, cx, ListSel::Main, props))
    }

    /// The page's list in a window too short for it: it scrolls, and its filter stays at the top over the rows.
    #[test]
    fn the_page_list_scrolls_under_its_filter() {
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 240.0)));
        h.rt.on_key = Some(window_key);
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        let y = |h: &Headless<AppState>, e: Option<Value>| e.unwrap_or_else(|| panic!("{}", h.tree()))["rect"][1].as_f64().unwrap();
        let body = y(&h, h.find_key("page-body"));
        // the rows as one, whichever view another test left in the pref `prs`
        let (row, field) = (y(&h, h.find_key("pr-list/0/rows/0")), y(&h, h.find_key("pr-list/0/filter#field")));
        // the rows scroll, not the page
        h.scroll("pr-list/0/rows", -400.0);
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        let (row2, field2) = (y(&h, h.find_key("pr-list/0/rows/0")), y(&h, h.find_key("pr-list/0/filter#field")));
        assert!(row2 < row - 5.0, "the rows scrolled: {row} -> {row2}");
        assert!(field2 >= body && field2 <= field, "the filter held at the top: {field} -> {field2}, body at {body}");
        assert_eq!(field2, field, "the filter doesn't move at all: the page doesn't scroll");
        let rows = y(&h, h.find_key("pr-list/0/rows"));
        let first = y(&h, h.find_key("pr-list/0/rows/0"));
        assert!(first < rows, "the first row went up under the filter, inside the list: {first} < {rows}");
    }

    /// `j` / `k` on a list taller than the window scroll it: the highlighted row is shown whole, below the filter
    /// held at the top, going down and back up.
    #[test]
    fn the_keys_scroll_the_highlighted_row_into_view() {
        let _turn = PRS_PREF.lock().unwrap_or_else(|e| e.into_inner());
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        sloppy_core::prefs().remove("prs");
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 240.0)));
        h.rt.on_key = Some(window_key);
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        let rect = |h: &Headless<AppState>, k: &str| -> [f64; 4] {
            let e = h.find_key(k).unwrap_or_else(|| panic!("no {k}"));
            [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap())
        };
        let shown = |h: &mut Headless<AppState>, i: usize| {
            for _ in 0..20 {
                h.frame();
            }
            let row = rect(h, &format!("pr-list/0/rows/{i}"));
            let field = rect(h, "pr-list/0/filter#field");
            let bottom = 240.0;
            assert!(row[1] >= field[1] + field[3] && row[1] + row[3] <= bottom, "row {i} at {row:?}, filter {field:?}");
        };
        h.key("escape");
        h.key("j");
        h.key("j");
        assert_eq!(h.state().pr.list.lists[0].active, 2);
        shown(&mut h, 2);
        h.key("k");
        h.key("k");
        shown(&mut h, 0);
    }

    /// Rows that fit: the card is as tall as they are, not the window, and nothing scrolls.
    #[test]
    fn a_short_list_is_as_tall_as_its_rows() {
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 900.0)));
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        let rect = |k: &str| -> [f64; 4] {
            let e = h.find_key(k).unwrap_or_else(|| panic!("no {k}"));
            [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap())
        };
        let (list, root) = (rect("pr-list/0/rows"), rect("pr-list/0"));
        assert!(list[1] + list[3] < 600.0, "the rows' card ends under its rows, well above the window's end: {list:?}");
        assert!(root[1] + root[3] < 900.0, "{root:?}");
    }

    /// The tests that write pref `prs` (one process-wide pref) run one at a time.
    static PRS_PREF: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// PrList: the view pick persists in pref `prs`, and a fresh window starts on it.
    #[test]
    fn list_filter_persists_in_pref_prs() {
        let _turn = PRS_PREF.lock().unwrap_or_else(|e| e.into_inner());
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        sloppy_core::prefs().remove("prs");
        let mut h = connect(Headless::new(AppState::default(), list_view, (1000.0, 900.0)));
        h.frame();
        press_text(&mut h, "To review");
        assert_eq!(h.state().pr.list.lists[0].view, PrView::Review);
        assert_eq!(sloppy_core::prefs().get::<PrView>("prs"), Some(PrView::Review));
        // a new window: the page reads the pref back
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 900.0)));
        h.rt.on_key = Some(window_key);
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        assert_eq!(h.state().pr.list.lists[0].view, PrView::Review, "read back from the pref");
    }

    /// The PR list's keys, once Escape has left its filter: All, To review and Mine are the page's places (⌃⌘L, `g m`),
    /// `j` / `k` move the highlighted row and ↵ opens it.
    #[test]
    fn the_list_moves_by_key() {
        let _turn = PRS_PREF.lock().unwrap_or_else(|e| e.into_inner());
        sloppy_core::init_for_tests();
        sloppy_core::fixtures::enable();
        sloppy_core::prefs().remove("prs");
        let mut h = connect(Headless::new(AppState::default(), app_view, (1440.0, 900.0)));
        h.rt.on_key = Some(window_key);
        let mut to = Location::new(Route::Diff);
        to.set("repo", "/fake");
        to.set("pr", "");
        h.rt.update(|s, tx| {
            let b = s.shell.bridge().clone();
            s.shell.navigate(to, Nav::default(), &b, tx);
        });
        h.settle();
        for _ in 0..3 {
            h.frame();
        }
        let list = |h: &Headless<AppState>| (h.state().pr.list.lists[0].view, h.state().pr.list.lists[0].active);
        h.key("escape");
        assert_eq!(list(&h), (PrView::All, 0));
        h.key("j");
        h.key("down");
        assert_eq!(list(&h).1, 2);
        h.key("k");
        assert_eq!(list(&h).1, 1);
        h.key("cmd+ctrl+l");
        assert_eq!(list(&h).0, PrView::Review);
        h.key("g");
        h.key("m");
        assert_eq!(list(&h).0, PrView::Mine);
        h.key("g");
        h.key("a");
        h.key("j");
        let picked = h.state().pr.list.lists[0].active;
        assert_eq!(picked, 1);
        h.key("enter");
        let at = h.state().shell.navigating_to().cloned().unwrap_or_else(|| h.state().shell.location().clone());
        assert!(!at.param("pr").is_empty(), "↵ opens the highlighted one: {}", at.to_href());
        sloppy_core::prefs().remove("prs");
    }
}

// ---------------------------------------------------------------- marks and the card

/// `src/a.ts`: hunk h1 = ` one`, `+two`, `+three`, ` four` (new lines 1-4).
fn files() -> Arc<Vec<DiffFile>> {
    let line = |kind: &str, text: &str, old: Option<u32>, new: Option<u32>| json!({"kind": kind, "text": text, "old": old, "new": new});
    Arc::new(
        serde_json::from_value(json!([{
            "id": "a.ts", "oldPath": "src/a.ts", "newPath": "src/a.ts", "status": "modified", "binary": false,
            "additions": 2, "deletions": 0, "language": null,
            "hunks": [{
                "id": "h1", "header": "@@ -1,2 +1,4 @@", "section": "",
                "oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 4,
                "lines": [
                    line("ctx", "one", Some(1), Some(1)),
                    line("add", "two", None, Some(2)),
                    line("add", "three", None, Some(3)),
                    line("ctx", "four", Some(2), Some(4)),
                ]
            }]
        }]))
        .unwrap(),
    )
}

fn threads() -> Vec<ReviewThread> {
    let t = |id: &str, line: u32, cid: &str| -> ReviewThread {
        serde_json::from_value(json!({
            "id": id, "path": "src/a.ts", "file": false, "line": line, "startLine": null, "side": "new",
            "isResolved": false, "isOutdated": false, "canResolve": true,
            "diffHunk": "@@ -1,1 +1,2 @@\n one\n+gh",
            "comments": [{
                "id": cid, "author": "ada", "avatar": "", "body": "needs a test", "createdAt": "2020-01-01T00:00:00Z",
                "url": "https://github.com/o/r/pull/1#c", "pending": false, "bodyMd": "needs a test",
            }],
        }))
        .unwrap()
    };
    vec![t("T1", 3, "C1"), t("T2", 4, "C2")]
}

fn seeded(view: fn(&AppState, &mut Cx<AppState>) -> El, config: ThreadsConfig) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    let mut s = AppState::default();
    let mut pr = raw_pr();
    pr.threads = threads();
    seed(&mut s, pr, files());
    s.threads.configure(config);
    let mut h = Headless::new(s, view, (1000.0, 600.0));
    // the window's keys (Escape closes the card, as a popover)
    h.rt.on_key = Some(sloppy_app::ui::shell::router::window_key);
    connect(h)
}

fn scrolled_marks(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    let pr = pr_of(s).unwrap();
    let f = files();
    let placed = sloppy_gh::place_threads(&f[0], &f[0].hunks, &pr.threads, Layout::Unified);
    let open =
        s.pr.card
            .card
            .as_ref()
            .map(|c| c.thread_ids.clone())
            .unwrap_or_default();
    let mut rows = col()
        .key("scroller")
        .w_full()
        .h(300.0)
        .scroll(ScrollSpec { stick_bottom: false });
    rows = rows.child(el().h(40.0).w(10.0));
    for (k, m) in &placed.marks {
        rows = rows.child(
            el().key(format!("row/{k}"))
                .w(40.0)
                .h(20.0)
                .child(review_mark(s, cx, m, &open)),
        );
    }
    rows = rows.child(el().h(900.0).w(10.0));
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(rows)
        .child(review_card(s, cx))
}

fn rect(h: &Headless<AppState>, key: &str) -> [f64; 4] {
    let r = &h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"];
    [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap())
}

fn open_card(h: &mut Headless<AppState>) {
    h.click("rv:T1");
    h.frame();
    h.frame();
}

fn below(h: &Headless<AppState>) -> bool {
    let (m, c) = (rect(h, "rv:T1"), rect(h, "review-card"));
    (c[1] - (m[1] + m[3] + 6.0)).abs() < 1.0
}

/// A wheel beside the card, which covers the middle of the list.
fn wheel(h: &mut Headless<AppState>, dy: f32) {
    let list = rect(h, "scroller");
    h.rt.wheel((list[0] + list[2] - 20.0) as f32, (list[1] + 150.0) as f32, dy);
    h.frame();
    h.frame();
}

#[test]
fn threads_are_markers_and_the_card_opens_anchored_on_click() {
    if fixture_binary() {
        return; // the fake place_threads marks nothing
    }
    let mut h = seeded(scrolled_marks, ThreadsConfig::default());
    h.frame();
    // placed as `rv:<id>` markers, on the thread's last line
    assert!(h.find_key("rv:T1").is_some() && h.find_key("rv:T2").is_some());
    // after a scroll the card opens under the marker where it is now
    let y0 = rect(&h, "rv:T1")[1];
    h.scroll("scroller", -10.0);
    assert_ne!(rect(&h, "rv:T1")[1], y0, "the list scrolled");
    open_card(&mut h);
    assert_eq!(h.state().pr.card.card.as_ref().unwrap().anchor, "rv:T1");
    assert!(has(&h, "needs a test"));
    assert!(below(&h), "under its marker");
    h.key("escape");
    assert!(h.state().pr.card.card.is_none());
}

#[test]
fn the_card_follows_its_marker_while_the_page_scrolls() {
    if fixture_binary() {
        return;
    }
    let mut h = seeded(scrolled_marks, ThreadsConfig::default());
    h.frame();
    open_card(&mut h);
    let before = rect(&h, "rv:T1");
    wheel(&mut h, -10.0);
    assert_ne!(rect(&h, "rv:T1")[1], before[1], "the list scrolled under the open card");
    assert!(below(&h), "R6: still anchored after the scroll");
}

/// The card is a popover (GAP D7-WP8-1): a press inside it or on its marker keeps it, one outside closes it (and still
/// reaches its target, the page isn't inert).
#[test]
fn a_press_outside_closes_the_card() {
    if fixture_binary() {
        return;
    }
    let mut h = seeded(scrolled_marks, ThreadsConfig::default());
    h.frame();
    open_card(&mut h);
    let at = |r: [f64; 4]| ((r[0] + r[2] / 2.0) as f32, (r[1] + r[3] / 2.0) as f32);
    for key in ["review-card", "rv:T1"] {
        let (x, y) = at(rect(&h, key));
        h.rt.update(move |s, tx| sloppy_app::ui::visual::PopoverStack::pointer_down(s, tx, x, y));
        h.frame();
        assert!(h.state().pr.card.card.is_some(), "a press on {key}");
    }
    h.rt.update(|s, tx| sloppy_app::ui::visual::PopoverStack::pointer_down(s, tx, f32::NAN, f32::NAN));
    h.frame();
    assert!(h.state().pr.card.card.is_none(), "a press outside");
}

// ---------------------------------------------------------------- posting through the gh runner

/// `gh` on PATH for this process: logs each call (stdin) to `calls/<n>` and answers from `pr.json` or a canned
/// mutation result. Returns the call directory.
fn stub_gh() -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("m5-gh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("calls")).unwrap();
    let pr_json = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sloppy-gh/tests/fixtures/pr.json");
    let script = format!(
        r#"#!/bin/sh
d="{d}"
in=$(cat)
n=$(ls "$d/calls" | wc -l | tr -d ' ')
printf '%s' "$in" > "$d/calls/$n"
case "$in" in
  *"reviews(states: PENDING"*) echo '{{"data":{{"node":{{"headRefOid":"0","reviews":{{"nodes":[]}}}}}}}}' ;;
  *"addPullRequestReview("*) echo '{{"data":{{"addPullRequestReview":{{"pullRequestReview":{{"id":"PRR1"}}}}}}}}' ;;
  *mutation*) echo '{{"data":{{}}}}' ;;
  *) cat "{pr}" ;;
esac
"#,
        d = dir.display(),
        pr = pr_json.display()
    );
    let gh = dir.join("gh");
    std::fs::write(&gh, script).unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default());
    // SAFETY: only this test sets PATH, and it only puts a directory in front.
    unsafe { std::env::set_var("PATH", path) };
    dir
}

fn calls(dir: &Path) -> Vec<Value> {
    let n = std::fs::read_dir(dir.join("calls")).unwrap().count();
    (0..n)
        .map(|i| {
            serde_json::from_str(&std::fs::read_to_string(dir.join("calls").join(i.to_string())).unwrap()).unwrap()
        })
        .collect()
}

fn reply_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(comment_field(s, cx, FieldProps::new("M5", send_reply("T1", true))))
}

#[test]
fn a_reply_runs_the_exact_mutations_then_refreshes() {
    if fixture_binary() {
        return;
    }
    let repo = sloppy_git::testing::Fixture::create();
    let sha = std::process::Command::new("git")
        .args(["-C", repo.root(), "rev-parse", "HEAD"])
        .output()
        .unwrap();
    let sha = String::from_utf8(sha.stdout).unwrap().trim().to_string();
    let dir = stub_gh();
    let mut h = seeded(
        reply_view,
        ThreadsConfig {
            repo: repo.root().into(),
            to: sha.clone(),
            pr: Some(1),
            pr_id: Some("PRNODE".into()),
            ..Default::default()
        },
    );
    h.click("cf/M5#field");
    h.type_text("lgtm");
    h.key("cmd+enter");
    h.settle();
    let q = |c: &Value| c["query"].as_str().unwrap().to_string();
    let c = calls(&dir);
    // D7-R38 texts, verbatim: PENDING, START, REPLY, SUBMIT
    assert_eq!(
        q(&c[0]),
        "query($pr: ID!) {\n  node(id: $pr) {\n    ... on PullRequest {\n      headRefOid\n      reviews(states: PENDING, first: 1) {\n        nodes { id comments(first: 100) { nodes { path body } } }\n      }\n    }\n  }\n}"
    );
    assert_eq!(c[0]["variables"], json!({"pr": "PRNODE"}));
    assert_eq!(
        q(&c[1]),
        "mutation($pr: ID!, $commit: GitObjectID) {\n  addPullRequestReview(input: { pullRequestId: $pr, commitOID: $commit }) { pullRequestReview { id } }\n}"
    );
    assert_eq!(c[1]["variables"]["pr"], "PRNODE");
    assert!(c[1]["variables"]["commit"].as_str().unwrap().starts_with(&sha[..12]));
    assert_eq!(
        q(&c[2]),
        "mutation($input: AddPullRequestReviewThreadReplyInput!) {\n  addPullRequestReviewThreadReply(input: $input) { comment { id } }\n}"
    );
    assert_eq!(
        c[2]["variables"],
        json!({"input": {"pullRequestReviewId": "PRR1", "pullRequestReviewThreadId": "T1", "body": "lgtm"}})
    );
    assert_eq!(
        q(&c[3]),
        "mutation($review: ID!) {\n  submitPullRequestReview(input: { pullRequestReviewId: $review, event: COMMENT }) { clientMutationId }\n}"
    );
    assert_eq!(c[3]["variables"], json!({"review": "PRR1"}));
    assert!(
        h.state().pr.fresh.last.is_some(),
        "refresh() (invalidate_all) followed the write"
    );
    assert!(h.state().pr.fields.fields["M5"].sent.is_empty(), "landed");
}
