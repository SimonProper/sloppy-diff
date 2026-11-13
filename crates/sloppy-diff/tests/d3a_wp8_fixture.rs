//! owner: D3a-WP8 — 30 §9.6 T-ANN-1..3, T-ANN-26 (fixture runs through `sloppy_diff::testing::run`)
#![cfg(feature = "testing")]

use sloppy_core::types::{ChangeMode, ChangeSummary, DiffFile, DiffLine, FileChanges, LineKind, LineToken, TokenType};
use sloppy_diff::annotate_changes;
use sloppy_diff::testing::{novel, run};
use sloppy_git::testing::Fixture;

const FILES: [&str; 5] = [
    "src/cart.ts",
    "src/format.ts",
    "src/label.ts",
    "NOTES.txt",
    "src/util.ts",
];
const DEL: LineKind = LineKind::Del;
const ADD: LineKind = LineKind::Add;

/// The changed line of `kind` at line number `n` (old for dels, new for adds).
fn at(f: &DiffFile, kind: LineKind, n: u32) -> &DiffLine {
    f.hunks
        .iter()
        .flat_map(|h| &h.lines)
        .find(|l| l.kind == kind && if kind == DEL { l.old } else { l.new } == Some(n))
        .unwrap_or_else(|| panic!("no {kind:?} line {n} in {}", f.new_path))
}

fn plain(l: &DiffLine) {
    assert_eq!((l.spans.as_ref(), l.reformatted), (None, false), "{:?}", l.text);
}

fn re(l: &DiffLine) {
    assert_eq!((l.spans.as_ref(), l.reformatted), (None, true), "{:?}", l.text);
}

fn spans(l: &DiffLine, want: &[(u32, u32)]) {
    assert_eq!(l.spans.as_deref(), Some(want), "{:?}", l.text);
    assert!(!l.reformatted, "{:?}", l.text);
}

#[tokio::test]
async fn t_ann_1_lines_mode() {
    let fixture = Fixture::create();
    let r = run(&fixture, ChangeMode::Lines, "change").await;
    assert_eq!(
        r.summary,
        ChangeSummary {
            mode: ChangeMode::Lines,
            formatting_only: 0
        }
    );
    for path in FILES {
        let f = r.file(path);
        assert_eq!(f.changes, None, "{path}");
        for l in f.hunks.iter().flat_map(|h| &h.lines) {
            assert_eq!((l.spans.as_ref(), l.reformatted), (None, false), "{path}: {:?}", l.text);
        }
    }
}

#[tokio::test]
async fn t_ann_2_tokens_mode() {
    let fixture = Fixture::create();
    let r = run(&fixture, ChangeMode::Tokens, "change").await;
    assert_eq!(
        r.summary,
        ChangeSummary {
            mode: ChangeMode::Tokens,
            formatting_only: 1
        }
    );
    let ids: Vec<(&str, &str)> = r.files.iter().map(|f| (f.id.as_str(), f.new_path.as_str())).collect();
    assert_eq!(ids[0], ("file-0", "src/cart.ts"));

    let cart = r.file("src/cart.ts");
    assert_eq!((cart.additions, cart.deletions), (6, 6));
    assert_eq!(cart.changes, Some(FileChanges { formatting_only: false }));
    assert_eq!(cart.language.as_deref(), Some("typescript"));
    assert_eq!(cart.hunks[0].id, "h04duiz1");
    assert_eq!(cart.hunks[0].header, "@@ -1,15 +1,15 @@");
    for n in 3..=6 {
        plain(at(cart, ADD, n));
    }
    assert!(at(cart, ADD, 3).text.starts_with("export function describe"));
    spans(at(cart, DEL, 6), &[(1, 4)]);
    assert_eq!(novel(at(cart, DEL, 6)), ["qty"]);
    spans(at(cart, ADD, 10), &[(1, 9)]);
    assert_eq!(novel(at(cart, ADD, 10)), ["quantity"]);
    spans(at(cart, DEL, 10), &[(64, 67)]);
    assert_eq!(novel(r.line("src/cart.ts", DEL, "item.qty, 0")), ["qty"]);
    spans(at(cart, ADD, 14), &[(64, 72)]);
    assert_eq!(novel(r.line("src/cart.ts", ADD, "item.quantity, 0")), ["quantity"]);
    for n in 11..=14 {
        plain(at(cart, DEL, n));
    }

    let format = r.file("src/format.ts");
    assert_eq!(format.changes, Some(FileChanges { formatting_only: true }));
    assert_eq!(format.hunks[0].id, "h1ja0s2x");
    assert_eq!(format.hunks[0].header, "@@ -1 +1,2 @@");
    re(at(format, DEL, 1));
    re(at(format, ADD, 1));
    re(at(format, ADD, 2));

    let label = r.file("src/label.ts");
    assert_eq!(label.hunks[0].id, "h1hjd8c3");
    spans(r.line("src/label.ts", DEL, "count = 1"), &[(62, 63)]);
    spans(r.line("src/label.ts", ADD, "count = 2"), &[(62, 63)]);
    assert_eq!(novel(r.line("src/label.ts", DEL, "count = 1")), ["1"]);
    assert_eq!(novel(r.line("src/label.ts", ADD, "count = 2")), ["2"]);

    let util = r.file("src/util.ts");
    assert_eq!(util.changes, Some(FileChanges { formatting_only: false }));
    assert_eq!(util.hunks[0].id, "h0tqyb1y");
    assert_eq!(util.hunks[0].header, "@@ -1,3 +1,6 @@");
    re(at(util, DEL, 2));
    plain(at(util, ADD, 2));
    re(at(util, ADD, 3));
    plain(at(util, ADD, 4));
    plain(at(util, ADD, 5));

    let notes = r.file("NOTES.txt");
    assert_eq!(notes.language, None);
    assert_eq!(notes.hunks[0].id, "h07qav0z");
    re(at(notes, DEL, 1));
    re(at(notes, DEL, 2));
    spans(at(notes, ADD, 1), &[(14, 21)]);
    assert_eq!(novel(at(notes, ADD, 1)), ["(draft)"]);
    spans(at(notes, ADD, 2), &[(6, 15)]);
    assert_eq!(novel(at(notes, ADD, 2)), ["line item"]);
}

#[tokio::test]
async fn t_ann_3_overlay_keeps_syntax_tokens() {
    let fixture = Fixture::create();
    let r = run(&fixture, ChangeMode::Tokens, "change").await;
    let add = r.line("src/cart.ts", ADD, "quantity: number");
    assert!(
        add.tokens.contains(&LineToken {
            start: 1,
            end: 9,
            ty: TokenType::Property
        }),
        "{:?}",
        add.tokens
    );
    assert_eq!(add.spans.as_deref(), Some(&[(1, 9)][..]));
    assert!(!r.line("src/cart.ts", ADD, "export function describe").reformatted);
    assert!(!r.line("src/cart.ts", DEL, "export function describe").reformatted);
}

#[tokio::test]
async fn t_ann_26_lines_summary() {
    let fixture = Fixture::create();
    let mut r = run(&fixture, ChangeMode::Tokens, "change").await;
    assert_eq!(
        annotate_changes(&mut r.files, ChangeMode::Lines),
        ChangeSummary {
            mode: ChangeMode::Lines,
            formatting_only: 0
        }
    );
}

#[tokio::test]
#[should_panic(expected = "nope.ts is not in the diff")]
async fn run_result_file_panics_on_a_missing_path() {
    let fixture = Fixture::create();
    run(&fixture, ChangeMode::Lines, "change").await.file("nope.ts");
}

#[tokio::test]
#[should_panic(expected = "no add line containing \"zzz\" in src/cart.ts")]
async fn run_result_line_panics_on_a_missing_line() {
    let fixture = Fixture::create();
    run(&fixture, ChangeMode::Lines, "change")
        .await
        .line("src/cart.ts", ADD, "zzz");
}
