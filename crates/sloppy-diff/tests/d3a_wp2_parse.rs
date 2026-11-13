//! owner: D3a-WP2 — 30 §9.3 T-PARSE-1..25

use sloppy_core::types::{DiffFile, FileStatus, LineKind};
use sloppy_diff::parse_diff;

const D: &str = "diff --git ";

fn one(patch: &str) -> DiffFile {
    let files = parse_diff(patch);
    assert_eq!(files.len(), 1, "{files:?}");
    files.into_iter().next().unwrap()
}

fn ids(f: &DiffFile) -> Vec<&str> {
    f.hunks.iter().map(|h| h.id.as_str()).collect()
}

/// `(kind, text, old, new)` per line of hunk `h`
fn lines(f: &DiffFile, h: usize) -> Vec<(LineKind, &str, Option<u32>, Option<u32>)> {
    f.hunks[h]
        .lines
        .iter()
        .map(|l| (l.kind, l.text.as_str(), l.old, l.new))
        .collect()
}

use LineKind::{Add, Ctx, Del};

#[test]
fn t_parse_1_rename_without_changes() {
    let f = one(&format!(
        "{D}a/old.ts b/new.ts\nsimilarity index 100%\nrename from old.ts\nrename to new.ts\n"
    ));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Renamed, "old.ts", "new.ts")
    );
}

#[test]
fn t_parse_2_binary_path_with_b_slash() {
    let f = one(&format!(
        "{D}a/dir b/img.bin b/dir b/img.bin\nindex 1..2 100644\nBinary files a/dir b/img.bin and b/dir b/img.bin differ\n"
    ));
    assert!(f.binary);
    assert_eq!(
        (f.old_path.as_str(), f.new_path.as_str()),
        ("dir b/img.bin", "dir b/img.bin")
    );
}

#[test]
fn t_parse_3_quoted_paths() {
    let files = parse_diff(&format!(
        "{D}\"a/quo\\\"te.bin\" \"b/quo\\\"te.bin\"\nBinary files differ\n{D}\"a/caf\\303\\251.txt\" \"b/caf\\303\\251.txt\"\nold mode 100644\nnew mode 100755\n"
    ));
    let paths: Vec<_> = files.iter().map(|f| f.new_path.as_str()).collect();
    assert_eq!(paths, ["café.txt", "quo\"te.bin"]);
}

#[test]
fn t_parse_4_deleted_and_new_empty() {
    let files = parse_diff(&format!(
        "{D}a/gone.ts b/gone.ts\ndeleted file mode 100644\n--- a/gone.ts\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n{D}a/empty.txt b/empty.txt\nnew file mode 100644\n"
    ));
    let (added, gone) = (&files[0], &files[1]);
    assert_eq!(
        (added.new_path.as_str(), added.status, added.hunks.len()),
        ("empty.txt", FileStatus::Added, 0)
    );
    assert_eq!(
        (
            gone.status,
            gone.old_path.as_str(),
            gone.new_path.as_str(),
            gone.deletions
        ),
        (FileStatus::Deleted, "gone.ts", "gone.ts", 1)
    );
}

#[test]
fn t_parse_5_tree_order_and_ids() {
    let patch: String = ["src/app.ts", "src/lib/b.ts", "README.md", "src/lib/a.ts"]
        .iter()
        .map(|p| format!("{D}a/{p} b/{p}\nBinary files differ\n"))
        .collect();
    let got: Vec<_> = parse_diff(&patch).into_iter().map(|f| (f.id, f.new_path)).collect();
    let want = [
        ("file-0", "src/lib/a.ts"),
        ("file-1", "src/lib/b.ts"),
        ("file-2", "src/app.ts"),
        ("file-3", "README.md"),
    ];
    assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())));
}

#[test]
fn t_parse_6_removed_line_like_header() {
    let f = one(&format!(
        "{D}a/f.md b/f.md\n--- a/f.md\n+++ b/f.md\n@@ -1,2 +1 @@\n--- a/not-a-header\n kept\n"
    ));
    assert_eq!(
        lines(&f, 0),
        [
            (Del, "-- a/not-a-header", Some(1), None),
            (Ctx, "kept", Some(2), Some(1))
        ]
    );
}

#[test]
fn t_parse_7_no_newline() {
    let f = one(&format!(
        "{D}a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+b\n"
    ));
    let got: Vec<_> = f.hunks[0].lines.iter().map(|l| (l.kind, l.no_newline)).collect();
    assert_eq!(got, [(Del, true), (Add, false)]);
}

#[test]
fn t_parse_8_ids_survive_shifts() {
    let patch = |s: u32| {
        format!(
            "{D}a/f b/f\n--- a/f\n+++ b/f\n@@ -{s},1 +{s},1 @@\n-x\n+y\n@@ -{t},1 +{t},1 @@\n-x\n+y\n",
            t = s + 10
        )
    };
    let (a, b) = (one(&patch(1)), one(&patch(40)));
    assert_eq!(ids(&a), ids(&b));
    assert_eq!(a.hunks[1].id, format!("{}-2", a.hunks[0].id));
    assert_eq!(ids(&a), ["h17ge0pr", "h17ge0pr-2"]);
}

#[test]
fn t_parse_9_id() {
    let f = one(&format!(
        "{D}a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -1,4 +1,5 @@\n a\n-b\n+B\n c\n+x\n d\n"
    ));
    assert_eq!(ids(&f), ["h0e3coh5"]);
}

#[test]
fn t_parse_10_utf16_hashing() {
    let f = one(&format!(
        "{D}a/café.ts b/café.ts\n--- a/café.ts\n+++ b/café.ts\n@@ -1 +1 @@\n-é😀\n+e\n"
    ));
    assert_eq!(ids(&f), ["h1mblf6z"]);
}

#[test]
fn t_parse_11_empty_ctx_line() {
    let f = one(&format!(
        "{D}a/f b/f\n--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n\n-b\n+c\n"
    ));
    assert_eq!(
        lines(&f, 0),
        [
            (Ctx, "a", Some(1), Some(1)),
            (Ctx, "", Some(2), Some(2)),
            (Del, "b", Some(3), None),
            (Add, "c", None, Some(3))
        ]
    );
    assert_eq!(ids(&f), ["h1yaytx4"]);
}

#[test]
fn t_parse_12_rename_with_content() {
    let f = one(&format!(
        "{D}a/a.ts b/b.ts\nsimilarity index 50%\nrename from a.ts\nrename to b.ts\n--- a/a.ts\n+++ b/b.ts\n@@ -1 +1 @@\n-x\n+y\n"
    ));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Renamed, "a.ts", "b.ts")
    );
    assert_eq!((f.additions, f.deletions), (1, 1));
    assert_eq!(ids(&f), ["h1byb5tu"]);
}

#[test]
fn t_parse_13_mode_only() {
    let f = one(&format!("{D}a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n"));
    assert_eq!((f.status, f.hunks.len()), (FileStatus::Modified, 0));
}

#[test]
fn t_parse_14_untracked_with_space() {
    let f = one(&format!(
        "{D}a/new file.txt b/new file.txt\nnew file mode 100644\nindex 0000000..ce01362\n--- /dev/null\n+++ b/new file.txt\t\n@@ -0,0 +1 @@\n+hello\n"
    ));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Added, "new file.txt", "new file.txt")
    );
    let h = &f.hunks[0];
    assert_eq!((h.old_start, h.old_lines, h.new_start, h.new_lines), (0, 0, 1, 1));
    assert_eq!(ids(&f), ["h1lsc512"]);
}

#[test]
fn t_parse_15_quoted_utf8_path() {
    let f = one(&format!(
        "{D}\"a/café/q\\\"t.txt\" \"b/café/q\\\"t.txt\"\nnew file mode 100644\n--- /dev/null\n+++ \"b/café/q\\\"t.txt\"\n@@ -0,0 +1 @@\n+x\n"
    ));
    assert_eq!((f.status, f.new_path.as_str()), (FileStatus::Added, "café/q\"t.txt"));
    assert_eq!(ids(&f), ["h00zbetz"]);
}

#[test]
fn t_parse_16_quoted_rename_target() {
    let f = one(&format!(
        "{D}a/plain.txt \"b/t\\tab.txt\"\nrename from plain.txt\nrename to \"t\\tab.txt\"\n"
    ));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Renamed, "plain.txt", "t\tab.txt")
    );
}

#[test]
fn t_parse_17_git_binary_patch() {
    let f = one(&format!(
        "{D}a/b.bin b/b.bin\nindex 1234567..89abcde 100644\nGIT binary patch\nliteral 4\nLcmZ?wbhH5g0iFQG\n\nliteral 0\nHcmV?d00001\n\n"
    ));
    assert_eq!((f.binary, f.status, f.hunks.len()), (true, FileStatus::Modified, 0));
}

#[test]
fn t_parse_18_lines_before_first_file() {
    let f = one(&format!(
        "warning: x\n@@ -1 +1 @@\n-a\n+b\n{D}a/g b/g\n--- a/g\n+++ b/g\n@@ -1 +1 @@\n-a\n+b\n"
    ));
    assert_eq!(f.new_path, "g");
    assert_eq!(ids(&f), ["h00gdh9g"]);
}

#[test]
fn t_parse_19_bogus_header() {
    let f = one(&format!("{D}a/f b/f\n--- a/f\n+++ b/f\n@@ bogus @@\n"));
    assert_eq!((f.hunks.len(), f.additions, f.deletions), (0, 0, 0));
}

#[test]
fn t_parse_20_no_newline_both_sides() {
    let f = one(&format!(
        "{D}a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+b\n\\ No newline at end of file\n"
    ));
    assert!(f.hunks[0].lines.iter().all(|l| l.no_newline));
}

#[test]
fn t_parse_21_rename_path_with_b_slash() {
    let f = one(&format!("{D}a/x b/y b/z\nrename from x b/y\nrename to z\n"));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Renamed, "x b/y", "z")
    );
}

#[test]
fn t_parse_22_copy() {
    let f = one(&format!("{D}a/a b/b\nsimilarity index 100%\ncopy from a\ncopy to b\n"));
    assert_eq!(
        (f.status, f.old_path.as_str(), f.new_path.as_str()),
        (FileStatus::Copied, "a", "b")
    );
}

#[test]
fn t_parse_23_empty_old_side() {
    let f = one(&format!(
        "{D}a/w b/w\n--- a/w\n+++ b/w\n@@ -3 +3 @@\n-c\n+C\n@@ -8,0 +9 @@\n+i\n"
    ));
    assert_eq!(ids(&f), ["h046g5gx", "h03trafm"]);
    let h = &f.hunks[1];
    assert_eq!((h.old_start, h.old_lines, h.new_start, h.new_lines), (8, 0, 9, 1));
}

#[test]
fn t_parse_24_hunk_ends_at_next_file() {
    let files = parse_diff(&format!(
        "{D}a/s b/s\n--- a/s\n+++ b/s\n@@ -1,3 +1,3 @@\n a\n-b\n+c\n{D}a/t b/t\n--- a/t\n+++ b/t\n@@ -1 +1 @@\n-x\n+y\n"
    ));
    assert_eq!(
        lines(&files[0], 0),
        [
            (Ctx, "a", Some(1), Some(1)),
            (Del, "b", Some(2), None),
            (Add, "c", None, Some(2))
        ]
    );
    assert_eq!(files[1].new_path, "t");
    assert_eq!(
        lines(&files[1], 0),
        [(Del, "x", Some(1), None), (Add, "y", None, Some(1))]
    );
}

/// Deliberate deviation (S7 / Q1): the old app dropped this hunk.
#[test]
fn t_parse_25_crlf_section() {
    let f = one(&format!(
        "{D}a/f.c b/f.c\n--- a/f.c\n+++ b/f.c\n@@ -10,2 +10,2 @@ int main(void)\r\n a\r\n-b\r\n+c\r\n"
    ));
    let h = &f.hunks[0];
    assert_eq!(
        (h.header.as_str(), h.section.as_str()),
        ("@@ -10,2 +10,2 @@ int main(void)", "int main(void)")
    );
    assert_eq!((h.old_start, h.old_lines, h.new_start, h.new_lines), (10, 2, 10, 2));
    assert_eq!(
        lines(&f, 0),
        [
            (Ctx, "a\r", Some(10), Some(10)),
            (Del, "b\r", Some(11), None),
            (Add, "c\r", None, Some(11))
        ]
    );
    assert_eq!((f.additions, f.deletions), (1, 1));
    assert_eq!(ids(&f), ["h182120x"]);
}

/// NEW (S7): a CRLF header without a section was dropped by the old app too; the port keeps it.
#[test]
fn crlf_header_without_section() {
    let f = one(&format!(
        "{D}a/f.c b/f.c\n--- a/f.c\n+++ b/f.c\n@@ -10,2 +10,2 @@\r\n a\r\n-b\r\n+c\r\n"
    ));
    assert_eq!(
        (f.hunks[0].header.as_str(), f.hunks[0].section.as_str()),
        ("@@ -10,2 +10,2 @@", "")
    );
    assert_eq!(f.hunks[0].lines.len(), 3);
}
