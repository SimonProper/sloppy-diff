//! owner: C-WP3 — 02 §12 goldens (A), 30 §9.4 T-HUNK, 50 §9.9 span rows

use sloppy_core::types::*;

fn line(kind: LineKind, text: &str, old: Option<u32>, new: Option<u32>) -> DiffLine {
    DiffLine {
        kind,
        text: text.into(),
        old,
        new,
        no_newline: false,
        tokens: vec![],
        spans: None,
        reformatted: false,
    }
}

fn hunk(id: &str, lines: Vec<DiffLine>) -> Hunk {
    Hunk {
        id: id.into(),
        header: String::new(),
        section: String::new(),
        old_start: 1,
        old_lines: 0,
        new_start: 1,
        new_lines: 0,
        lines,
    }
}

fn file(path: &str, hunks: Vec<Hunk>) -> DiffFile {
    DiffFile {
        id: "file-0".into(),
        old_path: path.into(),
        new_path: path.into(),
        status: FileStatus::Modified,
        binary: false,
        hunks,
        additions: 0,
        deletions: 0,
        language: None,
        changes: None,
    }
}

use LineKind::{Add, Ctx, Del};

/// `@@ -1,4 +1,5 @@\n a\n-b\n+B\n c\n+x\n d\n` on f.ts
fn fixture() -> Vec<DiffFile> {
    vec![file(
        "f.ts",
        vec![hunk(
            "hf",
            vec![
                line(Ctx, "a", Some(1), Some(1)),
                line(Del, "b", Some(2), None),
                line(Add, "B", None, Some(2)),
                line(Ctx, "c", Some(3), Some(3)),
                line(Add, "x", None, Some(4)),
                line(Ctx, "d", Some(4), Some(5)),
            ],
        )],
    )]
}

fn span(hunk: &str, start: u32, end: u32, side: Option<Side>) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start,
        end,
        side,
    }
}

#[test]
fn same_sha_table() {
    assert!(same_sha("abc", "abc"));
    assert!(same_sha("abcdef1", "abcdef1234"));
    assert!(same_sha("1234567890ab", "1234567"));
    assert!(!same_sha("abcdef", "abcdef12"));
    assert!(!same_sha("abcdef1", "abcdef2"));
}

#[test]
fn time_ago_table() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00.000Z").unwrap();
    let now_ms = now.timestamp_millis() as f64;
    let ago = |secs: i64| {
        let at = now - chrono::Duration::seconds(secs);
        time_ago(&at.to_rfc3339(), now_ms)
    };
    for (secs, want) in [
        (0, "now"),
        (59, "now"),
        (60, "1m"),
        (3599, "59m"),
        (3600, "1h"),
        (86399, "23h"),
        (86400, "1d"),
        (604799, "6d"),
        (604800, "1w"),
        (2630879, "4w"),
        (2630880, "1mo"),
        (31570559, "11mo"),
        (31570560, "1y"),
        (34560000, "1y"),
        (-5, "now"),
    ] {
        assert_eq!(ago(secs), want, "{secs}s ago");
    }
    assert_eq!(time_ago("2025-12-31T23:00:00.000Z", now_ms), "1h");
    assert_eq!(time_ago("nope", now_ms), "");
}

#[test]
fn repo_name_table() {
    assert_eq!(repo_name("/a/b/c"), "c");
    assert_eq!(repo_name("/a/b/c/"), "c");
    assert_eq!(repo_name(""), "");
    assert_eq!(repo_name("/"), "/");
}

#[test]
fn branch_scope_table() {
    assert_eq!(branch_scope("team/topic").as_str(), "branch-team%2Ftopic");
    assert_eq!(branch_scope("a b~!'()*-._é").as_str(), "branch-a%20b~!'()*-._%C3%A9");
}

#[test]
fn check_scope_table() {
    for ok in ["worktree", "pr-1", "pr-1234567890", "branch-team%2Ftopic", "abcd..ef01"] {
        assert_eq!(check_scope(ok).unwrap().as_str(), ok);
    }
    for bad in [
        "pr-0",
        "pr-12345678901",
        "branch-",
        "abc..def",
        "../x",
        "branch-é",
        "worktree\n",
    ] {
        assert_eq!(
            check_scope(bad).unwrap_err().to_string(),
            format!("Invalid scope: {bad}")
        );
    }
    assert!(serde_json::from_str::<Scope>("\"../x\"").is_err());
    assert_eq!(serde_json::from_str::<Scope>("\"pr-3\"").unwrap().as_str(), "pr-3");
    assert_eq!(serde_json::to_string(&Scope::worktree()).unwrap(), "\"worktree\"");
}

#[test]
fn thread_ids() {
    assert!(check_thread_id("0123456789ab").is_ok());
    for bad in ["0123456789AB", "0123456789a", "0123456789abc", "../x"] {
        assert_eq!(
            check_thread_id(bad).unwrap_err().to_string(),
            format!("Invalid thread: {bad}")
        );
    }
    let a = new_thread_id();
    assert!(check_thread_id(&a).is_ok(), "{a}");
    assert_ne!(a, new_thread_id());
}

/// C-R20 vectors for D3a's `hunk_id`, checked here against the spec's algorithm.
#[test]
fn hunk_id_vectors() {
    fn id(path: &str, lines: &[(char, &str)]) -> String {
        let content: Vec<String> = lines.iter().map(|(k, t)| format!("{k}{t}")).collect();
        let mut h: u32 = 0x811c9dc5;
        for u in format!("{path}\n{}", content.join("\n")).encode_utf16() {
            h ^= u as u32;
            h = h.wrapping_mul(0x01000193);
        }
        let mut digits = Vec::new();
        loop {
            digits.push(std::char::from_digit(h % 36, 36).unwrap());
            h /= 36;
            if h == 0 {
                break;
            }
        }
        let s: String = digits.iter().rev().collect();
        format!("h{s:0>7}")
    }
    let f = [('c', "a"), ('d', "b"), ('a', "B"), ('c', "c"), ('a', "x"), ('c', "d")];
    assert_eq!(id("f.ts", &f), "h0e3coh5");
    assert_eq!(id("src/é.ts", &[('a', "😀 x")]), "h0n4ch0w");
    assert_eq!(id("a", &[]), "h0ab0mvm");
}

#[test]
fn span_at_table() {
    let files = fixture();
    assert_eq!(
        span_at(&files, "f.ts", Side::New, 2, None),
        Some(span("hf", 2, 2, Some(Side::New)))
    );
    assert_eq!(
        span_at(&files, "f.ts", Side::Old, 2, None),
        Some(span("hf", 1, 1, Some(Side::Old)))
    );
    assert_eq!(
        span_at(&files, "f.ts", Side::New, 4, Some(2)),
        Some(span("hf", 2, 4, Some(Side::New)))
    );
    assert_eq!(span_at(&files, "f.ts", Side::New, 9, None), None);
    assert_eq!(span_at(&files, "g.ts", Side::New, 2, None), None);
    assert_eq!(span_at(&files, "f.ts", Side::New, 2, Some(4)), None);
}

#[test]
fn columns_widest_and_stats() {
    let tabs = vec![file(
        "t",
        vec![hunk(
            "t",
            vec![line(Add, &format!("{}x", "\t".repeat(11)), None, Some(1))],
        )],
    )];
    assert_eq!(columns_of(&tabs), 89);
    assert_eq!(columns_of(&fixture()), 80);
    let long = vec![file(
        "l",
        vec![hunk("l", vec![line(Add, &"x".repeat(300), None, Some(1))])],
    )];
    assert_eq!(columns_of(&long), 120);
    assert_eq!(columns_of(&[]), 80);
    assert_eq!(widest(&[line(Ctx, "é\t", Some(1), Some(1))]), 9);

    assert_eq!(
        line_stats(&fixture()[0].hunks),
        LineStats {
            additions: 2,
            deletions: 1,
            lines: 6
        }
    );
    assert_eq!(line_stats(&[]), LineStats::default());
}

#[test]
fn find_hunk_first_file() {
    let mut files = fixture();
    files.push(file("g.ts", vec![hunk("hg", vec![]), hunk("hf", vec![])]));
    let (f, h) = find_hunk(&files, "hf").unwrap();
    assert_eq!((f.new_path.as_str(), h.lines.len()), ("f.ts", 6));
    assert_eq!(find_hunk(&files, "hg").unwrap().0.new_path, "g.ts");
    assert!(find_hunk(&files, "nope").is_none());
}

#[test]
fn tinted_t_hunk_7() {
    let ctx = line(Ctx, "a", Some(1), Some(1));
    let add = line(Add, "a", None, Some(1));
    assert!(!tinted(&ctx));
    assert!(tinted(&add));
    assert!(tinted(&DiffLine {
        spans: Some(vec![]),
        ..add.clone()
    }));
    assert!(!tinted(&DiffLine {
        spans: Some(vec![(0, 0)]),
        ..add.clone()
    }));
    assert!(!tinted(&DiffLine {
        reformatted: true,
        ..add
    }));
}

/// span.ts: `src/a.ts`, hunk h1 = ctx keep (1,1), del old (2,–), add new (–,2).
fn h1() -> Hunk {
    hunk(
        "h1",
        vec![
            line(Ctx, "keep", Some(1), Some(1)),
            line(Del, "old", Some(2), None),
            line(Add, "new", None, Some(2)),
        ],
    )
}

#[test]
fn span_rows() {
    let h = h1();
    assert_eq!(span_label(&h, &span("h1", 0, 2, None)), "lines 1–2");
    assert_eq!(span_label(&h, &span("h1", 1, 1, None)), "line 2 (old)");
    assert_eq!(span_label(&h, &span("h1", 1, 1, Some(Side::New))), "no lines");
    assert_eq!(span_label(&h, &span("h1", 1, 2, Some(Side::Old))), "line 2 (old)");

    let add = &h.lines[2];
    let del = &h.lines[1];
    assert!(!in_span(&span("h1", 0, 2, Some(Side::Old)), 2, add, None));
    assert!(!in_span(&span("h1", 0, 2, Some(Side::Old)), 1, del, Some(Side::New)));
    assert!(in_span(&span("h1", 0, 2, None), 2, add, Some(Side::Old)));
    assert!(!in_span(&span("h1", 0, 1, None), 2, add, None));

    let texts = |s: LineSpan| span_lines(&h, &s).iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(span("h1", 0, 2, Some(Side::New))), ["keep", "new"]);
    assert_eq!(texts(span("h1", 1, 9, None)), ["old", "new"]);
    assert!(texts(span("h1", 5, 9, None)).is_empty());
    assert!(texts(span("h1", 2, 1, None)).is_empty());

    assert_eq!(span_numbers(&h, &span("h1", 0, 2, None)), Some((Side::New, 1, 2)));
    assert_eq!(span_numbers(&h, &span("h1", 1, 1, None)), Some((Side::Old, 2, 2)));
    assert_eq!(span_numbers(&h, &span("h1", 1, 1, Some(Side::New))), None);
}

#[test]
fn lines_of_anchor() {
    let a = Anchor {
        hunk: Some("h1".into()),
        start: None,
        end: Some(2),
        side: Some(Side::Old),
        path: "src/a.ts".into(),
        label: "lines 1–2".into(),
        code: String::new(),
    };
    assert_eq!(lines_of(&a), Some(span("h1", 0, 2, Some(Side::Old))));
    assert_eq!(lines_of(&Anchor { hunk: None, ..a }), None);
}

#[test]
fn order_sections_table() {
    let s = |title: &str, kind| GuideSection {
        id: title.into(),
        title: title.into(),
        kind,
        rationale: String::new(),
        commits: vec![],
        hunks: vec![],
        notes: vec![],
        changed: false,
    };
    let input = [
        s("A", SectionKind::Chore),
        s("B", SectionKind::Core),
        s("C", SectionKind::Supporting),
        s("D", SectionKind::Core),
    ];
    let titles: Vec<String> = order_sections(&input).into_iter().map(|s| s.title).collect();
    assert_eq!(titles, ["B", "D", "C", "A"]);
    assert_eq!(KINDS[2], (SectionKind::Chore, "Chores"));
}

#[test]
fn role_of_table() {
    use TokenType as T;
    for (t, r) in [
        (T::Identifier, TokenRole::Variable),
        (T::Tag, TokenRole::Type),
        (T::TagName, TokenRole::Tag),
        (T::Inserted, TokenRole::Add),
        (T::Bold, TokenRole::Fg),
        (T::Null, TokenRole::Constant),
        (T::DocMarker, TokenRole::Comment),
    ] {
        assert_eq!(role_of(t), r, "{t:?}");
    }
}

#[test]
fn token_names_round_trip() {
    assert_eq!(TokenType::from_name("class_name"), Some(TokenType::ClassName));
    assert_eq!(TokenType::from_name("ClassName"), None);
    for t in TokenType::ALL {
        assert_eq!(TokenType::from_name(t.as_str()), Some(t));
        assert_eq!(serde_json::to_value(t).unwrap(), t.as_str());
    }
}

#[test]
fn language_names_round_trip() {
    let names = "bash cpp css go html javascript json markdown python rust sql svelte toml tsx typescript yaml";
    for name in names.split(' ') {
        let l = Language::from_name(name).unwrap();
        assert_eq!(l.as_str(), name);
        assert_eq!(serde_json::to_value(l).unwrap(), name);
    }
    assert_eq!(Language::from_name("Rust"), None);
    assert_eq!(Language::from_name("ts"), None);
}

#[test]
fn provider_labels() {
    assert_eq!(provider_label(AgentProvider::Claude), "Claude Code");
    assert_eq!(provider_label(AgentProvider::Codex), "Codex");
}
