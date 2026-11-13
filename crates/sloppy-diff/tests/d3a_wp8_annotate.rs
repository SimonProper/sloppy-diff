//! owner: D3a-WP8 — 30 §9.6 T-ANN-4..25 (hand-written patches)

use std::time::Instant;

use sloppy_core::types::{ChangeMode, DiffFile, DiffLine, FileChanges, LineKind};
use sloppy_diff::{annotate_changes, parse_diff};

/// `tokens(file, body)` of changes.test.ts: parse one file's patch and annotate it in Tokens mode.
fn tokens(file: &str, body: &str) -> DiffFile {
    let mut files = parse_diff(&format!(
        "diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n{body}"
    ));
    annotate_changes(&mut files, ChangeMode::Tokens);
    files.remove(0)
}

/// The first line of `kind` whose text contains `text`.
fn line<'a>(f: &'a DiffFile, kind: LineKind, text: &str) -> &'a DiffLine {
    f.hunks
        .iter()
        .flat_map(|h| &h.lines)
        .find(|l| l.kind == kind && l.text.contains(text))
        .unwrap_or_else(|| panic!("no {kind:?} line containing {text:?}"))
}

fn changed(f: &DiffFile) -> Vec<&DiffLine> {
    f.hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| l.kind != LineKind::Ctx)
        .collect()
}

fn novel(l: &DiffLine) -> Vec<&str> {
    l.spans
        .iter()
        .flatten()
        .map(|&(s, e)| &l.text[s as usize..e as usize])
        .collect()
}

fn fo(f: &DiffFile) -> bool {
    f.changes.expect("annotated").formatting_only
}

const DEL: LineKind = LineKind::Del;
const ADD: LineKind = LineKind::Add;

/// spans None and not reformatted: the whole line is new
fn plain(l: &DiffLine) {
    assert_eq!((l.spans.as_ref(), l.reformatted), (None, false), "{:?}", l.text);
}

/// reformatted: nothing on the line is new
fn re(l: &DiffLine) {
    assert_eq!((l.spans.as_ref(), l.reformatted), (None, true), "{:?}", l.text);
}

fn spans(l: &DiffLine, want: &[(u32, u32)]) {
    assert_eq!(l.spans.as_deref(), Some(want), "{:?}", l.text);
    assert!(!l.reformatted, "{:?}", l.text);
}

#[test]
fn t_ann_4_rewrap_is_formatting_only() {
    let f = tokens(
        "f.ts",
        "@@ -1,2 +1,3 @@\n-call(first, second);\n+call(first,\n+\tsecond);\n end();\n",
    );
    assert_eq!(f.changes, Some(FileChanges { formatting_only: true }));
    let c = changed(&f);
    assert_eq!(c.len(), 3);
    c.into_iter().for_each(re);
}

#[test]
fn t_ann_5_code_moved_past_other_code() {
    let f = tokens(
        "f.ts",
        "@@ -1,5 +1,5 @@\n-foo(a,\n+foo(\n one();\n two();\n three();\n-\tb);\n+\ta, b);\n",
    );
    assert!(!fo(&f));
    spans(line(&f, DEL, "foo(a,"), &[(4, 6)]);
    re(line(&f, ADD, "foo("));
    re(line(&f, DEL, "\tb);"));
    spans(line(&f, ADD, "\ta, b);"), &[(1, 3)]);
}

#[test]
fn t_ann_6_guard_moved_after_the_call() {
    let f = tokens(
        "f.ts",
        "@@ -1,3 +1,3 @@\n-if (!user) return;\n deleteAll(user);\n+if (!user) return;\n log();\n",
    );
    assert!(!fo(&f));
    plain(line(&f, DEL, "if (!user)"));
    plain(line(&f, ADD, "if (!user)"));
}

#[test]
fn t_ann_7_spaces_inside_a_string_count() {
    let f = tokens("f.ts", "@@ -1 +1 @@\n-const s = \"a  b\";\n+const s = \"a b\";\n");
    assert!(!fo(&f));
    spans(line(&f, DEL, "const s"), &[(12, 14)]);
    spans(line(&f, ADD, "const s"), &[(12, 13)]);
}

#[test]
fn t_ann_8_shell_words() {
    let f = tokens("f.sh", "@@ -1 +1 @@\n-rm -rf \"$DIR\"/cache\n+rm -rf \"$DIR\" /cache\n");
    assert!(!fo(&f));
    re(line(&f, DEL, "rm"));
    re(line(&f, ADD, "rm"));
}

#[test]
fn t_ann_9_plain_text_never_formatting_only() {
    let f = tokens("f.txt", "@@ -1 +1 @@\n-a - -b\n+a --b\n");
    assert!(!fo(&f));
    re(line(&f, DEL, "a"));
    re(line(&f, ADD, "a"));
}

#[test]
fn t_ann_10_python_indent_is_a_change() {
    let f = tokens("f.py", "@@ -1,3 +1,3 @@\n if cond:\n     a()\n-b()\n+    b()\n");
    assert!(!fo(&f));
    spans(line(&f, ADD, "b()"), &[(0, 4)]);
    assert_eq!(novel(line(&f, ADD, "b()")), ["    "]);
    spans(line(&f, DEL, "b()"), &[(0, 0)]);
}

#[test]
fn t_ann_11_python_new_argument() {
    let f = tokens("f.py", "@@ -1,2 +1,2 @@\n x()\n-\tb)\n+\ta, b)\n");
    spans(line(&f, ADD, "a, b"), &[(1, 3)]);
    assert_eq!(novel(line(&f, ADD, "a, b")), ["a,"]);
    re(line(&f, DEL, "b)"));
}

#[test]
fn t_ann_12_stitched_from_two_lines() {
    let f = tokens(
        "f.ts",
        "@@ -1,2 +1 @@\n-if (isAdmin(user)) allow();\n-if (isGuest(user)) deny();\n+if (isAdmin(user)) deny();\n",
    );
    let add = line(&f, ADD, "isAdmin");
    spans(add, &[(19, 26)]);
    assert_eq!(novel(add), ["deny();"]);
    spans(line(&f, DEL, "isAdmin"), &[(19, 27)]);
    spans(line(&f, DEL, "isGuest"), &[(0, 18)]);
}

#[test]
fn t_ann_13_swapped_lines() {
    let f = tokens(
        "f.ts",
        "@@ -1,2 +1,2 @@\n-const alphabetical = sortEverything(items);\n-const broadcasted = sendEverywhere(items);\n+const broadcasted = sendEverywhere(items);\n+const alphabetical = sortEverything(items);\n",
    );
    assert!(!fo(&f));
    for kind in [DEL, ADD] {
        spans(line(&f, kind, "alphabetical"), &[(6, 18), (21, 35)]);
        spans(line(&f, kind, "broadcasted"), &[(6, 17), (20, 34)]);
    }
}

#[test]
fn t_ann_14_markup_wrapped_in_a_new_element() {
    let body = [
        "@@ -1,3 +1,5 @@",
        "-<div class=\"relative my-2 {div_css}\">",
        "-    <label class=\"whitespace-nowrap\">{label}</label>",
        "+<div class=\"relative {div_css}\">",
        "+    {#if label}",
        "+        <div class=\"flex items-center gap-1 py-1\">",
        "+            <label for={id} class=\"whitespace-nowrap\">{label}</label>",
        "     <slot />",
    ]
    .join("\n")
        + "\n";
    let f = tokens("Field.svelte", &body);
    spans(line(&f, DEL, "<div"), &[(21, 26)]);
    assert_eq!(novel(line(&f, DEL, "<div")), ["my-2 "]);
    spans(line(&f, DEL, "<label"), &[(4, 5)]);
    re(line(&f, ADD, "<div class=\"relative"));
    plain(line(&f, ADD, "{#if label}"));
    spans(line(&f, ADD, "<div class=\"flex"), &[(9, 50)]);
    let label = line(&f, ADD, "<label");
    spans(label, &[(12, 13), (19, 27)]);
    assert!(novel(label).contains(&"for={id}"));
    assert!(!novel(label).concat().contains("whitespace-nowrap"));
}

#[test]
fn t_ann_15_lockfile_stays_fast() {
    let group = |i: usize| {
        [
            format!("\"pkg-{i}\": {{"),
            "\"dev\": true,".into(),
            "\"engines\": {".into(),
            "\"node\": \">=12\"".into(),
            "}".into(),
            "},".into(),
        ]
    };
    let old: Vec<String> = (0..3000).flat_map(group).collect();
    let new: Vec<String> = (1..=3000).flat_map(group).collect();
    let mut body = vec![format!("@@ -1,{} +1,{} @@", old.len(), new.len())];
    body.extend(old.iter().map(|l| format!("-{l}")));
    body.extend(new.iter().map(|l| format!("+{l}")));
    let started = Instant::now();
    let f = tokens("deps.json", &(body.join("\n") + "\n"));
    let took = started.elapsed();
    assert!(took.as_secs_f64() < 5.0, "took {took:?}");
    assert!(f.changes.is_some());
}

#[test]
fn t_ann_16_moved_block_is_a_removal_and_an_addition() {
    let func = [
        "",
        "export function describe(items: Item[]) {",
        "\treturn items.map(format).join(\", \");",
        "}",
    ];
    let mut body = vec!["@@ -1,9 +1,9 @@".to_string()];
    body.extend(func.iter().map(|l| format!("-{l}")));
    body.extend(
        ["a", "b", "c", "d", "e"]
            .iter()
            .enumerate()
            .map(|(i, v)| format!(" const {v} = {};", i + 1)),
    );
    body.extend(func.iter().map(|l| format!("+{l}")));
    let f = tokens("f.ts", &(body.join("\n") + "\n"));
    assert!(!fo(&f));
    let c = changed(&f);
    assert_eq!(c.len(), 8);
    c.into_iter().for_each(plain);
}

#[test]
fn t_ann_17_one_word_in_a_comment() {
    let f = tokens("f.ts", "@@ -1 +1 @@\n-// the quick brown fox\n+// the slow brown fox\n");
    spans(line(&f, DEL, "fox"), &[(7, 12)]);
    spans(line(&f, ADD, "fox"), &[(7, 11)]);
}

#[test]
fn t_ann_18_reindent_is_formatting_only() {
    let f = tokens("f.ts", "@@ -1 +1 @@\n-  foo(bar);\n+    foo(bar);\n");
    assert!(fo(&f));
    re(line(&f, DEL, "foo"));
    re(line(&f, ADD, "foo"));
}

#[test]
fn t_ann_19_blank_lines_settle_to_nothing() {
    let f = tokens("f.ts", "@@ -1,2 +1,2 @@\n-x = 1;\n-\n+x = 2;\n+  \n");
    spans(line(&f, DEL, "x = 1"), &[(4, 5)]);
    spans(line(&f, ADD, "x = 2"), &[(4, 5)]);
    let c = changed(&f);
    assert_eq!(c[1].text, "");
    plain(c[1]);
    plain(c[3]);
    assert_eq!(c[3].text, "  ");
}

#[test]
fn t_ann_20_everything_new() {
    let f = tokens("f.ts", "@@ -1 +1 @@\n-alpha();\n+beta;\n");
    plain(line(&f, DEL, "alpha"));
    plain(line(&f, ADD, "beta"));
}

#[test]
fn t_ann_21_generated_file_skipped() {
    let f = tokens("pnpm-lock.yaml", "@@ -1 +1 @@\n-a: 1\n+a: 2\n");
    assert_eq!(f.changes, None);
    changed(&f).into_iter().for_each(plain);
}

#[test]
fn t_ann_22_yaml_indent_is_a_change() {
    let f = tokens("f.yaml", "@@ -1 +1 @@\n-a: 1\n+  a: 1\n");
    assert!(!fo(&f));
    spans(line(&f, DEL, "a: 1"), &[(0, 0)]);
    spans(line(&f, ADD, "a: 1"), &[(0, 2)]);
}

#[test]
fn t_ann_23_json_value() {
    let f = tokens("f.json", "@@ -1 +1 @@\n-{\"a\": 1, \"b\": 2}\n+{\"a\": 1,  \"b\": 3}\n");
    spans(line(&f, DEL, "\"a\""), &[(14, 15)]);
    spans(line(&f, ADD, "\"a\""), &[(15, 16)]);
}

#[test]
fn t_ann_24_rust_type() {
    let f = tokens("f.rs", "@@ -1 +1 @@\n-let x: u32 = foo(1);\n+let x: u64 = foo(1);\n");
    spans(line(&f, DEL, "let"), &[(7, 10)]);
    spans(line(&f, ADD, "let"), &[(7, 10)]);
}

#[test]
fn t_ann_25_commas_block_merging() {
    let f = tokens("f.ts", "@@ -1 +1 @@\n-a(b, c, d, e);\n+a(x, y, z, e);\n");
    spans(line(&f, DEL, "a("), &[(2, 3), (5, 6), (8, 9)]);
    spans(line(&f, ADD, "a("), &[(2, 3), (5, 6), (8, 9)]);
}

#[test]
fn lines_mode_touches_nothing() {
    let mut files = parse_diff("diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -1 +1 @@\n-a(b);\n+a(c);\n");
    let before = files.clone();
    let summary = annotate_changes(&mut files, ChangeMode::Lines);
    assert_eq!((summary.mode, summary.formatting_only), (ChangeMode::Lines, 0));
    assert_eq!(files, before);
}

/// A whitespace run inside a multi-line string spans the line break; its span is cut at the line's end
/// (it used to run past it and panic in `settle`).
#[test]
fn multiline_string_space_stays_on_its_line() {
    let f = tokens(
        "a.ts",
        "@@ -1,2 +1,2 @@\n-const s = `a \n-  b`;\n+const s = `a \n+      b`;\n",
    );
    let first = line(&f, ADD, "const s");
    assert!(
        first
            .spans
            .iter()
            .flatten()
            .all(|&(_, e)| e as usize <= first.text.len())
    );
}
