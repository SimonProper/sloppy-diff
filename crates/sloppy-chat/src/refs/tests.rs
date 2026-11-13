use super::*;

fn line(kind: LineKind, text: &str, old: Option<u32>, new: Option<u32>) -> DiffLine {
    DiffLine {
        kind,
        text: text.into(),
        old,
        new,
        no_newline: false,
        tokens: Vec::new(),
        spans: None,
        reformatted: false,
    }
}

fn lines() -> Vec<DiffLine> {
    let mut l: Vec<DiffLine> = (1..=10)
        .map(|n| line(LineKind::Ctx, &format!("line {n}"), Some(n), Some(n)))
        .collect();
    l[5] = line(LineKind::Add, "added", None, Some(6));
    l
}

fn files(lines: Vec<DiffLine>) -> Vec<DiffFile> {
    let mut f = whole_as_diff(
        "src/a.ts",
        &WholeFile {
            text: Vec::new(),
            tokens: Vec::new(),
        },
    );
    f.hunks[0].id = "h1".into();
    f.hunks[0].lines = lines;
    vec![f]
}

fn r(path: &str, start: u32, end: u32) -> Ref {
    Ref {
        path: path.into(),
        start,
        end,
    }
}

#[test]
fn refs_as_claude_code_writes_them_a_column_left_out_and_what_only_looks_like_one() {
    assert_eq!(parse_ref("src/a.ts:12"), Some(r("src/a.ts", 12, 12)));
    assert_eq!(parse_ref("src/a.ts:12-15"), Some(r("src/a.ts", 12, 15)));
    assert_eq!(parse_ref("a.ts:3:7"), Some(r("a.ts", 3, 3)));
    assert_eq!(parse_ref("/Users/me/repo/a.ts:3").unwrap().path, "/Users/me/repo/a.ts");
    assert_eq!(parse_ref("localhost:5173"), None);
    assert_eq!(parse_ref("src/a.ts"), None);
}

#[test]
fn a_ref_in_the_diff_its_lines_with_some_around_them_an_absolute_path_too() {
    let files = files(lines());
    let found = find_ref(&files, &r("/Users/me/repo/src/a.ts", 6, 6), None).unwrap();
    assert_eq!(found.anchor.path, "src/a.ts");
    assert_eq!(found.anchor.hunk.as_deref(), Some("h1"));
    assert_eq!((found.anchor.start, found.anchor.end), (Some(5), Some(5)));
    assert_eq!(found.rows, 2..9);
    assert!(find_ref(&files, &r("src/a.ts", 40, 41), None).unwrap().hunk.is_none());
    assert!(find_ref(&files, &r("src/b.ts", 1, 1), None).is_none());
}

#[test]
fn a_short_name_has_as_much_of_its_path_as_tells_it_apart_from_the_others() {
    let names = short_names(&[
        "lib/fire/layers/CableRoutes.svelte",
        "lib/power/layers/CableRoutes.svelte",
        "lib/scripts/ui.svelte.ts",
        "lib/scripts/ui.svelte.ts",
    ]);
    assert_eq!(names.len(), 3);
    assert_eq!(
        names["lib/fire/layers/CableRoutes.svelte"],
        "fire/layers/CableRoutes.svelte"
    );
    assert_eq!(
        names["lib/power/layers/CableRoutes.svelte"],
        "power/layers/CableRoutes.svelte"
    );
    assert_eq!(names["lib/scripts/ui.svelte.ts"], "ui.svelte.ts");
}

#[test]
fn the_lines_a_ref_pointed_at_are_found_again_once_lines_above_them_moved_them() {
    let files = files(lines());
    let saved = save_refs("see src/a.ts:6", |r| lines_in_diff(&files, r)).unwrap();
    assert_eq!(
        saved,
        SavedRefs::from([("src/a.ts:6".to_string(), "added".to_string())])
    );
    let at = r("src/a.ts", 6, 6);
    // two lines in ahead of it since
    let mut moved_lines = vec![
        line(LineKind::Add, "one", None, Some(1)),
        line(LineKind::Add, "two", None, Some(2)),
    ];
    moved_lines.extend(lines().into_iter().map(|l| DiffLine {
        new: l.new.map(|n| n + 2),
        ..l
    }));
    let mut moved = self::files(moved_lines);
    let found = find_ref(&moved, &at, Some(&saved["src/a.ts:6"])).unwrap();
    assert_eq!((found.anchor.start, found.anchor.end), (Some(7), Some(7)));
    assert_eq!(found.anchor.label, "line 8");
    // gone: what it read, the diff's lines at its numbers being others
    moved[0].hunks[0].lines[7].text = "rewritten".into();
    let gone = find_ref(&moved, &at, Some("added")).unwrap();
    assert!(gone.span.is_none());
    assert_eq!(gone.changed.as_deref(), Some("added"));
}

#[test]
fn refs_in_sveltekit_routes_with_a_colon_after_them_and_paths_outside_the_repo() {
    let text = "web/src/routes/workspace/[workspace_id]/docs/(pages)/routes/+page.svelte:320: builds, \
                (see src/lib/ui.svelte.ts:5) and frontend/src/lib/x.ts:7: too";
    let found: Vec<&str> = ref_ranges(text).into_iter().map(|m| &text[m]).collect();
    assert_eq!(
        found,
        [
            "web/src/routes/workspace/[workspace_id]/docs/(pages)/routes/+page.svelte:320",
            "src/lib/ui.svelte.ts:5",
            "frontend/src/lib/x.ts:7"
        ]
    );
    assert_eq!(path_in("/w/repo", "/w/repo/src/a.ts").as_deref(), Some("src/a.ts"));
    assert_eq!(path_in("/w/repo", "./src/a.ts").as_deref(), Some("src/a.ts"));
    assert_eq!(path_in("/w/repo", "/etc/hosts"), None);
}

#[test]
fn what_the_old_regex_backtracked_to() {
    let all = |t: &str| ref_ranges(t).into_iter().map(|m| t[m].to_string()).collect::<Vec<_>>();
    // a range that runs into a word falls back to the line alone
    assert_eq!(all("a.ts:12-15x"), ["a.ts:12"]);
    assert_eq!(all("a.ts:12x b.ts:3–4."), ["b.ts:3–4"]);
    assert!(all("https://a.com/b.ts:3 and a//b.ts:1").is_empty());
    assert_eq!(all("(src/a.ts:5)"), ["src/a.ts:5"]);
}
