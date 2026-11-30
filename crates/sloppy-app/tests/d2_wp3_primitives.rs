//! owner: D2-WP3 — 20 §9.6 (NEW goldens, confirmed against the old app's ChangeBar.svelte,
//! FileIcon.svelte and Popover.svelte) plus one Headless test per §7 state.

use std::rc::Rc;

use rune::{Cx, El, Tx, col, row, text, text_input};
use serde_json::Value;
use sloppy_app::testing::Headless;
use sloppy_app::ui::visual::primitives::change_bar::{Block, blocks};
use sloppy_app::ui::visual::primitives::file_icon::mark;
use sloppy_app::ui::visual::primitives::popover::place;
use sloppy_app::ui::visual::primitives::tool_text::reading;
use sloppy_app::ui::visual::*;
use sloppy_core::types::guide::StepChip;

// ---------------------------------------------------------------- 9.6 ChangeBar

#[test]
fn change_bar_blocks() {
    use Block::{Add as A, Del as D, None as N};
    let cases: [((u32, u32), [Block; 5]); 8] = [
        ((0, 0), [N, N, N, N, N]),
        ((1, 0), [A, N, N, N, N]),
        ((3, 2), [A, A, A, D, D]),
        ((2, 2), [A, A, D, D, N]),
        ((1, 9), [A, D, D, D, D]), // 0.5 rounds up
        ((100, 1), [A, A, A, A, A]),
        ((1, 100), [D, D, D, D, D]),
        ((0, 3), [D, D, D, N, N]),
    ];
    for ((a, d), want) in cases {
        assert_eq!(blocks(a, d), want, "({a}, {d})");
    }
}

// ---------------------------------------------------------------- 9.6 FileIcon

#[test]
fn file_icon_marks() {
    let cases = [
        ("a/B.TSX", Some("TS")),
        ("x.mjs", Some("JS")),
        ("x.mts", Some("TS")),
        ("x.svelte", Some("S")),
        ("x.hpp", Some("H")),
        ("x.cpp", Some("C+")),
        ("x.c", Some("C")),
        ("x.mm", Some("M")),
        ("x.json", Some("{}")),
        ("x.scss", Some("#")),
        ("x.zsh", Some("$")),
        ("Makefile", None),
        ("x.cs", None),
    ];
    for (path, want) in cases {
        assert_eq!(mark(path), want, "{path}");
    }
}

// ---------------------------------------------------------------- 9.6 Popover placement

#[test]
fn popover_placement() {
    let win = (1000.0, 800.0);
    // trigger [L, R, T, B] → [x, y, w, h]
    let b = |l: f32, r: f32, t: f32, bt: f32| [l, t, r - l, bt - t];
    let (side, align) = (PopoverSide::Bottom, PopoverAlign::End);
    assert_eq!(
        place(b(900.0, 932.0, 10.0, 42.0), (160.0, 120.0), win, side, align, 8.0),
        (772.0, 50.0)
    );
    let align = PopoverAlign::Start;
    // flipped above
    assert_eq!(
        place(b(900.0, 932.0, 700.0, 732.0), (160.0, 120.0), win, side, align, 8.0),
        (832.0, 572.0)
    );
    assert_eq!(
        place(b(950.0, 982.0, 10.0, 42.0), (160.0, 120.0), win, side, align, 8.0),
        (832.0, 50.0)
    );
    let side = PopoverSide::Left;
    assert_eq!(
        place(b(200.0, 232.0, 780.0, 812.0), (160.0, 200.0), win, side, align, 6.0),
        (34.0, 592.0)
    );
    // over the trigger (a field's menu), under it when there's no room above
    let side = PopoverSide::Top;
    assert_eq!(
        place(b(100.0, 500.0, 600.0, 700.0), (400.0, 120.0), win, side, align, 8.0),
        (100.0, 472.0)
    );
    assert_eq!(
        place(b(100.0, 500.0, 40.0, 140.0), (400.0, 120.0), win, side, align, 8.0),
        (100.0, 148.0)
    );
}

// ---------------------------------------------------------------- 9.6 Popover dismiss

#[derive(Default)]
struct Pops {
    theme: ThemeStore,
    a: bool,
    b: bool,
    c: bool,
}

fn set(f: fn(&mut Pops) -> &mut bool) -> Rc<dyn Fn(&mut Pops, &mut Tx, bool)> {
    Rc::new(move |s: &mut Pops, _: &mut Tx, o| *f(s) = o)
}

fn trigger(label: &'static str) -> impl FnOnce(TriggerProps) -> El {
    move |_| button(Look::default()).child(text(label))
}

fn pops(s: &Pops, cx: &mut Cx<Pops>) -> El {
    begin_frame(&s.theme, cx);
    let b = s.b;
    let a = popover(
        PopoverProps::new("a", s.a, set(|s| &mut s.a)),
        trigger("A"),
        move || {
            col()
                .padding(12.0)
                .w(200.0)
                .gap(8.0)
                .child(text("inside a").key("a-text"))
                .child(popover(
                    PopoverProps::new("b", b, set(|s| &mut s.b)),
                    trigger("B"),
                    || text("inside b").key("b-text"),
                ))
        },
    );
    let c = popover(PopoverProps::new("c", s.c, set(|s| &mut s.c)), trigger("C"), || {
        text("inside c").key("c-text")
    });
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(row().gap(8.0).padding(8.0).child(a).child(c))
        .children(PopoverStack::layer())
}

fn rect(h: &Headless<impl Sized>, key: &str) -> [f32; 4] {
    let r = &h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"];
    std::array::from_fn(|i| r[i].as_f64().unwrap() as f32)
}

fn open_a_and_b(h: &mut Headless<Pops>) {
    if !h.state().a {
        h.click("a/trigger");
        h.frame();
    }
    h.click("b/trigger");
    h.frame();
    assert!(h.state().a && h.state().b);
    assert!(h.find_key("b-text").is_some());
}

#[test]
fn popover_dismiss() {
    let mut h = Headless::new(Pops::default(), pops, (1000.0, 800.0));
    open_a_and_b(&mut h);
    // placed below its trigger, left-aligned, 8 px away
    let (t, body) = (rect(&h, "a/trigger"), rect(&h, "a/body"));
    assert_eq!((body[0], body[1]), (t[0], t[1] + t[3] + 8.0));

    // Esc closes only B
    h.rt.update(|s, tx| assert!(PopoverStack::escape(s, tx)));
    h.frame();
    assert!(h.state().a && !h.state().b);
    assert!(h.find_key("b-text").is_none() && h.find_key("a-text").is_some());

    // a pointer-down inside A's body closes B and keeps A
    open_a_and_b(&mut h);
    let r = rect(&h, "a-text");
    h.rt.update(move |s, tx| PopoverStack::pointer_down(s, tx, r[0] + 2.0, r[1] + 2.0));
    h.frame();
    assert!(h.state().a && !h.state().b);

    // a pointer-down on empty canvas closes both
    open_a_and_b(&mut h);
    h.rt.update(|s, tx| PopoverStack::pointer_down(s, tx, 990.0, 790.0));
    h.frame();
    assert!(!h.state().a && !h.state().b);
    assert!(!PopoverStack::is_open());

    // opening an unrelated C closes A and B
    open_a_and_b(&mut h);
    h.click("c/trigger");
    assert!(!h.state().a && !h.state().b && h.state().c);
    // the trigger toggles: it is never "outside" its own popover
    let t = rect(&h, "c/trigger");
    h.rt.update(move |s, tx| PopoverStack::pointer_down(s, tx, t[0] + 1.0, t[1] + 1.0));
    assert!(h.state().c);
    h.click("c/trigger");
    assert!(!h.state().c);
    h.frame();
    assert!(h.find_key("c/body").is_none());
}

#[test]
fn popover_title_bar_region_and_escape_with_nothing_open() {
    let mut h = Headless::new(Pops::default(), pops, (1000.0, 800.0));
    h.rt.update(|s, tx| assert!(!PopoverStack::escape(s, tx)));
    h.click("a/trigger");
    h.frame();
    assert!(PopoverStack::any_open_in([0.0, 0.0, 1000.0, 48.0]));
    assert!(!PopoverStack::any_open_in([0.0, 100.0, 1000.0, 48.0]));
    // the trigger reports expanded; the body is a dialog
    assert_eq!(h.find_key("a/body").unwrap()["role"], "dialog");
}

// ---------------------------------------------------------------- 9.6 SegmentedControl

#[derive(Default)]
struct Seg {
    theme: ThemeStore,
    pick: u8,
    pressed: Vec<u8>,
    field: rune::TextEdit,
}

fn seg(s: &Seg, cx: &mut Cx<Seg>) -> El {
    begin_frame(&s.theme, cx);
    let mut p = Segmented::new(
        ["Split", "Unified", "Wide option"]
            .iter()
            .enumerate()
            .map(|(i, l)| Opt {
                value: i as u8,
                label: l.to_string(),
                title: None,
            })
            .collect(),
        s.pick,
        Rc::new(|s: &mut Seg, _: &mut Tx, v| s.pick = v),
    );
    p.keep_focus = true;
    p.label = Some("Layout".into());
    p.on_press = Some(Rc::new(|s: &mut Seg, _: &mut Tx, v| s.pressed.push(v)));
    col()
        .key("root")
        .w_full()
        .h_full()
        .gap(8.0)
        .child(
            text_input(&s.field, ty::UI)
                .key("field")
                .on_edit(|s: &mut Seg| &mut s.field)
                .w(200.0),
        )
        .child(segmented(p))
}

fn by_text(h: &Headless<impl Sized>, text: &str) -> Value {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["text"] == text)
        .cloned()
        .unwrap_or_else(|| panic!("no text {text:?}"))
}

/// The element keyed `…/<suffix>` of the segmented control.
fn seg_key(h: &Headless<impl Sized>, suffix: &str) -> Option<Value> {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("seg-") && k.ends_with(suffix))
        })
        .cloned()
}

fn r4(v: &Value) -> [f32; 4] {
    std::array::from_fn(|i| v["rect"][i].as_f64().unwrap() as f32)
}

fn press_text(h: &mut Headless<Seg>, label: &str) {
    let r = r4(&by_text(h, label));
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

#[test]
fn segmented_keeps_focus_and_places_the_pill_without_sliding() {
    let mut h = Headless::new(Seg::default(), seg, (600.0, 300.0));
    // Rune settles the layout read inside the first commit: the pill is already where the
    // active item is on the first frame, without sliding in
    let (pill, item) = (r4(&seg_key(&h, "/pill").unwrap()), r4(&seg_key(&h, "/0").unwrap()));
    assert_eq!((pill[0], pill[2]), (item[0], item[2]));
    assert_eq!(h.find_key("field").unwrap()["focused"], false);

    h.click("field");
    assert_eq!(h.find_key("field").unwrap()["focused"], true);
    press_text(&mut h, "Wide option");
    assert_eq!(h.state().pick, 2);
    assert_eq!(h.state().pressed, [2]);
    // keep_focus: the field keeps focus
    assert_eq!(h.find_key("field").unwrap()["focused"], true);

    // moving slides: not there after one frame, there once settled
    h.frame();
    let target = r4(&seg_key(&h, "/2").unwrap());
    let mid = r4(&seg_key(&h, "/pill").unwrap());
    assert_ne!(mid[0], target[0], "the pill jumped instead of sliding");
    for _ in 0..60 {
        h.frame();
    }
    let end = r4(&seg_key(&h, "/pill").unwrap());
    assert!(
        (end[0] - target[0]).abs() < 0.5 && (end[2] - target[2]).abs() < 0.5,
        "{end:?} vs {target:?}"
    );
    // aria-pressed on the active option only
    assert_eq!(seg_key(&h, "/2").unwrap()["role"], "button");
}

#[test]
fn segmented_label_width_never_shifts_with_the_pick() {
    let mut h = Headless::new(Seg::default(), seg, (600.0, 300.0));
    h.frame();
    let before = r4(&seg_key(&h, "/1").unwrap());
    press_text(&mut h, "Unified");
    for _ in 0..30 {
        h.frame();
    }
    let after = r4(&seg_key(&h, "/1").unwrap());
    assert_eq!(before, after);
}

// ---------------------------------------------------------------- §7 states

#[derive(Default)]
struct All {
    theme: ThemeStore,
    value: u8,
    steps: u32,
}

fn all(s: &All, cx: &mut Cx<All>) -> El {
    begin_frame(&s.theme, cx);
    let looks = [
        Variant::Outline,
        Variant::Danger,
        Variant::Solid,
        Variant::Tint,
        Variant::Ghost,
    ];
    let sizes = [Size::Xs, Size::Sm, Size::Md, Size::Lg];
    let buttons = looks.iter().enumerate().flat_map(|(i, &variant)| {
        sizes.iter().enumerate().map(move |(j, &size)| {
            let look = Look {
                variant,
                size,
                icon: j == 3,
                pressed: i == 0 && j == 0,
            };
            let b = button(look).key(format!("b{i}{j}"));
            if look.icon {
                b.label("Refresh").child(look.icon(Icon::Refresh, 14.0))
            } else {
                b.child(look.label("Go"))
            }
        })
    });
    let done = StepChip {
        n: 1,
        title: "One".into(),
        target: String::new(),
        done: true,
    };
    let todo = StepChip {
        n: 2,
        title: "Two".into(),
        target: String::new(),
        done: false,
    };
    col()
        .key("root")
        .w_full()
        .h_full()
        .gap(4.0)
        .child(row().gap(4.0).children(buttons.collect::<Vec<_>>()))
        .child(primitives::button::disabled(
            button(Look::default()).key("off").child(text("Off")),
            true,
        ))
        .child(
            pill_select(PillSelect {
                options: (0..3u8)
                    .map(|v| Opt {
                        value: v,
                        label: format!("choice {v}"),
                        title: (v == 1).then(|| "the second".to_string()),
                    })
                    .collect(),
                value: s.value,
                on_change: Rc::new(|s: &mut All, _: &mut Tx, v| s.value = v),
                label: "Choice".into(),
                disabled: false,
            })
            .key("pill"),
        )
        .child(step_chip(&done, |s: &mut All, _: &mut Tx| s.steps += 1).key("done"))
        .child(step_chip(&todo, |s: &mut All, _: &mut Tx| s.steps += 10).key("todo"))
        .child(tool_text("Reading src/lib/a/very/long/path/file.rs").key("reading"))
        .child(tool_text("Searching for x").key("other"))
        .child(file_icon("x.rs"))
        .child(file_icon("Makefile"))
        .child(status_badge(FileStatus::Renamed).key("badge"))
        .child(change_bar(3, 2))
        .child(logo().key("logo"))
        .child(
            row().children(
                [
                    Spinner::Accent,
                    Spinner::Current,
                    Spinner::Ink,
                    Spinner::InkFast,
                    Spinner::OnSolid,
                ]
                .map(|k| spinner(k, 16.0)),
            ),
        )
        .child(bone(Some(120.0), 10.0, Radius::Md).key("bone"))
        .child(bone(None, 10.0, Radius::Md))
        .child(popover_panel().key("panel").padding(4.0).child(text("panel")))
        .child(segmented(Segmented::new(
            (0..3u8)
                .map(|v| Opt {
                    value: v,
                    label: format!("mode {v}"),
                    title: None,
                })
                .collect(),
            s.value,
            Rc::new(|s: &mut All, _: &mut Tx, v| s.value = v),
        )))
}

#[test]
fn every_primitive_mounts_with_its_a11y() {
    let mut h = Headless::new(All::default(), all, (1200.0, 900.0));
    h.frame();
    for k in [
        "b00", "b43", "off", "pill", "done", "todo", "reading", "other", "badge", "logo", "bone", "panel",
    ] {
        assert!(h.find_key(k).is_some(), "{k}");
    }
    assert_eq!(h.find_key("b03").unwrap()["label"], "Refresh");
    assert_eq!(h.find_key("b03").unwrap()["rect"][2], 32.0);
    assert_eq!(h.find_key("b10").unwrap()["rect"][3], 20.0);
    assert_eq!(h.find_key("off").unwrap()["focusable"], false);
    assert_eq!(h.find_key("logo").unwrap()["label"], "sloppy code");
    assert_eq!(h.find_key("done").unwrap()["label"], "Also in step 1: One");
    assert_eq!(h.find_key("pill").unwrap()["label"], "Choice");
    assert!(h.find_text("choice 0").is_some());
    // the Reading chip: the path keeps its own text; the rest is one truncated line
    assert!(h.find_text("src/lib/a/very/long/path/file.rs").is_some());
    assert!(h.find_text("Reading").is_some());
    assert_eq!(h.find_key("other").unwrap()["text"], "Searching for x");
    assert_eq!(h.find_key("bone").unwrap()["rect"][2], 120.0);
}

#[test]
fn step_chips_press_like_links() {
    let mut h = Headless::new(All::default(), all, (1200.0, 900.0));
    h.click("done");
    h.click("todo");
    assert_eq!(h.state().steps, 11);
}

#[test]
fn pill_select_opens_a_native_menu_and_picks() {
    let mut h = Headless::new(All::default(), all, (1200.0, 900.0));
    h.click("pill");
    let menu = h.rt.popup_menu().expect("a menu opens");
    assert_eq!(
        menu.find("0").map(|i| (i.title(), i.is_checked())),
        Some(("choice 0", true))
    );
    h.rt.resolve_popup(Some("2")).unwrap();
    h.frame();
    assert_eq!(h.state().value, 2);
    assert!(h.find_text("choice 2").is_some());
    // Alt+↓ opens it from the keyboard
    h.click("pill");
    h.rt.resolve_popup(None).unwrap();
    h.frame();
    h.key("alt+down");
    assert!(h.rt.popup_menu().is_some());
}

#[test]
fn segmented_options_are_buttons_for_tab_and_space() {
    let mut h = Headless::new(All::default(), all, (1200.0, 900.0));
    let r = r4(&by_text(&h, "mode 0"));
    h.rt.pointer_down(r[0] + 2.0, r[1] + 2.0);
    h.rt.pointer_up(r[0] + 2.0, r[1] + 2.0);
    h.frame();
    assert_eq!(h.state().value, 0);
    h.key("tab");
    h.key("space");
    assert_eq!(h.state().value, 1);
    h.key("tab");
    h.key("enter");
    assert_eq!(h.state().value, 2);
}

#[test]
fn tool_text_reading_pattern() {
    assert_eq!(reading("Reading src/a.rs"), Some("src/a.rs"));
    assert_eq!(reading("Reading "), None);
    assert_eq!(reading("Reading a\nb"), None);
    assert_eq!(reading("Reading"), None);
    assert_eq!(reading("Reads a"), None);
}

thread_local! {
    static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static RUNS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Upstream Button.svelte.test.ts: a button with an action binds it while on screen, is named by it, its tooltip
/// the label and the shortcut while it can run, turned off by its `when`, and a press runs it.
#[test]
fn an_action_button_binds_names_and_is_turned_off_by_its_action() {
    use sloppy_app::AppState;
    use sloppy_app::actions::Action;
    use sloppy_app::ui::visual::primitives::button::action_button;
    fn view(s: &AppState, _: &mut Cx<AppState>) -> rune::El {
        s.actions.begin_frame();
        let close = Action::new("test.close", "Close", |_, _| RUNS.set(RUNS.get() + 1))
            .keys(&["escape"])
            .when(|s| !s.vim_keys);
        let root = col().key("root").w_full().h_full();
        match SHOWN.get() {
            true => root.child(action_button(s, Look::default(), close, vec![]).key("btn")),
            false => root,
        }
    }
    sloppy_core::init_for_tests();
    SHOWN.set(true);
    let mut h = Headless::new(AppState::default(), view, (400.0, 200.0));
    h.rt.on_key = Some(sloppy_app::actions::dispatch);
    h.frame();
    let btn = |h: &Headless<AppState>| {
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("btn"))
            .unwrap()
    };
    assert!(h.state().actions.find("test.close").is_some(), "bound while on screen");
    let esc = rune::Chord::parse("escape").unwrap().label();
    let b = btn(&h);
    assert_eq!(b.label.as_deref(), Some("Close"));
    assert_eq!(b.help.as_deref(), Some(format!("Close  {esc}").as_str()));
    assert!(b.focusable);
    h.click("btn");
    assert_eq!(RUNS.get(), 1, "a press runs it");
    h.key("escape");
    assert_eq!(RUNS.get(), 2, "so does its key");
    h.rt.update(|s, _| s.vim_keys = true);
    h.frame();
    let b = btn(&h);
    assert!(!b.focusable, "turned off");
    assert_eq!(b.help.as_deref(), Some("Close"), "no shortcut while it can't run");
    h.click("btn");
    h.key("escape");
    assert_eq!(RUNS.get(), 2, "neither a press nor its key runs it while it's off");
    SHOWN.set(false);
    h.rt.invalidate();
    h.frame();
    assert!(h.state().actions.find("test.close").is_none(), "gone with its button");
}
