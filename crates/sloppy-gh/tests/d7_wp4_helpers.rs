//! owner: D7-WP4 — 70 §9.9 (comment.test), §9.10 (marks.test)

use sloppy_core::types::{DiffFile, Layout, LineSpan, ReviewThread, Side, Suggestion};
use sloppy_diff::parse_diff;
use sloppy_gh::{About, comment_on, place_threads, suggestion_for, where_};

const DIFF: &str = "diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -1,3 +1,4 @@\n a\n-b\n+B\n c\n+x\n";

fn files() -> Vec<DiffFile> {
    parse_diff(DIFF)
}

fn span(hunk: &str, start: u32, end: u32) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start,
        end,
        side: None,
    }
}

fn review(side: Side, line: Option<u32>, start_line: Option<u32>) -> Option<Suggestion> {
    Some(Suggestion::Review {
        path: "f.ts".into(),
        side,
        line,
        start_line,
        body: "hm".into(),
    })
}

#[test]
fn comment_on_table() {
    let files = files();
    let h = files[0].hunks[0].id.clone();
    let on = |about: About| comment_on(&files, &about, "hm");
    let span_of = |s| About {
        span: Some(s),
        path: None,
    };
    assert_eq!(on(span_of(span(&h, 2, 4))), review(Side::New, Some(4), Some(2)));
    assert_eq!(on(span_of(span(&h, 1, 1))), review(Side::Old, Some(2), None));
    assert_eq!(on(span_of(span(&h, 2, 2))), review(Side::New, Some(2), None));
    assert_eq!(
        on(About {
            span: None,
            path: Some("f.ts".into())
        }),
        review(Side::New, None, None)
    );
    assert_eq!(on(About::default()), None);
    assert_eq!(on(span_of(span("gone", 0, 0))), None);
}

#[test]
fn suggestion_for_table() {
    let files = files();
    let h = files[0].hunks[0].id.clone();
    assert_eq!(
        suggestion_for(&files, &span(&h, 1, 3)).as_deref(),
        Some("```suggestion\nB\nc\n```")
    );
    assert_eq!(suggestion_for(&files, &span(&h, 1, 1)), None);
}

#[test]
fn suggestion_fence_outgrows_backticks() {
    let files = parse_diff("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+x ```` y\n");
    let h = files[0].hunks[0].id.clone();
    let got = suggestion_for(&files, &span(&h, 1, 1)).unwrap();
    assert!(
        got.starts_with("`````suggestion\n") && got.ends_with("\n`````"),
        "{got}"
    );
}

fn thread(f: impl FnOnce(&mut ReviewThread)) -> ReviewThread {
    let mut t = ReviewThread {
        id: "T".into(),
        path: "f.ts".into(),
        file: false,
        line: Some(2),
        start_line: None,
        side: Side::New,
        is_resolved: false,
        is_outdated: false,
        can_resolve: false,
        diff_hunk: String::new(),
        comments: vec![],
    };
    f(&mut t);
    t
}

#[test]
fn place_threads_table() {
    let files = files();
    let file = &files[0];
    let h = file.hunks[0].id.clone();
    let place = |threads: &[ReviewThread], layout| place_threads(file, &file.hunks, threads, layout);

    let t = thread(|t| (t.line, t.start_line) = (Some(4), Some(2)));
    let p = place(std::slice::from_ref(&t), Layout::Unified);
    assert_eq!(
        p.marks.keys().collect::<Vec<_>>(),
        [&format!("{h}:2"), &format!("{h}:3"), &format!("{h}:4")]
    );
    let m = &p.marks[&format!("{h}:2")];
    assert!(m.first && !m.last && m.threads.is_empty());
    let m = &p.marks[&format!("{h}:4")];
    assert!(!m.first && m.last && m.threads == [t]);
    assert!(p.unplaced.is_empty());

    let old = thread(|t| (t.side, t.line) = (Side::Old, Some(2)));
    let p = place(&[old], Layout::Split);
    assert_eq!(p.marks.keys().collect::<Vec<_>>(), [&format!("{h}:1:old")]);

    let a = thread(|t| t.id = "A".into());
    let b = thread(|t| (t.id, t.line, t.start_line) = ("B".into(), Some(4), Some(2)));
    let p = place(&[a.clone(), b.clone()], Layout::Unified);
    let m = &p.marks[&format!("{h}:2")];
    assert_eq!((&m.ids[..], &m.threads[..]), (&["A".into(), "B".into()][..], &[a][..]));
    let m = &p.marks[&format!("{h}:4")];
    assert_eq!((&m.ids[..], &m.threads[..]), (&["B".into()][..], &[b][..]));

    let gone = [
        thread(|t| (t.id, t.is_outdated) = ("old".into(), true)),
        thread(|t| (t.id, t.file, t.line) = ("file".into(), true, None)),
        thread(|t| (t.id, t.line) = ("off".into(), Some(40))),
        thread(|t| (t.id, t.path) = ("other".into(), "g.ts".into())),
    ];
    let p = place(&gone, Layout::Unified);
    assert!(p.marks.is_empty());
    assert_eq!(
        p.unplaced.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["old", "file", "off"]
    );

    let p = place_threads(file, &[], &[thread(|_| {})], Layout::Unified);
    assert!(p.marks.is_empty() && p.unplaced.is_empty());
}

#[test]
fn where_names_the_file_and_line() {
    let t = thread(|t| (t.path, t.line) = ("a/b/index.js".into(), Some(281)));
    assert_eq!(where_(&t), "index.js:281");
    assert_eq!(
        where_(&ReviewThread {
            file: true,
            ..t.clone()
        }),
        "index.js"
    );
    assert_eq!(where_(&ReviewThread { line: None, ..t }), "index.js");
}
