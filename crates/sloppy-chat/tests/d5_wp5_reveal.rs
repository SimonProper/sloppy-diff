//! D5-WP5 goldens: 50 §9.7 (`reveal.test.ts`).

use sloppy_chat::{Reveal, advance, blocks, stable_length, start_reveal};

const FRAME: f64 = 1000.0 / 60.0;

fn prose(words: usize) -> String {
    (0..words).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ") + " "
}

/// Frames of the reveal over `text`, until it's idle (after the first) or `frames` ran out.
fn run(mut r: Reveal, text: &str, streaming: bool, frames: usize) -> Vec<Reveal> {
    let mut seen = Vec::new();
    for i in 0..frames {
        if i > 0 && r.idle {
            break;
        }
        r = advance(&r, text, streaming, FRAME, false);
        seen.push(r.clone());
    }
    seen
}

#[test]
fn g1_burst() {
    let text = prose(2000);
    let frames = run(start_reveal("", false), &text, true, 60);
    assert!(frames[0].shown < 20);
    for w in frames.windows(2) {
        assert!(w[1].shown - w[0].shown <= 30);
    }
    let last = frames.last().unwrap();
    assert!(last.rate > 300.0 && last.rate <= 900.0, "{}", last.rate);
    assert!(last.shown < 900);
}

#[test]
fn g2_slow_stream() {
    let text = prose(5);
    let frames = run(start_reveal("", false), &text, true, 200);
    let last = frames.last().unwrap();
    assert_eq!((last.shown, last.idle), (text.len(), true));
    assert!(frames.len() > 10);
}

#[test]
fn g3_whole_words() {
    let text = "The quick brown fox jumps over the lazy dog and keeps going";
    for r in run(start_reveal("", false), text, true, 200) {
        assert!(
            r.shown == 0 || text.as_bytes()[r.shown - 1].is_ascii_whitespace(),
            "{}",
            r.shown
        );
    }
    assert_eq!(stable_length(text), text.find("going").unwrap());
}

#[test]
fn g4_flush() {
    let text = prose(1500);
    let r = advance(&start_reveal("", false), &text, true, FRAME, false);
    let frames = run(r, &text, false, 60);
    let last = frames.last().unwrap();
    assert_eq!((last.shown, last.idle), (text.len(), true));
    assert!(frames.len() as f64 * FRAME < 400.0);
}

#[test]
fn g5_shrink() {
    let r = run(start_reveal("", false), &prose(20), true, 30).pop().unwrap();
    assert!(r.shown > 0);
    let r = advance(&r, "", true, FRAME, false);
    assert_eq!(r.shown, 0);
    let r = run(r, "Another try ", true, 100).pop().unwrap();
    assert_eq!(r.shown, "Another try ".len());
}

#[test]
fn g6_differs() {
    let r = run(start_reveal("", false), "Streamed text here ", true, 100)
        .pop()
        .unwrap();
    assert_eq!(advance(&r, "Saved text, different", false, FRAME, false).shown, 21);
}

#[test]
fn g7_loaded() {
    let text = prose(500);
    let r = start_reveal(&text, true);
    assert_eq!((r.shown, r.idle), (text.len(), true));
}

#[test]
fn g8_reduced() {
    let text = "All of this shows **but not this";
    let r = advance(&start_reveal("", false), text, true, FRAME, true);
    assert_eq!((r.shown, r.idle), ("All of this shows ".len(), true));
}

fn held(t: &str) -> &str {
    &t[..stable_length(t)]
}

#[test]
fn held_table() {
    let table = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    let with_row = format!("{table}| 3 | ");
    let rows: &[(&str, &str)] = &[
        ("Some **bold te", "Some "),
        ("Some **bold** and *ital ", "Some **bold** and "),
        ("Gone ~~old way ", "Gone "),
        ("Done **bold** here ", "Done **bold** here "),
        ("a snake_case name and 2 * 3 ", "a snake_case name and 2 * 3 "),
        ("Run `npm i ", "Run "),
        ("Run `a ** b` now ", "Run `a ** b` now "),
        ("Use ``a ` b`` or ", "Use ``a ` b`` or "),
        ("See [the docs](https://exa", "See "),
        ("See [the docs ", "See "),
        (
            "See [the docs](https://x.dev) now ",
            "See [the docs](https://x.dev) now ",
        ),
        ("An [aside] in brackets ", "An [aside] in brackets "),
        ("Code:\n``", "Code:\n"),
        ("Code:\n```ts", "Code:\n"),
        (
            "Code:\n```ts\nconst a = **1;\nconst b",
            "Code:\n```ts\nconst a = **1;\n",
        ),
        ("```\nx\n```\nAfter it ", "```\nx\n```\nAfter it "),
        ("Intro\n\n| a | b ", "Intro\n\n"),
        ("Intro\n\n| a | b |\n", "Intro\n\n"),
        ("Intro\n\n| a | b |\n|---|-", "Intro\n\n"),
        (table, table),
        (&with_row, table),
        ("a | b\nmore words ", "a | b\nmore words "),
        ("List:\n\n- ", "List:\n\n"),
        ("Title\n--", "Title\n"),
        ("Steps\n\n1.", "Steps\n\n"),
        ("A stray * star\n\nNext **para ", "A stray * star\n\nNext "),
        ("Stray **bold\n\nNext para ", "Stray **bold\n\nNext para "),
        ("- one **x\n- two ", "- one **x\n- two "),
    ];
    for (input, want) in rows {
        assert_eq!(held(input), *want, "held({input:?})");
    }
}

#[test]
fn blocks_split_at_the_top_level() {
    let text = "Para one\nstill one\n\n- a\n- b\n\n```js\nx\n```\n\n| h |\n|---|\n| 1 |";
    let split = blocks(text);
    assert_eq!(
        split,
        [
            "Para one\nstill one",
            "- a\n- b",
            "```js\nx\n```",
            "| h |\n|---|\n| 1 |"
        ]
    );
    let more = blocks(&format!("{text}\n| 2 |\n\nMore"));
    assert_eq!(more[..3], split[..3]);
}

#[test]
fn multibyte_text_stays_on_char_boundaries() {
    let text = "Größe ändert sich — schön ";
    for r in run(start_reveal("", false), text, true, 200) {
        assert!(text.is_char_boundary(r.shown));
    }
    assert_eq!(held("Ünï **bö"), "Ünï ");
}
