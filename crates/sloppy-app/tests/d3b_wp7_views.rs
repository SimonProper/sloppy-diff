//! owner: D3b-WP7 — Headless ChangesToolbar, LayoutToggle, DiffSkeleton, DiffRows (31 R60–R61, R67–R68, §7)

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, Once};

use rune::{Cx, El, ElementInfo, Key, KeyEvent, Tx, col, text};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::{changes_toolbar, diff_rows, diff_skeleton, layout_toggle};
use sloppy_app::ui::visual::PopoverStack;
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{ChangeMode, ChangeSummary, DiffLine, Layout, LineKind, Width};

/// Every test writes prefs: point `prefs()` (loaded once per binary) at a scratch HOME first.
fn scratch_home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = std::env::temp_dir().join(format!("d3b-wp7-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: runs once, before any test in this binary reads the env through prefs()
        unsafe { std::env::set_var("HOME", home) };
    });
}

/// Tests that write and read back the global prefs take turns (they share one store per binary).
fn prefs_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn elements<S>(h: &Headless<S>) -> Vec<ElementInfo> {
    h.rt.elements()
}

/// The element whose text is exactly `s` (visible copies only: segmented draws a hidden twin).
fn by_text<S>(h: &Headless<S>, s: &str) -> Option<ElementInfo> {
    elements(h)
        .into_iter()
        .find(|e| e.text.as_deref() == Some(s) && e.opacity > 0.0)
}

/// The nearest ancestor of `e` (itself included) that has a tooltip.
fn help_of<S>(h: &Headless<S>, s: &str) -> Option<String> {
    let all = elements(h);
    let mut at = all.iter().position(|e| e.text.as_deref() == Some(s) && e.opacity > 0.0);
    while let Some(i) = at {
        if let Some(help) = &all[i].help {
            return Some(help.clone());
        }
        at = all[i].parent;
    }
    None
}

fn click_text<S: 'static>(h: &mut Headless<S>, s: &str) {
    let e = by_text(h, s).unwrap_or_else(|| panic!("no text {s:?}"));
    let (x, y) = (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

// ---------------------------------------------------------------- ChangesToolbar

/// The host's side of the toolbar (D1's page owns these on AppState's shell); per test thread.
#[derive(Default)]
struct Tb {
    layout: Layout,
    width: Width,
    mode: ChangeMode,
    summary: Option<ChangeSummary>,
    modes: Vec<ChangeMode>,
}

thread_local! {
    static HOST: RefCell<Tb> = RefCell::default();
}

fn host<R>(f: impl FnOnce(&mut Tb) -> R) -> R {
    HOST.with(|h| f(&mut h.borrow_mut()))
}

fn is_open(s: &AppState) -> bool {
    s.diff.find.open
}

fn toolbar_view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let (mode, summary, layout, width) = host(|h| (h.mode, h.summary, h.layout, h.width));
    col()
        .key("root")
        .w_full()
        .h_full()
        .items_end()
        .padding(20.0)
        // as D1's root does (D2-R37)
        .on_key(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| ev.key == Key::Escape && PopoverStack::escape(s, tx))
        .child(changes_toolbar(
            s,
            mode,
            summary.as_ref(),
            Rc::new(|_: &mut AppState, m| {
                host(|h| {
                    h.mode = m;
                    h.modes.push(m);
                })
            }),
            layout,
            Rc::new(|_: &mut AppState, l| host(|h| h.layout = l)),
            width,
            Rc::new(|_: &mut AppState, w| host(|h| h.width = w)),
            // any bool of AppState serves as the host's `open` (the files page owns the real one)
            (
                |s: &AppState| &s.diff.find.open,
                |s: &mut AppState| &mut s.diff.find.open,
            ),
        ))
        .children(PopoverStack::layer())
}

fn toolbar(t: Tb) -> Headless<AppState> {
    scratch_home();
    host(|h| *h = t);
    Headless::new(AppState::default(), toolbar_view, (900.0, 600.0))
}

fn opened(t: Tb) -> Headless<AppState> {
    let mut h = toolbar(t);
    h.click("changes-toolbar/trigger");
    h.frame();
    h
}

#[test]
fn closed_shows_only_the_view_button() {
    let h = toolbar(Tb::default());
    assert!(by_text(&h, "View").is_some());
    let trigger = elements(&h)
        .into_iter()
        .find(|e| e.key.as_deref() == Some("changes-toolbar/trigger"))
        .unwrap();
    assert_eq!(trigger.role, "button");
    assert_eq!(trigger.expanded, Some(false));
    for label in ["Layout", "Width", "Changes", "Keys"] {
        assert!(by_text(&h, label).is_none(), "{label} shows while closed");
    }
}

#[test]
fn trigger_opens_the_menu_with_four_rows() {
    let h = opened(Tb::default());
    assert!(is_open(h.state()));
    let trigger = elements(&h)
        .into_iter()
        .find(|e| e.key.as_deref() == Some("changes-toolbar/trigger"))
        .unwrap();
    assert_eq!(trigger.expanded, Some(true));
    assert!(h.find_key("changes-toolbar/body").is_some());
    for s in [
        "Layout", "Width", "Changes", "Keys", "Unified", "Split", "Max", "Full", "Lines", "Tokens", "Off", "Vim",
    ] {
        assert!(by_text(&h, s).is_some(), "missing {s:?}");
    }
    // the labels sit in one column, left of their controls
    let x = |s| by_text(&h, s).unwrap().rect[0];
    assert_eq!(x("Layout"), x("Keys"));
    assert!(x("Unified") > x("Layout"));
}

#[test]
fn trigger_again_closes() {
    let mut h = opened(Tb::default());
    h.click("changes-toolbar/trigger");
    assert!(!is_open(h.state()));
    assert!(by_text(&h, "Layout").is_none());
}

#[test]
fn escape_closes_the_menu() {
    let mut h = opened(Tb::default());
    h.key("escape");
    assert!(!is_open(h.state()));
    assert!(by_text(&h, "Layout").is_none());
}

#[test]
fn tooltips_are_verbatim() {
    let h = opened(Tb::default());
    let tips = [
        ("Unified", "Old and new lines in one column"),
        ("Split", "Old on the left, new on the right"),
        ("Max", "Centred, as wide as a 100-column line"),
        ("Full", "As wide as the window"),
        ("Scroll", "A long line runs on, the diff scrolls sideways"),
        ("Wrap", "A long line wraps at the column. Split always wraps"),
        ("Lines", "Whole lines, as git reports them"),
        (
            "Tokens",
            "Highlight the changed tokens inside lines, and find reformatted code",
        ),
        ("Off", "Text fields type as usual"),
        (
            "Vim",
            "Vim's normal mode in text fields, Esc to it. j and k move by the line on screen",
        ),
    ];
    for (label, tip) in tips {
        assert_eq!(help_of(&h, label).as_deref(), Some(tip), "{label}");
    }
}

#[test]
fn tokens_tooltip_counts_formatting_only_files() {
    let summary = |n| {
        Some(ChangeSummary {
            mode: ChangeMode::Tokens,
            formatting_only: n,
        })
    };
    let h = opened(Tb {
        summary: summary(3),
        ..Tb::default()
    });
    assert_eq!(
        help_of(&h, "Tokens").as_deref(),
        Some("Highlight the changed tokens inside lines, and find reformatted code. 3 formatting only")
    );
    let h = opened(Tb {
        summary: summary(0),
        ..Tb::default()
    });
    assert_eq!(
        help_of(&h, "Tokens").as_deref(),
        Some("Highlight the changed tokens inside lines, and find reformatted code")
    );
}

#[test]
fn layout_choice_reaches_the_host_and_the_pref() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    click_text(&mut h, "Unified");
    assert_eq!(host(|h| h.layout), Layout::Unified);
    assert_eq!(prefs().get_str(keys::LAYOUT).as_deref(), Some("unified"));
    click_text(&mut h, "Split");
    assert_eq!(host(|h| h.layout), Layout::Split);
    assert_eq!(prefs().get_str(keys::LAYOUT).as_deref(), Some("split"));
    assert!(is_open(h.state()), "choosing keeps the menu open");
}

#[test]
fn width_choice_reaches_the_host_and_the_pref() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    click_text(&mut h, "Full");
    assert_eq!(host(|h| h.width), Width::Full);
    assert_eq!(prefs().get_str(keys::WIDTH).as_deref(), Some("full"));
    click_text(&mut h, "Max");
    assert_eq!(host(|h| h.width), Width::Max);
    assert_eq!(prefs().get_str(keys::WIDTH).as_deref(), Some("max"));
}

#[test]
fn changes_choice_calls_on_mode_only() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    let before = prefs().get_str(keys::CHANGES);
    click_text(&mut h, "Lines");
    assert_eq!(host(|h| h.modes.clone()), [ChangeMode::Lines]);
    // the page stores `changes` and reloads (R61), not the toolbar
    assert_eq!(prefs().get_str(keys::CHANGES), before);
}

#[test]
fn return_presses_the_focused_option() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    click_text(&mut h, "Full");
    host(|h| h.width = Width::Max);
    h.frame();
    h.key("enter");
    assert_eq!(host(|h| h.width), Width::Full);
}

#[test]
fn long_lines_choice_sets_wrap_and_the_pref() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    let version = h.state().diff.version;
    click_text(&mut h, "Wrap");
    assert!(h.state().diff.wrap);
    assert!(h.state().diff.version > version, "the rows are built again");
    assert_eq!(prefs().get::<bool>(keys::WRAP), Some(true));
    click_text(&mut h, "Scroll");
    assert!(!h.state().diff.wrap);
    assert_eq!(prefs().get::<serde_json::Value>(keys::WRAP), None);
}

#[test]
fn keys_choice_sets_vim_keys_and_the_pref() {
    let _turn = prefs_turn();
    let mut h = opened(Tb::default());
    click_text(&mut h, "Vim");
    assert!(h.state().vim_keys);
    assert_eq!(prefs().get::<bool>(keys::VIM), Some(true));
    click_text(&mut h, "Off");
    assert!(!h.state().vim_keys);
    // off removes the key (02 §8.3)
    assert_eq!(prefs().get::<serde_json::Value>(keys::VIM), None);
}

// ---------------------------------------------------------------- LayoutToggle

fn toggle_view(s: &Tb, _: &mut Cx<Tb>) -> El {
    col()
        .key("root")
        .child(layout_toggle(s.layout, Rc::new(|s: &mut Tb, l| s.layout = l)))
}

#[test]
fn layout_toggle_alone() {
    let _turn = prefs_turn();
    scratch_home();
    let mut h = Headless::new(Tb::default(), toggle_view, (400.0, 100.0));
    let group = elements(&h)
        .into_iter()
        .find(|e| e.label.as_deref() == Some("Layout"))
        .unwrap();
    assert_eq!(group.role, "group");
    click_text(&mut h, "Unified");
    assert_eq!(h.state().layout, Layout::Unified);
    assert_eq!(prefs().get_str(keys::LAYOUT).as_deref(), Some("unified"));
    // each option has its 14 px icon before the label
    let icons = elements(&h)
        .into_iter()
        .filter(|e| e.rect[2] == 14.0 && e.rect[3] == 14.0)
        .count();
    assert!(icons >= 2, "{icons} icons");
}

// ---------------------------------------------------------------- DiffSkeleton

fn skeleton_view(s: &AppState, _: &mut Cx<AppState>) -> El {
    col().key("root").w_full().h_full().child(diff_skeleton(
        s,
        Layout::Split,
        None,
        None,
        Some(text("bar").key("toolbar")),
    ))
}

#[test]
fn skeleton_is_a_busy_status_with_fixed_shapes() {
    let mut h = Headless::new(AppState::default(), skeleton_view, (1200.0, 900.0));
    let status = elements(&h)
        .into_iter()
        .find(|e| e.role == "status")
        .expect("a status element");
    assert_eq!(status.label.as_deref(), Some("Loading the diff"));
    assert!(h.find_key("toolbar").is_some(), "the toolbar slot is mounted");
    for i in 0..3 {
        assert!(h.find_key(&format!("diff-skeleton/file/{i}")).is_some(), "card {i}");
    }
    let lines = |i: usize| {
        elements(&h)
            .into_iter()
            .filter(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with(&format!("diff-skeleton/file/{i}/line/")))
            })
            .count()
    };
    assert_eq!([lines(0), lines(1), lines(2)], [9, 6, 8]);
    let line = h.find_key("diff-skeleton/file/0/line/0").unwrap();
    assert_eq!(line["rect"][3], 20.0);
    // it never jumps: the same shapes a second later
    let before = h.tree();
    for _ in 0..60 {
        h.frame();
    }
    let rects = |t: &serde_json::Value| -> Vec<serde_json::Value> {
        t["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("diff-skeleton/")))
            .map(|e| e["rect"].clone())
            .collect()
    };
    assert_eq!(rects(&before), rects(&h.tree()));
}

// ---------------------------------------------------------------- DiffRows

#[derive(Default)]
struct Rows {
    rows: Vec<(Arc<DiffLine>, usize)>,
    first: Option<usize>,
}

fn line(kind: LineKind, text: &str, old: Option<u32>, new: Option<u32>) -> Arc<DiffLine> {
    Arc::new(DiffLine {
        kind,
        text: text.into(),
        old,
        new,
        no_newline: false,
        tokens: Vec::new(),
        spans: None,
        reformatted: false,
    })
}

fn rows_view(s: &Rows, _: &mut Cx<Rows>) -> El {
    col()
        .key("root")
        .w(400.0)
        .child(diff_rows::<Rows>(&s.rows, |i, _| i == 1 || i == 2, |l| l.kind == LineKind::Del, s.first).key("excerpt"))
}

#[test]
fn diff_rows_empty_draws_nothing() {
    let h = Headless::new(Rows::default(), rows_view, (400.0, 300.0));
    let e = h.find_key("excerpt").unwrap();
    assert_eq!(e["rect"][3], 0.0);
}

fn filled() -> Headless<Rows> {
    let long = "x".repeat(200);
    let rows = vec![
        (line(LineKind::Ctx, "fn main() {", Some(10), Some(12)), 0),
        (line(LineKind::Del, "    old();", Some(11), None), 1),
        (line(LineKind::Add, &long, None, Some(13)), 2),
        (line(LineKind::Ctx, "}", Some(12), Some(14)), 3),
    ];
    Headless::new(Rows { rows, first: Some(2) }, rows_view, (400.0, 600.0))
}

#[test]
fn diff_rows_draw_both_numbers_and_the_code() {
    let h = filled();
    for s in ["fn main() {", "    old();", "}", "10", "12", "11", "13", "14"] {
        assert!(by_text(&h, s).is_some(), "missing {s:?}");
    }
}

#[test]
fn diff_rows_wrap_long_lines() {
    let h = filled();
    let long = elements(&h)
        .into_iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("xxxx")))
        .unwrap();
    assert!(long.rect[3] > 20.0, "wrapped: {:?}", long.rect);
    assert!(long.rect[0] + long.rect[2] <= 400.0);
}

#[test]
fn diff_rows_key_the_first_asked_row() {
    let h = filled();
    let asked = h.find_key("asked").expect("keyed asked");
    let long = by_text(&h, &"x".repeat(200)).unwrap();
    // the asked row holds the long line (index 2 == first)
    assert!(asked["rect"][1].as_f64().unwrap() <= long.rect[1] as f64);
    assert!(asked["rect"][3].as_f64().unwrap() >= long.rect[3] as f64);
    let none = Headless::new(
        Rows {
            first: Some(0),
            ..Rows {
                rows: filled().state().rows.clone(),
                first: None,
            }
        },
        rows_view,
        (400.0, 600.0),
    );
    assert!(none.find_key("asked").is_none(), "index 0 isn't asked");
}

#[test]
fn diff_rows_dim_rows() {
    let h = filled();
    let del = by_text(&h, "    old();").unwrap();
    let ctx = by_text(&h, "}").unwrap();
    assert!((del.opacity - 0.38).abs() < 0.01, "{}", del.opacity);
    assert_eq!(ctx.opacity, 1.0);
}
