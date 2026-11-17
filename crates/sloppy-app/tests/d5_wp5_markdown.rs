//! D5-WP5 goldens: 50 §9.7a (the shared Markdown widget and its pre-pass) and the StreamText states (§6.8 R95).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{Cx, El, Tx, col};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat::stream_text::{self, StreamText, StreamTextState};
use sloppy_app::ui::chat::{MarkdownOpts, markdown, model_markdown};

// ---- the pre-pass as a string -------------------------------------------------------------------------

#[test]
fn model_markdown_goldens() {
    let rows: &[(&str, &str, &str)] = &[
        ("M1", "<img src=x onerror=alert(1)>", "&lt;img src=x onerror=alert(1)>"),
        (
            "M2",
            "![p](https://evil.example/?q=1)",
            "\\![p](https://evil.example/?q=1)",
        ),
        ("M3", "[docs](https://svelte.dev)", "[docs](https://svelte.dev)"),
        ("M4", "```ts\nconst a = \"<b>\";\n```", "```ts\nconst a = \"<b>\";\n```"),
        ("M5", "```nope\n<b>\n```", "```nope\n<b>\n```"),
        // golden corrections (gaps/D5-WP5.md): markdown-it shows an unsafe link as its source text
        ("M6", "[x](javascript:alert(1))", "\\[x](javascript:alert(1))"),
        ("M7", "[x](JAVASCRIPT: alert(1))", "[x](JAVASCRIPT: alert(1))"),
        ("M8", "[p](data:image/png;base64,AA)", "[p](data:image/png;base64,AA)"),
        ("M9", "see https://x.dev/a. ok", "see <https://x.dev/a>. ok"),
        // golden correction: an autolink shows its href, so `www.` becomes a link labelled as written
        ("M10", "go to www.x.dev", "go to [www.x.dev](http://www.x.dev)"),
        ("M11", "`https://x.dev` and `<b>`", "`https://x.dev` and `<b>`"),
        ("M12", "a <https://x.dev> b", "a <https://x.dev> b"),
    ];
    for (id, input, want) in rows {
        assert_eq!(model_markdown(input), *want, "{id}");
    }
}

#[test]
fn model_markdown_more_rules() {
    let rows: &[(&str, &str)] = &[
        // inline HTML in a paragraph, and an HTML block
        ("a <b>bold</b> c", "a &lt;b>bold&lt;/b> c"),
        ("<div>\nE\n</div>", "&lt;div>\nE\n&lt;/div>"),
        // an unsafe image is a literal `!` and its source
        ("![p](javascript:alert(1))", "\\!\\[p](javascript:alert(1))"),
        ("a <javascript:alert(1)> b", "a \\<javascript:alert(1)> b"),
        ("[p](data:text/html;base64,AA)", "\\[p](data:text/html;base64,AA)"),
        ("[p](  vbscript:x)", "\\[p](  vbscript:x)"),
        (
            "[x][r]\n\n[r]: file:///etc/passwd",
            "\\[x]\\[r]\n\n[r]: file:///etc/passwd",
        ),
        // e-mails, and nothing inside links or code
        ("mail me@x.dev now", "mail <me@x.dev> now"),
        ("[https://a.dev](https://b.dev)", "[https://a.dev](https://b.dev)"),
        ("    https://x.dev indented code", "    https://x.dev indented code"),
        ("```\n<b> https://x.dev\n```", "```\n<b> https://x.dev\n```"),
        ("**https://x.dev/a_b** ok", "**<https://x.dev/a_b>** ok"),
        (
            "| a |\n|---|\n| www.x.dev |",
            "| a |\n|---|\n| [www.x.dev](http://www.x.dev) |",
        ),
    ];
    for (input, want) in rows {
        assert_eq!(model_markdown(input), *want, "{input:?}");
    }
}

// ---- rendered, headless ---------------------------------------------------------------------------------

thread_local! {
    static SRC: RefCell<(String, bool)> = const { RefCell::new((String::new(), false)) };
    static IMAGE_CALLS: Cell<usize> = const { Cell::new(0) };
    static HIGHLIGHT: Cell<bool> = const { Cell::new(false) };
}

fn md_view(_: &AppState, _: &mut Cx<AppState>) -> El {
    let (src, pre) = SRC.with_borrow(|s| s.clone());
    let src = if pre { model_markdown(&src) } else { src };
    let images: Rc<dyn Fn(&str) -> Option<rune::Image>> = Rc::new(|_| {
        IMAGE_CALLS.set(IMAGE_CALLS.get() + 1);
        None
    });
    col().w_full().padding(10.0).child(markdown(
        &src,
        MarkdownOpts {
            selectable: true,
            highlight: HIGHLIGHT.get(),
            images: Some(images),
            ..Default::default()
        },
    ))
}

fn render(src: &str, pre: bool) -> Headless<AppState> {
    SRC.set((src.into(), pre));
    IMAGE_CALLS.set(0);
    Headless::new(AppState::default(), md_view, (600.0, 400.0))
}

fn texts(h: &Headless<AppState>) -> String {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn roles(h: &Headless<AppState>, role: &str) -> Vec<serde_json::Value> {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["role"] == role)
        .cloned()
        .collect()
}

#[test]
fn m1_raw_html_shows_as_text() {
    let h = render("<img src=x onerror=alert(1)>", true);
    assert!(texts(&h).contains("<img src=x onerror=alert(1)>"), "{}", texts(&h));
    assert!(roles(&h, "image").is_empty());
    assert_eq!(IMAGE_CALLS.get(), 0);
}

#[test]
fn m2_an_image_is_a_bang_and_a_link() {
    let h = render("![p](https://evil.example/?q=1)", true);
    assert!(roles(&h, "image").is_empty());
    assert_eq!(IMAGE_CALLS.get(), 0);
    let link = h
        .find_key("https://evil.example/?q=1")
        .expect("a link to the image source");
    assert_eq!(
        (link["role"].as_str(), link["label"].as_str()),
        (Some("link"), Some("p"))
    );
    assert!(texts(&h).contains('!'), "{}", texts(&h));
}

#[test]
fn m3_a_link_opens_the_browser() {
    let mut h = render("[docs](https://svelte.dev)", true);
    let link = h.find_key("https://svelte.dev").expect("link");
    assert_eq!(link["label"], "docs");
    h.click("https://svelte.dev");
    assert_eq!(h.rt.take_url_requests(), ["https://svelte.dev"]);
}

#[test]
fn m5_unknown_fence_is_plain_code() {
    let h = render("```nope\n<b>\n```", true);
    assert!(texts(&h).contains("<b>"), "{}", texts(&h));
}

#[test]
fn m6_unsafe_link_is_text() {
    let h = render("[x](javascript:alert(1))", true);
    assert!(roles(&h, "link").is_empty());
    assert!(texts(&h).contains("[x](javascript:alert(1))"), "{}", texts(&h));
}

#[test]
fn m9_m10_linkify_through_the_pre_pass_only() {
    let h = render("see https://x.dev/a. ok and www.x.dev", true);
    assert_eq!(h.find_key("https://x.dev/a").unwrap()["label"], "https://x.dev/a");
    assert_eq!(h.find_key("http://www.x.dev").unwrap()["label"], "www.x.dev");
    // D7 skips the pre-pass: kit's own autolinker is off, so a bare URL stays text
    let h = render("see https://x.dev/a. ok", false);
    assert!(roles(&h, "link").is_empty());
}

#[test]
fn strike_and_read_only_tasks() {
    let h = render("~~gone~~ kept\n\n- [ ] open\n- [x] done", true);
    let boxes = roles(&h, "checkbox");
    assert_eq!(boxes.len(), 2);
    assert!(boxes.iter().all(|b| b["focusable"] == false));
}

#[test]
fn m4_fence_highlights_through_d3a() {
    let found = sloppy_app::ui::chat::markdown::fence_highlights(Some("ts"), "const a = \"<b>\";\n");
    assert!(
        found.iter().any(|(r, _)| *r == (0..5)),
        "`const` is a keyword token: {found:?}"
    );
    HIGHLIGHT.set(true);
    let h = render("```ts\nconst a = \"<b>\";\n```", true);
    HIGHLIGHT.set(false);
    assert!(texts(&h).contains("\"<b>\""), "{}", texts(&h));
}

#[test]
fn no_grammar_no_colour() {
    assert!(sloppy_app::ui::chat::markdown::fence_highlights(None, "x").is_empty());
}

// ---- StreamText ------------------------------------------------------------------------------------------

thread_local! {
    static ST: Cell<*mut StreamTextState> = Cell::new(Box::leak(Box::default()));
    static PROPS: RefCell<StreamText> = RefCell::new(StreamText::default());
}

fn st(_: &mut AppState) -> &mut StreamTextState {
    // SAFETY: one leaked state per test thread, only reached from that thread's handlers.
    unsafe { &mut *ST.get() }
}

fn st_view(_: &AppState, _: &mut Cx<AppState>) -> El {
    // SAFETY: as in `st`; the view only reads.
    let state = unsafe { &*ST.get() };
    col()
        .w_full()
        .child(stream_text::stream_text(state, st, PROPS.with_borrow(Clone::clone)))
}

fn poll(s: &mut AppState, clock: f64, tx: &mut Tx) -> bool {
    stream_text::poll(s, clock, false, tx)
}

fn poll_reduced(s: &mut AppState, clock: f64, tx: &mut Tx) -> bool {
    stream_text::poll(s, clock, true, tx)
}

fn mount(p: StreamText, reduced: bool) -> Headless<AppState> {
    ST.set(Box::leak(Box::default()));
    PROPS.set(p);
    let mut h = Headless::new(AppState::default(), st_view, (600.0, 400.0));
    h.rt.poll = Some(if reduced { poll_reduced } else { poll });
    h
}

fn state() -> StreamTextState {
    unsafe { (*ST.get()).clone() }
}

fn props_now(h: &mut Headless<AppState>, p: StreamText) {
    PROPS.set(p);
    // what an owner's update does: any state change re-runs the view
    h.rt.update(|s: &mut AppState, _| s.vim_keys = !s.vim_keys);
    h.frame();
}

#[test]
fn loaded_answer_shows_display_at_once() {
    let p = StreamText {
        text: "Whole answer\n\n```suggestion\nx\n```".into(),
        display: Some("Whole answer".into()),
        ..Default::default()
    };
    let h = mount(p.clone(), false);
    assert!(state().settled(&p));
    let all = texts(&h);
    assert!(all.contains("Whole answer") && !all.contains('x'), "{all}");
}

#[test]
fn streaming_reveals_word_by_word_then_settles() {
    let text = "Alpha beta gamma delta epsilon zeta eta theta iota kappa ";
    let mut p = StreamText {
        text: text.into(),
        streaming: true,
        display: Some("DISPLAY".into()),
        ..Default::default()
    };
    let mut h = mount(p.clone(), false);
    for _ in 0..10 {
        h.frame();
    }
    let early = state();
    let shown = early.shown();
    assert!(shown > 0 && shown < text.len(), "{shown}");
    assert!(!early.settled(&p));
    assert!(!texts(&h).contains("kappa"));
    // the frames keep coming while the reveal is behind, without any state change from outside
    for _ in 0..120 {
        h.frame();
    }
    assert_eq!(state().shown(), text.len());
    assert!(texts(&h).contains("kappa"));
    assert!(!state().settled(&p), "still streaming");
    // the stream ends: 240 ms later it settles and shows `display`
    p.streaming = false;
    props_now(&mut h, p.clone());
    for _ in 0..10 {
        h.frame();
    }
    assert!(!state().settled(&p), "the fade is 240 ms");
    for _ in 0..10 {
        h.frame();
    }
    assert!(state().settled(&p));
    assert!(texts(&h).contains("DISPLAY"), "{}", texts(&h));
}

#[test]
fn text_arriving_while_idle_restarts_the_frames() {
    let mut p = StreamText {
        text: "One two ".into(),
        streaming: true,
        ..Default::default()
    };
    let mut h = mount(p.clone(), false);
    for _ in 0..60 {
        h.frame();
    }
    assert_eq!(state().shown(), "One two ".len());
    p.text.push_str("three four five ");
    props_now(&mut h, p.clone());
    for _ in 0..60 {
        h.frame();
    }
    assert_eq!(state().shown(), p.text.len());
}

#[test]
fn fresh_complete_answer_still_reveals() {
    let p = StreamText {
        text: "Short and done ".into(),
        fresh: true,
        ..Default::default()
    };
    let mut h = mount(p.clone(), false);
    assert!(!state().settled(&p));
    for _ in 0..40 {
        h.frame();
    }
    assert!(state().settled(&p));
}

#[test]
fn reduced_motion_shows_at_once_and_settles_without_the_fade() {
    let p = StreamText {
        text: "All of it now ".into(),
        fresh: true,
        ..Default::default()
    };
    let mut h = mount(p.clone(), true);
    for _ in 0..3 {
        h.frame();
    }
    assert!(state().settled(&p));
}

/// The answer as it's written and the answer all in are the same elements: nothing leaves and nothing comes in
/// when it settles, so nothing fades out and in (a flicker, at the 240 ms the swap takes).
#[test]
fn settling_swaps_nothing_out() {
    use sloppy_app::ui::chat::refs::AnswerRefs;
    let text = "See `src/a.ts:6` here.\n\n```ts\nconst a = 1;\n```\n\nThen a second paragraph of it. ";
    let refs = AnswerRefs::new(&AppState::default(), "t/1".into(), None, Default::default());
    let mut p = StreamText {
        text: text.into(),
        streaming: true,
        refs: Some(refs),
        ..Default::default()
    };
    let mut h = mount(p.clone(), false);
    for _ in 0..240 {
        h.frame();
    }
    assert_eq!(state().shown(), text.len());
    p.streaming = false;
    props_now(&mut h, p.clone());
    let mut settled_at = None;
    for n in 0..60 {
        h.frame();
        settled_at = settled_at.or(state().settled(&p).then_some(n));
        for e in h.rt.elements() {
            // the 0×0 kicker that restarts the frames comes and goes, and paints nothing
            if e.key.as_deref().is_some_and(|k| k.contains("stream-kick-")) {
                continue;
            }
            assert!(!e.exiting, "frame {n}: {} is leaving", e.path);
            assert!(e.opacity > 0.99, "frame {n}: {} is at {}", e.path, e.opacity);
        }
    }
    assert!(settled_at.is_some(), "it settled");
}
