//! owner: D8-WP7 — 80 §7.6 R107: the terminal widget alone, on the fake shell (a prompt, then an echo of
//! what's typed; `fake::typed` is what reached it).

use std::rc::Rc;

use rune::{Cx, El, col};
use sloppy_agents::fake;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::agents::terminal_view::terminal_view;

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    col()
        .size(800.0, 400.0)
        .child(terminal_view(s, cx, fake::TERMINAL, Rc::new(|_, _| {})))
}

fn settle(h: &mut Headless<AppState>) {
    for _ in 0..4 {
        h.settle();
        for _ in 0..5 {
            h.frame();
        }
    }
}

fn line(h: &Headless<AppState>) -> String {
    let texts = h.rt.elements().into_iter().filter_map(|e| e.text);
    texts.collect::<String>().trim_end().to_owned()
}

/// One test: the fake shell is one per process.
#[test]
fn the_shell_draws_and_every_key_but_a_cmd_chord_is_its() {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let mut h = Headless::new(AppState::default(), view, (800.0, 400.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    settle(&mut h);
    assert_eq!(
        line(&h),
        "  ~/repo \u{f418} main $",
        "the prompt and its icon; the box, the blocks and the arrow are drawn, not text"
    );
    let cursor = h.find_key("terminal/cursor").expect("a cursor");
    let grid = h.find_key("terminal/grid").expect("the grid");
    assert_eq!(grid["rect"][3], 400.0, "25 rows of 16: {grid}");
    assert!(cursor["rect"][0].as_f64().unwrap() > 10.0, "after the prompt: {cursor}");

    h.click("terminal");
    fake::typed();
    let sent = |h: &mut Headless<AppState>, chord: &str| {
        h.key(chord);
        fake::typed()
    };
    h.type_text("ls");
    assert_eq!(fake::typed(), b"ls");
    settle(&mut h);
    assert!(line(&h).ends_with("main $ ls"), "the echo is drawn: {}", line(&h));
    assert_eq!(sent(&mut h, "tab"), b"\t", "Tab completes, it doesn't move focus");
    assert_eq!(sent(&mut h, "shift+tab"), b"\x1b[Z");
    assert_eq!(sent(&mut h, "ctrl+c"), b"\x03");
    assert_eq!(sent(&mut h, "escape"), b"\x1b");
    assert_eq!(sent(&mut h, "up"), b"\x1b[A");
    assert_eq!(sent(&mut h, "enter"), b"\r");
    assert_eq!(sent(&mut h, "backspace"), b"\x7f");
    assert_eq!(sent(&mut h, "cmd+k"), b"", "the app's");
    assert_eq!(sent(&mut h, "x"), b"x", "and it still has the keyboard");
    // ⌃J's way in, which can't focus the terminal (Rune focuses only fields from code): nothing has the focus, and
    // the window hands the shell every key without ⌘, Escape too
    h.rt.on_key = Some(sloppy_app::ui::shell::router::window_key);
    h.rt.update(|s, tx| {
        sloppy_app::ui::agents::terminal_panel::enter().run(s, tx);
    });
    h.frame();
    assert_eq!(sent(&mut h, "z"), b"z");
    assert_eq!(sent(&mut h, "escape"), b"\x1b", "Escape is the shell's there");
}
