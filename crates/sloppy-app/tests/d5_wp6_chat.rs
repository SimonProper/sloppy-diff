//! D5-WP6: the shared chat components (50 §7.10), one Headless test per state.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{Cx, El, Tx, col, el, text};
use serde_json::Value;
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat::{
    ChatHeader, Composer, Expand, StepKind, StepProps, Steps, TurnMeta, UserMessage, Working, chat_header, composer,
    step, steps, turn_meta, user_message, worked_for, working,
};
use sloppy_core::types::Anchor;

thread_local! {
    static VIEW: RefCell<Option<Rc<dyn Fn() -> El>>> = const { RefCell::new(None) };
}

fn view(_: &AppState, _: &mut Cx<AppState>) -> El {
    let f = VIEW.with_borrow(|v| v.clone().expect("a view"));
    col().w_full().padding(10.0).child(f())
}

fn mount(f: impl Fn() -> El + 'static) -> Headless<AppState> {
    VIEW.set(Some(Rc::new(f)));
    Headless::new(AppState::default(), view, (800.0, 600.0))
}

type On = Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>;

fn counter() -> (Rc<Cell<u32>>, On) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, Some(Rc::new(move |_: &mut AppState, _: &mut Tx| m.set(m.get() + 1))))
}

fn elements(h: &Headless<AppState>) -> Vec<Value> {
    h.tree()["elements"].as_array().unwrap().clone()
}

/// What shows, leaving out elements playing their exit.
fn texts(h: &Headless<AppState>) -> Vec<String> {
    h.rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.text)
        .collect()
}

/// Re-runs the view after the test changed what it reads (as an app update would).
fn rerun(h: &mut Headless<AppState>) {
    h.updates().update(|_, _| {});
    h.frame();
}

fn has_text(h: &Headless<AppState>, s: &str) -> bool {
    texts(h).iter().any(|t| t == s)
}

fn rect(v: &Value) -> [f32; 4] {
    let r = v["rect"].as_array().unwrap();
    [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap() as f32)
}

/// Presses the centre of the first element showing exactly `s`.
fn click_text(h: &mut Headless<AppState>, s: &str) {
    let e =
        h.rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.text.as_deref() == Some(s))
            .unwrap_or_else(|| panic!("no text {s:?} in {:?}", texts(h)));
    let [x, y, w, hh] = e.rect;
    h.rt.pointer_down(x + w / 2.0, y + hh / 2.0);
    h.rt.pointer_up(x + w / 2.0, y + hh / 2.0);
    h.frame();
}

/// The element tree as `Runtime::elements` gives it, for fields `Headless::tree` leaves out.
fn info(h: &Headless<AppState>, key: &str) -> rune::ElementInfo {
    h.rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
}

fn help(h: &Headless<AppState>, key: &str) -> Option<String> {
    info(h, key).help
}

// ---- ChatHeader -----------------------------------------------------------------------------------------

#[test]
fn header_plain_heading() {
    let h = mount(|| {
        chat_header(ChatHeader {
            title: "Why is this here?".into(),
            detail: "lines 12–15".into(),
            ..Default::default()
        })
    });
    assert!(has_text(&h, "Why is this here?"));
    assert!(has_text(&h, "lines 12–15"));
    for k in [
        "chat/header/back",
        "chat/header/reveal",
        "chat/header/expand",
        "chat/header/close",
    ] {
        assert!(h.find_key(k).is_none(), "{k}");
    }
    let bar = rect(&h.find_key("chat/header").unwrap());
    assert_eq!(bar[3], 44.0);
}

#[test]
fn header_buttons_and_reveal() {
    let (back, on_back) = counter();
    let (close, on_close) = counter();
    let (reveal, on_reveal) = counter();
    let (expand, on_expand) = counter();
    let ons = RefCell::new(Some((on_back, on_close, on_reveal, on_expand)));
    let ons = Rc::new(ons);
    let mut h = mount(move || {
        let (on_back, on_close, on_reveal, on_expand) = ons.borrow().clone().unwrap();
        chat_header(ChatHeader {
            title: "src/a.ts".into(),
            detail: "line 3".into(),
            on_reveal,
            reveal_title: "Show these lines in the diff".into(),
            on_back,
            on_close,
            expand: Some(Expand {
                title: "Open it beside its lines".into(),
                on: on_expand,
                href: None,
            }),
            ..Default::default()
        })
    });
    assert_eq!(
        info(&h, "chat/header/back").label.as_deref(),
        Some("Back to all conversations")
    );
    assert_eq!(help(&h, "chat/header/back").as_deref(), Some("All conversations"));
    assert_eq!(
        info(&h, "chat/header/close").label.as_deref(),
        Some("Close the agent panel")
    );
    assert_eq!(help(&h, "chat/header/close").as_deref(), Some("Close  esc"));
    assert_eq!(
        help(&h, "chat/header/reveal").as_deref(),
        Some("Show these lines in the diff")
    );
    assert_eq!(
        info(&h, "chat/header/expand").label.as_deref(),
        Some("Open it beside its lines")
    );
    assert_eq!(
        help(&h, "chat/header/expand").as_deref(),
        Some("Open it beside its lines")
    );
    // the reveal button holds the heading
    assert!(has_text(&h, "src/a.ts"));
    for (k, n) in [
        ("chat/header/back", &back),
        ("chat/header/close", &close),
        ("chat/header/reveal", &reveal),
        ("chat/header/expand", &expand),
    ] {
        h.click(k);
        assert_eq!(n.get(), 1, "{k}");
    }
    // order: back, reveal, (spacer), expand, close
    let x = |k: &str| rect(&h.find_key(k).unwrap())[0];
    assert!(x("chat/header/back") < x("chat/header/reveal"));
    assert!(x("chat/header/reveal") < x("chat/header/expand"));
    assert!(x("chat/header/expand") < x("chat/header/close"));
}

#[test]
fn header_expand_link_children_and_actions() {
    let mut h = mount(|| {
        chat_header(ChatHeader {
            title: "hidden".into(),
            expand: Some(Expand {
                title: "Open it on the Agents page".into(),
                on: None,
                href: Some("https://example.dev/agents".into()),
            }),
            children: vec![text("Custom title")],
            actions: vec![el().key("act").size(20.0, 20.0)],
            ..Default::default()
        })
    });
    assert!(has_text(&h, "Custom title"));
    assert!(!has_text(&h, "hidden"), "children replace the title");
    assert!(h.find_key("act").is_some());
    assert_eq!(h.find_key("chat/header/expand").unwrap()["role"], "link");
    assert!(rect(&h.find_key("act").unwrap())[0] < rect(&h.find_key("chat/header/expand").unwrap())[0]);
    h.click("chat/header/expand");
    assert_eq!(h.rt.take_url_requests(), ["https://example.dev/agents"]);
}

// ---- Composer -------------------------------------------------------------------------------------------

#[test]
fn composer_empty() {
    let h = mount(|| {
        composer(Composer {
            children: vec![el().key("field").h(40.0).w_full()],
            ..Default::default()
        })
    });
    let card = rect(&h.find_key("chat/composer/card").unwrap());
    let field = rect(&h.find_key("field").unwrap());
    // ui-design (36.png): the card's one inset around the field, whose own last row holds the pickers and send
    let inset = sloppy_app::ui::chat::composer::INSET;
    assert_eq!(field[1] - card[1], inset, "the card's inset");
    assert_eq!(card[3], inset + 40.0 + inset);
    // centred column at most 768 wide (window 800 − 20 padding = 780 > 768)
    let column = rect(&h.find_key("chat/composer").unwrap());
    assert_eq!(column[2], 768.0);
    assert_eq!(card[2], 768.0 - 24.0);
}

#[test]
fn composer_filled() {
    let h = mount(|| {
        composer(Composer {
            children: vec![el().key("field").h(40.0).w_full()],
            above: Some(text("above")),
            error: Some("Couldn't send".into()),
            notices: vec![text("a notice")],
            ..Default::default()
        })
    });
    for s in ["above", "Couldn't send", "a notice"] {
        assert!(has_text(&h, s), "{s}");
    }
    let y = |s: &str| rect(&h.find_text(s).unwrap())[1];
    let card = rect(&h.find_key("chat/composer/card").unwrap());
    assert!(y("a notice") < card[1], "notices sit over the card");
    assert!(y("above") < rect(&h.find_key("field").unwrap())[1]);
    assert!(y("Couldn't send") > card[1] + card[3], "the error sits under the card");
}

#[test]
fn composer_without_column_fills_its_parent() {
    let h = mount(|| {
        composer(Composer {
            children: vec![el().key("field").h(40.0).w_full()],
            column: false,
            ..Default::default()
        })
    });
    assert!(h.find_key("chat/composer").is_none());
    assert_eq!(rect(&h.find_key("chat/composer/card").unwrap())[2], 780.0);
}

#[test]
fn composer_keys_reach_on_key() {
    let seen = Rc::new(RefCell::new(Vec::<String>::new()));
    let s2 = seen.clone();
    let mut h = mount(move || {
        let s3 = s2.clone();
        composer(Composer {
            children: vec![
                el().key("field")
                    .h(40.0)
                    .w_full()
                    .focusable(true)
                    .on_press(|_: &mut AppState| {}),
            ],
            on_key: Some(Rc::new(move |_: &mut AppState, ev: &rune::KeyEvent, _: &mut Tx| {
                s3.borrow_mut().push(format!("{:?}", ev.key));
                matches!(ev.key, rune::Key::Enter)
            })),
            ..Default::default()
        })
    });
    h.click("field");
    h.key("cmd+enter");
    assert_eq!(seen.borrow().len(), 1, "{:?}", seen.borrow());
    assert!(seen.borrow()[0].contains("Enter"));
}

#[test]
fn keys_follow_the_prefix_and_typing_sees_the_dock() {
    use sloppy_app::actions::keys::is_input;
    let typed = Rc::new(RefCell::new(Vec::<(String, bool)>::new()));
    let t2 = typed.clone();
    let mut h = mount(move || {
        let t3 = t2.clone();
        // what the page's key router asks on every key
        let probe = move |s: &mut AppState, _: &rune::KeyEvent, tx: &mut Tx| {
            t3.borrow_mut().push((
                tx.focused().unwrap_or_default().to_string(),
                tx.focused().is_some_and(is_input),
            ));
            false
        };
        let (_, on_back) = counter();
        let (_, on_back2) = counter();
        col()
            .on_key(probe)
            .child(chat_header(ChatHeader {
                key: "chat-dock/t1".into(),
                title: "a".into(),
                on_back,
                ..Default::default()
            }))
            .child(composer(Composer {
                key: "chat-dock/t1".into(),
                children: vec![
                    el().key("chat-dock/t1/field#field")
                        .h(40.0)
                        .w_full()
                        .focusable(true)
                        .on_press(|_: &mut AppState| {}),
                ],
                ..Default::default()
            }))
            // Agents mounts its own at the same time, under its prefix
            .child(chat_header(ChatHeader {
                key: "session/s1".into(),
                title: "b".into(),
                on_back: on_back2,
                ..Default::default()
            }))
            .child(composer(Composer {
                key: "session/s1".into(),
                children: vec![el().key("session/s1/field#field").h(40.0).w_full()],
                ..Default::default()
            }))
    });
    for k in [
        "chat-dock/t1/header",
        "chat-dock/t1/header/back",
        "chat-dock/t1/composer",
        "chat-dock/t1/composer/card",
        "session/s1/header/back",
        "session/s1/composer/card",
    ] {
        assert!(h.find_key(k).is_some(), "{k}");
    }
    assert!(h.find_key("chat/header").is_none());
    h.click("chat-dock/t1/field#field");
    h.key("j");
    h.click("chat-dock/t1/header/back");
    h.key("j");
    h.click("session/s1/header/back");
    h.key("j");
    assert_eq!(
        *typed.borrow(),
        [
            ("chat-dock/t1/field#field".to_string(), true),
            ("chat-dock/t1/header/back".to_string(), true),
            ("session/s1/header/back".to_string(), false),
        ]
    );
}

// ---- Steps ----------------------------------------------------------------------------------------------

fn steps_view(key: &'static str, working: bool, prefer_open: bool) -> El {
    steps(Steps {
        key: key.into(),
        summary: "Thought for 6s · read 3 files".into(),
        working,
        prefer_open,
        live: false,
        children: vec![text(format!("{key} step"))],
    })
}

#[test]
fn steps_folded_when_done() {
    let h = mount(|| steps_view("s-folded", false, false));
    assert!(has_text(&h, "Thought for 6s · read 3 files"));
    assert!(!has_text(&h, "s-folded step"));
    assert_eq!(info(&h, "s-folded").expanded, Some(false));
    assert_eq!(rect(&h.find_key("s-folded").unwrap())[3], 26.0);
}

#[test]
fn steps_open_while_working_or_preferred() {
    let h = mount(|| {
        col()
            .child(steps_view("s-working", true, false))
            .child(steps_view("s-pref", false, true))
    });
    assert!(has_text(&h, "s-working step"));
    assert!(has_text(&h, "s-pref step"));
    assert_eq!(info(&h, "s-working").expanded, Some(true));
}

#[test]
fn steps_reader_choice_sticks_per_key() {
    let working = Rc::new(Cell::new(true));
    let w = working.clone();
    let mut h = mount(move || {
        col()
            .child(steps_view("s-a", w.get(), false))
            .child(steps_view("s-b", false, false))
    });
    assert!(has_text(&h, "s-a step"));
    h.click("s-a");
    assert!(!has_text(&h, "s-a step"), "folded by the reader");
    // the run ends and starts again: the reader's choice wins
    working.set(false);
    rerun(&mut h);
    working.set(true);
    rerun(&mut h);
    assert!(!has_text(&h, "s-a step"));
    h.click("s-a");
    assert!(has_text(&h, "s-a step"));
    // the other instance is untouched
    assert!(!has_text(&h, "s-b step"));
    h.click("s-b");
    assert!(has_text(&h, "s-b step"));
}

// ---- Step -----------------------------------------------------------------------------------------------

fn tool(text_: &str) -> El {
    step(StepProps {
        kind: StepKind::Tool,
        text: text_.into(),
        ..Default::default()
    })
}

#[test]
fn step_tool_marks() {
    let h = mount(|| {
        col()
            .child(tool("Reading src/a.ts"))
            .child(tool("Searching for foo"))
            .child(tool("Looking up bar"))
            .child(tool("Ran tests"))
    });
    let t = texts(&h);
    assert_eq!(t.iter().filter(|s| *s == "◧").count(), 1, "{t:?}");
    assert_eq!(t.iter().filter(|s| *s == "⌕").count(), 2, "{t:?}");
    assert_eq!(t.iter().filter(|s| *s == "›").count(), 1, "{t:?}");
    assert!(has_text(&h, "Ran tests"));
    assert!(has_text(&h, "src/a.ts"), "Reading puts the path in a chip");
}

#[test]
fn step_latest_spins_and_failed_dots() {
    let h = mount(|| {
        col()
            .child(step(StepProps {
                text: "Reading src/a.ts".into(),
                latest: true,
                ..Default::default()
            }))
            .child(step(StepProps {
                text: "Ran tests".into(),
                failed: true,
                ..Default::default()
            }))
    });
    let t = texts(&h);
    assert!(!t.iter().any(|s| s == "◧" || s == "›"), "{t:?}");
    let spinning = h.rt.elements().into_iter().any(|e| e.loop_phase.is_some());
    assert!(spinning, "the latest step's mark turns");
}

#[test]
fn step_thinking_and_text() {
    let long: String = (1..=12).map(|i| format!("line {i}\n")).collect();
    let l2 = long.clone();
    let h = mount(move || {
        col()
            .child(step(StepProps {
                kind: StepKind::Thinking,
                text: "Considering the change".into(),
                ..Default::default()
            }))
            .child(step(StepProps {
                kind: StepKind::Thinking,
                text: l2.clone(),
                latest: true,
                ..Default::default()
            }))
            .child(step(StepProps {
                kind: StepKind::Text,
                text: "Let me look".into(),
                ..Default::default()
            }))
    });
    assert!(has_text(&h, "Considering the change"));
    assert!(has_text(&h, "Let me look"));
    // the live thought shows only its last 7 lines (12 px × 1.55)
    let all = h.rt.elements();
    let written = all.iter().find(|e| e.text.as_deref() == Some(long.as_str())).unwrap();
    let clip = written.path.rsplit_once('/').unwrap().0;
    let live = all.iter().find(|e| e.path == clip).unwrap();
    assert!((live.rect[3] - 12.0 * 1.55 * 7.0).abs() < 0.5, "{:?}", live.rect);
    let t = elements(&h).into_iter().find(|e| e["text"] == long.as_str()).unwrap();
    let tr = rect(&t);
    assert!(tr[1] + tr[3] <= live.rect[1] + live.rect[3] + 0.5, "bottom-aligned");
    assert!(tr[1] < live.rect[1], "older lines run out of the top");
}

#[test]
fn step_tool_disclosure() {
    let open = Rc::new(Cell::new(false));
    let (toggles, on_toggle) = counter();
    let o = open.clone();
    let mut h = mount(move || {
        step(StepProps {
            kind: StepKind::Tool,
            text: "Blast radius".into(),
            detail: Some(text("callers: 3")),
            open: o.get(),
            on_toggle: on_toggle.clone(),
            ..Default::default()
        })
    });
    assert!(has_text(&h, "▸"));
    assert!(!has_text(&h, "callers: 3"));
    click_text(&mut h, "Blast radius");
    assert_eq!(toggles.get(), 1);
    open.set(true);
    rerun(&mut h);
    assert!(has_text(&h, "callers: 3"));
}

// ---- TurnMeta -------------------------------------------------------------------------------------------

#[test]
fn turn_meta_parts_and_error() {
    let h = mount(|| {
        turn_meta(TurnMeta {
            key: "tm-parts".into(),
            parts: vec!["claude-opus".into(), String::new(), "12s".into(), "$0.01".into()],
            error: Some("Couldn't answer: boom".into()),
            ..Default::default()
        })
    });
    assert!(has_text(&h, "claude-opus · 12s · $0.01"));
    let err = h.find_text("Couldn't answer: boom").unwrap();
    assert_eq!(
        help(&h, err["key"].as_str().unwrap()).as_deref(),
        Some("Couldn't answer: boom")
    );
    assert!(h.find_key("tm-parts/copy").is_none(), "no Copy without copy");
    assert!(rect(&err)[0] < rect(&h.find_text("claude-opus").unwrap())[0]);
}

#[test]
fn turn_meta_copy_then_copied_for_1200ms() {
    let mut h = mount(|| {
        turn_meta(TurnMeta {
            key: "tm-copy".into(),
            parts: vec!["12s".into()],
            copy: Some("the answer".into()),
            children: vec![text("Delete")],
            ..Default::default()
        })
    });
    let board = rune::clipboard::memory();
    h.rt.use_clipboard(&board);
    assert!(has_text(&h, "Copy"));
    assert!(has_text(&h, "Delete"));
    h.click("tm-copy/copy");
    h.frame();
    assert_eq!(board.text().as_deref().map(String::as_str), Some("the answer"));
    assert!(
        h.state().diff.last_copy().is_none(),
        "I9: a non-diff copy clears the diff copy record"
    );
    assert!(has_text(&h, "Copied"));
    assert!(!sloppy_app::ui::chat::turn_meta::poll(), "not yet");
    std::thread::sleep(std::time::Duration::from_millis(1250));
    assert!(sloppy_app::ui::chat::turn_meta::poll(), "the label is due back");
    rerun(&mut h);
    assert!(has_text(&h, "Copy"));
    assert!(!has_text(&h, "Copied"));
}

// ---- UserMessage ----------------------------------------------------------------------------------------

fn anchor(label: &str, path: &str) -> Anchor {
    Anchor {
        hunk: Some("h1".into()),
        start: Some(2),
        end: Some(4),
        side: None,
        path: path.into(),
        label: label.into(),
        code: "+a".into(),
    }
}

#[test]
fn user_message_bubble_and_chips() {
    let jumped = Rc::new(RefCell::new(Vec::<String>::new()));
    let j = jumped.clone();
    let mut h = mount(move || {
        let j = j.clone();
        col()
            .child(el().key("above").h(10.0).w_full())
            .child(user_message(UserMessage {
                text: "Why **this**?".into(),
                context: vec![anchor("lines 12–15", "src/lib/a.ts")],
                on_jump: Some(Rc::new(move |_: &mut AppState, _: &mut Tx, a: &Anchor| {
                    j.borrow_mut().push(a.label.clone())
                })),
                first: false,
                images: None,
            }))
    });
    assert!(texts(&h).iter().any(|t| t.contains("this")), "{:?}", texts(&h));
    assert!(has_text(&h, "L12–15 a.ts"), "{:?}", texts(&h));
    let chip = h.find_text("L12–15 a.ts").unwrap();
    let chip_help =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("user-message/chip0/jump"))
            .unwrap()
            .help;
    assert_eq!(
        chip_help.as_deref(),
        Some("Show lines 12–15 of src/lib/a.ts in the diff")
    );
    // right-aligned, under a 26 px gap
    let above = rect(&h.find_key("above").unwrap());
    assert!(rect(&chip)[1] >= above[1] + above[3] + 26.0);
    assert!(rect(&chip)[0] > 400.0, "right-aligned");
    click_text(&mut h, "L12–15 a.ts");
    assert_eq!(*jumped.borrow(), ["lines 12–15"]);
}

#[test]
fn user_message_blank_has_no_bubble_and_first_no_margin() {
    let h = mount(|| {
        col()
            .child(el().key("above").h(10.0).w_full())
            .child(user_message(UserMessage {
                text: "  ".into(),
                context: vec![anchor("whole file", "b.rs")],
                first: true,
                ..Default::default()
            }))
    });
    assert!(h.find_key("user-message/bubble").is_none());
    let above = rect(&h.find_key("above").unwrap());
    let chip = rect(&h.find_text("b.rs").unwrap());
    assert!(chip[1] < above[1] + above[3] + 26.0, "no top margin when first");
}

// ---- Working --------------------------------------------------------------------------------------------

#[test]
fn worked_for_goldens() {
    for (ms, want) in [
        (0, "1s"),
        (999, "1s"),
        (1000, "1s"),
        (12_400, "12s"),
        (59_999, "59s"),
        (60_000, "1m 0s"),
        (125_000, "2m 5s"),
        (3_600_000, "60m 0s"),
    ] {
        assert_eq!(worked_for(ms), want, "{ms}");
    }
}

#[test]
fn working_waits_for_you() {
    let h = mount(|| {
        working(Working {
            label: "Working for 3s".into(),
            activity: None,
            children: Vec::new(),
        })
    });
    assert!(has_text(&h, "Waiting for you"));
    assert!(!has_text(&h, "Working for 3s"));
    assert!(elements(&h).iter().all(|e| e["role"] != "img"), "no orb");
}

#[test]
fn working_with_activity_and_swap() {
    let activity = Rc::new(RefCell::new(Some("Writing".to_string())));
    let a = activity.clone();
    let mut h = mount(move || {
        working(Working {
            label: "Working for 12s".into(),
            activity: a.borrow().clone(),
            children: vec![el().key("stop").size(20.0, 20.0)],
        })
    });
    assert!(has_text(&h, "Working for 12s"));
    assert!(has_text(&h, "· Writing"));
    let orb = elements(&h).into_iter().find(|e| e["role"] == "img").expect("the orb");
    assert_eq!(orb["label"], "Working: Writing");
    assert_eq!(rect(&orb)[2], 28.0, "the blob at 28 px (1548510)");
    assert!(h.find_key("stop").is_some());
    *activity.borrow_mut() = Some("Reading a.ts".into());
    rerun(&mut h);
    assert!(has_text(&h, "· Reading a.ts"));
    *activity.borrow_mut() = Some(String::new());
    rerun(&mut h);
    let orb = elements(&h).into_iter().find(|e| e["role"] == "img").unwrap();
    assert_eq!(orb["label"], "Working");
}

/// A list in a message is as wide as its lines, up to the bubble's 85%: its items grow from nothing, so a bubble
/// as wide as what's in it gave them the width of the line above (a word a line).
#[test]
fn user_message_with_a_list_is_as_wide_as_it_reads() {
    let h = mount(|| {
        user_message(UserMessage {
            text: "try it.\n\n1. it does though, it adds the clip ?\n2. it doesn't need to warn, that would be \
                   the behaviour today as well, only live in the panel and the palette and nowhere else at all"
                .into(),
            first: true,
            ..Default::default()
        })
    });
    let bubble = rect(&h.find_key("user-message/bubble").unwrap());
    assert!(
        (bubble[2] - 780.0 * 0.85).abs() < 1.0,
        "the bubble is {} wide",
        bubble[2]
    );
    assert!(bubble[3] < 120.0, "the bubble is {} tall", bubble[3]);
    assert!(
        (bubble[0] + bubble[2] - 790.0).abs() < 1.0,
        "its right edge is at {}",
        bubble[0] + bubble[2]
    );
}

/// A step finishing (its spinner gone, its output there to open) is the same line: its text isn't taken out and
/// put back, which fades out and in, and it stays where it was.
#[test]
fn step_finishing_keeps_its_line() {
    let done = Rc::new(Cell::new(false));
    let d = done.clone();
    let mut h = mount(move || {
        step(StepProps {
            text: "Bash cargo test -p sloppy-app".into(),
            latest: !d.get(),
            detail: d.get().then(col),
            ..Default::default()
        })
    });
    let line = |h: &Headless<AppState>| {
        h.rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.text.as_deref() == Some("Bash cargo test -p sloppy-app"))
            .expect("the step's text")
    };
    for _ in 0..4 {
        h.frame();
    }
    let before = line(&h).rect;
    done.set(true);
    rerun(&mut h);
    for n in 0..30 {
        let e = line(&h);
        assert!(e.opacity > 0.99, "frame {n}: the text is at {}", e.opacity);
        assert_eq!(e.rect, before, "frame {n}");
        let leaving: Vec<_> =
            h.rt.elements()
                .into_iter()
                .filter(|e| e.exiting && e.text.is_some())
                .collect();
        assert!(leaving.is_empty(), "frame {n}: {:?} is leaving", leaving[0].text);
        h.frame();
    }
}

/// The steps open and close as an accordion: what's under them moves with the lower edge of what opens, which
/// is where it will be from the first frame, and is still drawn while it closes.
#[test]
fn steps_open_as_an_accordion() {
    let mut h = mount(|| {
        col()
            .child(steps(Steps {
                key: "xp".into(),
                summary: "ran 3 commands".into(),
                children: (0..3)
                    .map(|i| {
                        step(StepProps {
                            text: format!("Bash step {i}"),
                            ..Default::default()
                        })
                    })
                    .collect(),
                ..Default::default()
            }))
            .child(text("BELOW"))
    });
    for _ in 0..4 {
        h.frame();
    }
    let below = |h: &Headless<AppState>| rect(&h.find_text("BELOW").unwrap())[1];
    let first = |h: &Headless<AppState>| {
        h.rt.elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some("Bash step 0"))
    };
    let closed = below(&h);
    h.click("xp");
    h.frame();
    let (y0, early) = (first(&h).unwrap().rect[1], below(&h));
    for _ in 0..60 {
        h.frame();
    }
    let open = below(&h);
    assert_eq!(first(&h).unwrap().rect[1], y0, "the steps don't move as they open");
    assert!(closed < early && early < open, "{closed} < {early} < {open}");
    h.click("xp");
    h.frame();
    let leaving = first(&h).expect("still drawn as it closes");
    assert!(leaving.exiting && leaving.rect[1] == y0, "{:?}", leaving.rect);
    assert!(below(&h) < open && below(&h) > closed);
    for _ in 0..60 {
        h.frame();
    }
    assert!(first(&h).is_none());
    assert_eq!(below(&h), closed);
}
