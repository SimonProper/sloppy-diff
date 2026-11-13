//! owner: D3a-WP2 — 30 §9.4 T-SPLIT-1..4, T-TREE-1..7; 31 §9 `split_path`, `is_generated`

use sloppy_core::js::locale_cmp;
use sloppy_core::types::{DiffFile, FileStatus};
use sloppy_diff::path::{display_path, is_generated, split_path};
use sloppy_diff::{TreeNode, file_tree, parse_diff, split_rows, tree_order};

fn file(path: &str, additions: u32, deletions: u32) -> DiffFile {
    DiffFile {
        id: String::new(),
        old_path: path.into(),
        new_path: path.into(),
        status: FileStatus::Modified,
        binary: false,
        hunks: vec![],
        additions,
        deletions,
        language: None,
        changes: None,
    }
}

fn deleted(path: &str, deletions: u32) -> DiffFile {
    DiffFile {
        new_path: "/dev/null".into(),
        status: FileStatus::Deleted,
        ..file(path, 0, deletions)
    }
}

/// `left|right` per row, `_` for an empty side.
fn split(body: &str) -> Vec<String> {
    let f = &parse_diff(&format!("diff --git a/f b/f\n--- a/f\n+++ b/f\n{body}"))[0];
    let h = &f.hunks[0];
    let side = |i: Option<usize>| i.map_or("_", |i| h.lines[i].text.as_str());
    split_rows(h)
        .into_iter()
        .map(|r| format!("{}|{}", side(r.left), side(r.right)))
        .collect()
}

#[test]
fn t_split() {
    assert_eq!(split("@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n"), ["a|a", "b|B", "c|c"]);
    assert_eq!(
        split("@@ -1,3 +1,2 @@\n-x\n-y\n-z\n+X\n a\n"),
        ["x|X", "y|_", "z|_", "a|a"]
    );
    assert_eq!(
        split("@@ -1,1 +1,3 @@\n+new\n+lines\n a\n"),
        ["_|new", "_|lines", "a|a"]
    );
    assert_eq!(split("@@ -1,2 +1,2 @@\n-a\n b\n+c\n"), ["a|_", "b|b", "_|c"]);
}

/// `name/ +a -d` for dirs (with `(path)` when `paths`), `name` for files, two spaces per level.
fn outline(nodes: &[TreeNode], paths: bool) -> Vec<String> {
    fn walk(nodes: &[TreeNode], depth: usize, paths: bool, out: &mut Vec<String>) {
        let pad = "  ".repeat(depth);
        for n in nodes {
            match n {
                TreeNode::Dir {
                    name,
                    path,
                    children,
                    additions,
                    deletions,
                } => {
                    let p = if paths { format!(" ({path})") } else { String::new() };
                    out.push(format!("{pad}{name}/{p} +{additions} -{deletions}"));
                    walk(children, depth + 1, paths, out);
                }
                TreeNode::File { name, .. } => out.push(format!("{pad}{name}")),
            }
        }
    }
    let mut out = vec![];
    walk(nodes, 0, paths, &mut out);
    out
}

fn sample() -> Vec<DiffFile> {
    vec![
        file("README.md", 1, 0),
        file("src/lib/components/FileList.svelte", 3, 1),
        file("src/lib/components/FileDiff.svelte", 2, 0),
        file("src/lib/diff/tree.ts", 5, 0),
        file("src/app.html", 1, 2),
    ]
}

#[test]
fn t_tree_1_outline() {
    assert_eq!(
        outline(&file_tree(&sample()), false),
        [
            "src/ +11 -3",
            "  lib/ +10 -1",
            "    components/ +5 -1",
            "      FileDiff.svelte",
            "      FileList.svelte",
            "    diff/ +5 -0",
            "      tree.ts",
            "  app.html",
            "README.md",
        ]
    );
}

#[test]
fn t_tree_2_chain_merges() {
    let files = [file("a/b/c/one.ts", 1, 0), file("a/b/c/two.ts", 1, 0)];
    assert_eq!(
        outline(&file_tree(&files), false),
        ["a/b/c/ +2 -0", "  one.ts", "  two.ts"]
    );
}

#[test]
fn t_tree_3_numeric_and_deleted() {
    let files = [file("v10.ts", 0, 0), file("v2.ts", 0, 0), deleted("old/gone.ts", 4)];
    assert_eq!(
        outline(&file_tree(&files), false),
        ["old/ +0 -4", "  gone.ts", "v2.ts", "v10.ts"]
    );
}

#[test]
fn t_tree_4_order() {
    let mut files = sample();
    files.insert(3, deleted("old/gone.ts", 4));
    let order: Vec<_> = tree_order(&files)
        .into_iter()
        .map(|i| display_path(&files[i]))
        .collect();
    assert_eq!(
        order,
        [
            "old/gone.ts",
            "src/lib/components/FileDiff.svelte",
            "src/lib/components/FileList.svelte",
            "src/lib/diff/tree.ts",
            "src/app.html",
            "README.md"
        ]
    );
}

#[test]
fn t_tree_5_icu_order() {
    let names = "B.ts a.ts _x.ts c.ts v10.ts v2.ts é.ts e.ts a/b.ts A/c.ts x/y/z.ts x/w.ts";
    let files: Vec<_> = names.split(' ').map(|p| file(p, 1, 0)).collect();
    let order: Vec<_> = tree_order(&files)
        .into_iter()
        .map(|i| files[i].new_path.as_str())
        .collect();
    assert_eq!(
        order.join(", "),
        "a/b.ts, A/c.ts, x/y/z.ts, x/w.ts, _x.ts, a.ts, B.ts, c.ts, e.ts, é.ts, v2.ts, v10.ts"
    );
}

#[test]
fn t_tree_6_partial_chains() {
    let files = [
        file("a/b/c/one.ts", 1, 0),
        file("a/b/d.ts", 1, 0),
        file("a/e/f/g.ts", 1, 0),
        file("z.ts", 1, 0),
    ];
    assert_eq!(
        outline(&file_tree(&files), true),
        [
            "a/ (a) +3 -0",
            "  b/ (a/b) +2 -0",
            "    c/ (a/b/c) +1 -0",
            "      one.ts",
            "    d.ts",
            "  e/f/ (a/e/f) +1 -0",
            "    g.ts",
            "z.ts",
        ]
    );
}

#[test]
fn t_tree_7_collation() {
    let mut names: Vec<_> = "B.ts a.ts _x.ts c.ts v10.ts v2.ts Z z é.ts e.ts f.ts a-b a_b ab a.b 10 9 x01 x1"
        .split(' ')
        .collect();
    names.sort_by(|a, b| locale_cmp(a, b, true));
    assert_eq!(
        names.join(" "),
        "_x.ts 9 10 a_b a-b a.b a.ts ab B.ts c.ts e.ts é.ts f.ts v2.ts v10.ts x01 x1 z Z"
    );
}

#[test]
fn path_split_and_generated() {
    assert_eq!(split_path("src/lib/a.ts"), ("src/lib/", "a.ts"));
    assert_eq!(split_path("README.md"), ("", "README.md"));
    for p in [
        "pnpm-lock.yaml",
        "web/package-lock.json",
        "bun.lockb",
        "bun.lock",
        "Cargo.lock",
        "go.sum",
    ] {
        assert!(is_generated(&file(p, 0, 0)), "{p}");
    }
    for p in ["mypnpm-lock.yaml", "Cargo.lock.bak"] {
        assert!(!is_generated(&file(p, 0, 0)), "{p}");
    }
    let gone = DiffFile {
        old_path: "old.ts".into(),
        new_path: "new.ts".into(),
        ..deleted("x", 0)
    };
    assert_eq!(display_path(&gone), "old.ts");
}
