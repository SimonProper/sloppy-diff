use sloppy_core::types::{
    DiffMode, ElsewhereAnchor, ElsewhereThread, Message, Role, ShownSuggestion, Side, Suggestion, branch_scope,
    check_scope,
};
use sloppy_diff::parse_diff;

use super::*;

// new: 1 a, 2 B, 3 c
fn files() -> Vec<DiffFile> {
    parse_diff("diff --git a/f.ts b/f.ts\n--- a/f.ts\n+++ b/f.ts\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n")
}

fn message(role: Role, text: &str, at: &str) -> Message {
    Message {
        images: Vec::new(),
        role,
        text: text.into(),
        refs: None,
        context: None,
        created_at: at.into(),
        display: None,
        suggestions: Vec::new(),
        steps: None,
        thinking_tokens: None,
        thinking_ms: None,
        cost: None,
        duration_ms: None,
        model: None,
        provider: None,
        error: None,
    }
}

fn whole(path: &str) -> Anchor {
    Anchor {
        hunk: None,
        start: None,
        end: None,
        side: None,
        path: path.into(),
        label: if path.is_empty() { "whole change" } else { "whole file" }.into(),
        code: String::new(),
    }
}

fn thread(id: &str, anchor: Anchor, messages: Vec<Message>) -> Thread {
    Thread {
        id: id.into(),
        anchor,
        messages,
        created_at: "2026-01-01T00:00:00.000Z".into(),
        provider: None,
        session_id: None,
        session_cost: None,
        session_tokens: None,
        outdated: false,
        model: None,
        effort: None,
    }
}

/// A root of its own per test: `repo_dir` only slugs it.
fn root(name: &str) -> String {
    sloppy_core::init_for_tests();
    format!("/sloppy-d5-wp1/{name}")
}

// 50 §9.3
#[test]
fn suggestions_become_cards_checked_against_the_diff() {
    let files = files();
    let text = [
        "Some notes.",
        "```review path=f.ts line=2",
        "Rename **B**.",
        "```",
        "```review path=f.ts line=40",
        "Not in the diff.",
        "```",
        "```review path=gone.ts line=1",
        "Another file.",
        "```",
    ]
    .join("\n");
    let t = thread("abcdefabcdef", whole(""), vec![message(Role::Assistant, &text, "")]);
    let rendered = render_thread(t, &files);
    let m = &rendered.messages[0];
    assert_eq!(
        m.suggestions,
        vec![
            ShownSuggestion {
                suggestion: Suggestion::Review {
                    path: "f.ts".into(),
                    side: Side::New,
                    line: Some(2),
                    start_line: None,
                    body: "Rename **B**.".into()
                },
                span: Some(LineSpan {
                    hunk: files[0].hunks[0].id.clone(),
                    start: 2,
                    end: 2,
                    side: Some(Side::New)
                }),
                display: None,
            },
            // lines outside the diff: about the whole file instead
            ShownSuggestion {
                suggestion: Suggestion::Review {
                    path: "f.ts".into(),
                    side: Side::New,
                    line: None,
                    start_line: None,
                    body: "Not in the diff.".into()
                },
                span: None,
                display: None,
            },
        ]
    );
    let display = m.display.as_deref().unwrap();
    assert!(
        display.contains("Some notes.") && display.contains("Another file."),
        "{display}"
    );
    assert!(
        !display.contains("Rename") && !display.contains("Not in the diff"),
        "{display}"
    );
    assert_eq!(m.text, text);
    assert_eq!(display_text(&text, &files), display);
    // user messages are left alone
    let asked = thread("abcdefabcdef", whole(""), vec![message(Role::User, &text, "")]);
    assert_eq!(render_thread(asked.clone(), &files), asked);
}

#[tokio::test]
async fn saved_tab_indented_as_the_old_app_wrote_them() {
    let root = root("format");
    let scope = check_scope("pr-12").unwrap();
    let mut answer = message(Role::Assistant, "Yes.", "2026-01-01T00:00:01.000Z");
    answer.cost = Some(0.25);
    answer.duration_ms = Some(4000.0);
    answer.display = Some("Yes.".into());
    let mut t = thread("abcdefabcdef", whole("f.ts"), vec![answer]);
    t.outdated = true;
    save_thread(&root, &scope, t.clone()).await.unwrap();
    let path = threads_path(&root, &scope);
    assert!(path.ends_with("threads/pr-12.json"), "{path:?}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "{\n\t\"version\": 1,\n\t\"threads\": [\n\t\t{\n\t\t\t\"id\": \"abcdefabcdef\",\n\t\t\t\"anchor\": {\n\t\t\t\t\"path\": \"f.ts\",\n\t\t\t\t\"label\": \"whole file\",\n\t\t\t\t\"code\": \"\"\n\t\t\t},\n\t\t\t\"messages\": [\n\t\t\t\t{\n\t\t\t\t\t\"role\": \"assistant\",\n\t\t\t\t\t\"text\": \"Yes.\",\n\t\t\t\t\t\"createdAt\": \"2026-01-01T00:00:01.000Z\",\n\t\t\t\t\t\"cost\": 0.25,\n\t\t\t\t\t\"durationMs\": 4000\n\t\t\t\t}\n\t\t\t],\n\t\t\t\"createdAt\": \"2026-01-01T00:00:00.000Z\"\n\t\t}\n\t]\n}"
    );
    let loaded = load_threads(&root, &scope).await;
    assert_eq!(loaded.len(), 1);
    assert!(!loaded[0].outdated && loaded[0].messages[0].display.is_none());
}

#[tokio::test]
async fn save_replaces_by_id_delete_removes_the_file_when_empty() {
    let root = root("save");
    let scope = Scope::worktree();
    let a = thread("aaaaaaaaaaaa", whole(""), vec![]);
    let b = thread("bbbbbbbbbbbb", whole(""), vec![]);
    save_thread(&root, &scope, a.clone()).await.unwrap();
    save_thread(&root, &scope, b.clone()).await.unwrap();
    let mut a2 = a.clone();
    a2.messages.push(message(Role::User, "why?", "x"));
    let saved = save_thread(&root, &scope, a2.clone()).await.unwrap();
    assert_eq!(saved, vec![a2.clone(), b.clone()]);
    assert_eq!(load_threads(&root, &scope).await, vec![a2, b]);

    // unchanged: no write
    let path = threads_path(&root, &scope);
    std::fs::write(&path, "{\"threads\":[]}").unwrap();
    update_threads(&root, &scope, |_| None).await.unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"threads\":[]}");
    save_thread(&root, &scope, a.clone()).await.unwrap();

    let err = delete_thread(&root, &scope, "nope").await.unwrap_err();
    assert_eq!(err.to_string(), "Invalid thread: nope");
    let images = images_dir(&root, "aaaaaaaaaaaa");
    std::fs::create_dir_all(&images).unwrap();
    delete_thread(&root, &scope, "aaaaaaaaaaaa").await.unwrap();
    assert!(!path.exists());
    assert!(!images.exists(), "its images go with it");
}

#[tokio::test]
async fn updates_to_one_file_run_one_at_a_time() {
    let root = root("queue");
    let scope = Scope::worktree();
    let saves = (0..20).map(|i| {
        let root = root.clone();
        let scope = scope.clone();
        tokio::spawn(async move { save_thread(&root, &scope, thread(&format!("{i:012x}"), whole(""), vec![])).await })
    });
    for s in saves.collect::<Vec<_>>() {
        s.await.unwrap().unwrap();
    }
    assert_eq!(load_threads(&root, &scope).await.len(), 20);
}

#[tokio::test]
async fn unreadable_files_load_as_none() {
    let root = root("load");
    let scope = Scope::worktree();
    assert_eq!(load_threads(&root, &scope).await, vec![]);
    let path = threads_path(&root, &scope);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "{not json").unwrap();
    assert_eq!(load_threads(&root, &scope).await, vec![]);
    std::fs::write(&path, "{\"version\":1}").unwrap();
    assert_eq!(load_threads(&root, &scope).await, vec![]);
    // version unchecked
    std::fs::write(&path, r#"{"threads":[{"id":"abcdefabcdef","anchor":{"path":"","label":"whole change","code":""},"messages":[],"createdAt":"x"}]}"#).unwrap();
    assert_eq!(load_threads(&root, &scope).await.len(), 1);
}

#[tokio::test]
async fn adopt_moves_only_onto_nothing() {
    let root = root("adopt");
    let range = check_scope("abcd..ef01").unwrap();
    let pr = check_scope("pr-3").unwrap();
    save_thread(&root, &range, thread("aaaaaaaaaaaa", whole(""), vec![]))
        .await
        .unwrap();
    adopt_threads(&root, &range, &pr).await;
    assert!(!threads_path(&root, &range).exists());
    assert_eq!(load_threads(&root, &pr).await.len(), 1);
    // `to` has threads: left alone
    save_thread(&root, &range, thread("bbbbbbbbbbbb", whole(""), vec![]))
        .await
        .unwrap();
    adopt_threads(&root, &range, &pr).await;
    assert!(threads_path(&root, &range).exists());
    assert_eq!(load_threads(&root, &pr).await[0].id, "aaaaaaaaaaaa");
    // nothing to move: no error
    adopt_threads(&root, &check_scope("pr-4").unwrap(), &check_scope("pr-5").unwrap()).await;
}

#[test]
fn anchors_checked_against_the_diff() {
    let files = files();
    let hunk = files[0].hunks[0].id.clone();
    let span = |start, end, side| LineSpan {
        hunk: hunk.clone(),
        start,
        end,
        side,
    };
    assert_eq!(
        anchor_for(&files, &span(1, 2, None)).unwrap(),
        Anchor {
            hunk: Some(hunk.clone()),
            start: Some(1),
            end: Some(2),
            side: None,
            path: "f.ts".into(),
            label: "line 2".into(),
            code: "-b\n+B".into(),
        }
    );
    let old = anchor_for(&files, &span(1, 2, Some(Side::Old))).unwrap();
    assert_eq!(
        (old.side, old.label.as_str(), old.code.as_str()),
        (Some(Side::Old), "line 2 (old)", "-b")
    );
    let err = |s: &LineSpan| anchor_for(&files, s).unwrap_err().to_string();
    assert_eq!(err(&span(2, 1, None)), "Select some lines of the diff to ask about");
    assert_eq!(err(&span(0, 4, None)), "Select some lines of the diff to ask about");
    assert_eq!(
        err(&span(1, 1, Some(Side::New))),
        "Select some lines of the diff to ask about"
    );
    let mut gone = span(0, 0, None);
    gone.hunk = "nope".into();
    assert_eq!(err(&gone), "Those lines are not in the diff anymore, reload the page");

    assert_eq!(whole_anchor(&files, None).unwrap(), whole(""));
    assert_eq!(whole_anchor(&files, Some("")).unwrap(), whole(""));
    assert_eq!(whole_anchor(&files, Some("f.ts")).unwrap(), whole("f.ts"));
    assert_eq!(
        whole_anchor(&files, Some("g.ts")).unwrap_err().to_string(),
        "That file is not in the diff anymore, reload the page"
    );
}

#[test]
fn prepared_threads_know_when_their_code_changed() {
    let files = files();
    let lines = |hunk: &str, end| Anchor {
        hunk: Some(hunk.into()),
        start: Some(0),
        end: Some(end),
        ..whole("f.ts")
    };
    let h = files[0].hunks[0].id.clone();
    let list = vec![
        thread("000000000001", lines(&h, 3), vec![]),
        thread("000000000002", lines(&h, 4), vec![]),
        thread("000000000003", lines("gone", 0), vec![]),
        thread("000000000004", whole("f.ts"), vec![]),
        thread("000000000005", whole("g.ts"), vec![]),
        thread("000000000006", whole(""), vec![]),
    ];
    let outdated: Vec<bool> = prepare_threads(list, &files).iter().map(|t| t.outdated).collect();
    assert_eq!(outdated, [false, true, true, false, true, false]);
}

#[tokio::test]
async fn threads_elsewhere_newest_first_with_where_they_are() {
    let repo = sloppy_git::testing::TestRepo::new("sloppy-d5-wp1-");
    repo.git(&["init", "-q", "-b", "main"]);
    repo.commit("first");
    let parent = repo.git(&["rev-parse", "HEAD"]);
    repo.commit("Second commit");
    let head = repo.git(&["rev-parse", "HEAD"]);
    sloppy_core::init_for_tests();
    let root = repo.root();
    let asked = |id: &str, at: &str| {
        thread(
            id,
            whole("f.ts"),
            vec![
                message(Role::User, "Why \\*this\\*?\nmore", "2026-01-01"),
                message(Role::Assistant, "x", at),
            ],
        )
    };
    let commit = check_scope(&format!("{}..{}", &parent[..10], &head[..10])).unwrap();
    let range = check_scope(&format!("{}..{}", &head[..8], &parent[..8])).unwrap();
    let branch = branch_scope("feat/ä x");
    for (scope, id, at) in [
        (&Scope::worktree(), "000000000001", "2026-01-05"),
        (&check_scope("pr-7").unwrap(), "000000000002", "2026-01-03"),
        (&branch, "000000000003", "2026-01-04"),
        (&commit, "000000000004", "2026-01-02"),
        (&range, "000000000005", "2026-01-01"),
    ] {
        save_thread(root, scope, asked(id, at)).await.unwrap();
    }
    save_thread(root, &check_scope("pr-7").unwrap(), asked("000000000006", "2026-01-06"))
        .await
        .unwrap();
    save_thread(root, &check_scope("pr-8").unwrap(), asked("000000000007", "2026-01-09"))
        .await
        .unwrap();
    delete_thread(root, &check_scope("pr-8").unwrap(), "000000000007")
        .await
        .unwrap();
    // an empty file and a stray name are skipped
    let dir = threads_path(root, &Scope::worktree()).parent().unwrap().to_path_buf();
    std::fs::write(dir.join("pr-9.json"), "{\"version\":1,\"threads\":[]}").unwrap();
    std::fs::write(dir.join("not a scope.json"), "{}").unwrap();

    let got = threads_elsewhere(root, &Scope::worktree()).await;
    let summary: Vec<(String, DiffMode, String, Vec<(String, String)>, Vec<&str>)> = got
        .iter()
        .map(|e| {
            (
                e.scope.as_str().to_string(),
                e.kind,
                e.label.clone(),
                e.params.clone(),
                e.threads.iter().map(|t| t.id.as_str()).collect(),
            )
        })
        .collect();
    let p = |k: &str, v: &str| (k.to_string(), v.to_string());
    assert_eq!(
        summary,
        vec![
            (
                "pr-7".into(),
                DiffMode::Pr,
                "#7".into(),
                vec![p("pr", "7")],
                vec!["000000000006", "000000000002"]
            ),
            (
                branch.as_str().into(),
                DiffMode::Branch,
                "feat/ä x".into(),
                vec![p("branch", "feat/ä x")],
                vec!["000000000003"]
            ),
            (
                commit.as_str().into(),
                DiffMode::Commit,
                "Second commit".into(),
                vec![p("from", &parent[..10]), p("to", &head[..10])],
                vec!["000000000004"]
            ),
            (
                range.as_str().into(),
                DiffMode::Range,
                "first".into(),
                vec![p("from", &head[..8]), p("to", &parent[..8])],
                vec!["000000000005"]
            ),
        ]
    );
    assert_eq!(
        got[2].threads[0],
        ElsewhereThread {
            id: "000000000004".into(),
            question: "Why *this*?".into(),
            anchor: ElsewhereAnchor {
                path: "f.ts".into(),
                label: "whole file".into()
            },
            at: "2026-01-02".into(),
        }
    );
    // the worktree from elsewhere; an unknown sha reads as its short range
    let gone = check_scope("1234567890..abcdef1234").unwrap();
    save_thread(root, &gone, asked("000000000008", "2026-01-01"))
        .await
        .unwrap();
    let from_pr = threads_elsewhere(root, &check_scope("pr-7").unwrap()).await;
    let worktree = from_pr.iter().find(|e| e.scope == Scope::worktree()).unwrap();
    assert_eq!(
        (worktree.kind, worktree.label.as_str(), worktree.params.len()),
        (DiffMode::Worktree, "Uncommitted changes", 0)
    );
    let gone = from_pr.iter().find(|e| e.scope == gone).unwrap();
    assert_eq!((gone.kind, gone.label.as_str()), (DiffMode::Range, "1234567..abcdef1"));
}
