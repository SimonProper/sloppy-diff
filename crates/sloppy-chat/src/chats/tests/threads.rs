use super::*;

#[tokio::test]
async fn t10_only_lines_in_the_diff() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let span = c.span().await;
    let files = c.files().await;
    let hunk = &files.iter().find(|f| f.new_path == "src/cart.ts").unwrap().hunks[0];
    let del = hunk.lines.iter().position(|l| l.kind == LineKind::Del).unwrap() as u32;
    let cases = [
        (
            LineSpan {
                hunk: "hnothing".into(),
                ..span.clone()
            },
            "not in the diff",
        ),
        (
            LineSpan {
                end: hunk.lines.len() as u32,
                ..span.clone()
            },
            "Select some lines",
        ),
        (
            LineSpan {
                start: del,
                end: del,
                side: Some(Side::New),
                ..span.clone()
            },
            "Select some lines",
        ),
    ];
    for (span, error) in cases {
        let asked = Question {
            span: Some(span),
            ..q("Why?")
        };
        let err = ask(source.clone(), asked, CLAUDE).await.unwrap_err().to_string();
        assert!(err.contains(error), "{err}");
    }
    assert!(saved(&source).await.is_empty());
}

#[tokio::test]
async fn t11_worktree_threads() {
    let c = Case::new(&[]);
    let cart = std::path::Path::new(c.root()).join("src/cart.ts");
    let text = std::fs::read_to_string(&cart).unwrap();
    c.fx.write("src/cart.ts", &format!("{text}// more\n"));
    let source = source_for(c.root(), "HEAD", "", None, None).await.unwrap();
    assert_eq!(source.scope, Scope::worktree());
    let old = parse_diff(&read_diff(c.root(), "HEAD", "").await.unwrap());
    let hunk = &old[0].hunks.last().unwrap();
    let at = hunk.lines.iter().position(|l| l.text == "// more").unwrap() as u32;
    let span = LineSpan {
        hunk: hunk.id.clone(),
        start: at,
        end: at,
        side: None,
    };
    let asked = Question {
        span: Some(span),
        ..q("Why?")
    };
    let t = answered(&source, asked, CLAUDE).await;
    assert_eq!(t.anchor.code, "+// more");
    c.fx.write("src/cart.ts", &format!("{text}// more\n// again\n"));
    let now = parse_diff(&read_diff(c.root(), "HEAD", "").await.unwrap());
    let threads = saved(&source).await;
    let outdated = |files: &[DiffFile]| -> Vec<bool> {
        prepare_threads(threads.clone(), files)
            .iter()
            .map(|t| t.outdated)
            .collect()
    };
    assert_eq!(outdated(&now), [true]);
    assert_eq!(outdated(&old), [false]);
}

#[tokio::test]
async fn t12_pr_threads_survive_a_rebase() {
    let c = Case::new(&[]);
    let source = source_for(c.root(), &c.from, &c.to, Some(7), None).await.unwrap();
    assert_eq!(source.scope.as_str(), "pr-7");
    let t = answered(&source, q("Why the rename?"), CLAUDE).await;
    let rebased = source_for(c.root(), &c.to, &c.to, Some(7), None).await.unwrap();
    let asked = ask(rebased, q("And now?").with_thread(&t.id), CLAUDE).await.unwrap();
    let texts: Vec<_> = asked.messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Why the rename?", "It is **fine**.", "And now?"]);
    finished(&source, &t.id).await;
}

#[tokio::test]
async fn t13_branch_threads_by_name_and_elsewhere() {
    let c = Case::new(&[]);
    let source = source_for(c.root(), &c.from, &c.to, None, Some("feat/x"))
        .await
        .unwrap();
    assert_eq!(source.scope.as_str(), "branch-feat%2Fx");
    let span = c.span().await;
    let asked = Question {
        span: Some(span),
        ..q("Why the rename?\nAnd more")
    };
    let t = answered(&source, asked, CLAUDE).await;
    let range = c.range().await;
    answered(&range, q("Why?"), CLAUDE).await;

    let elsewhere = threads_elsewhere(c.root(), &Scope::worktree()).await;
    let branch = elsewhere.iter().find(|e| e.scope == source.scope).unwrap();
    assert_eq!(branch.kind, DiffMode::Branch);
    assert_eq!(branch.label, "feat/x");
    assert_eq!(branch.params, [("branch".to_string(), "feat/x".to_string())]);
    assert_eq!(branch.threads.len(), 1);
    assert_eq!(branch.threads[0].id, t.id);
    assert_eq!(branch.threads[0].question, "Why the rename?");
    assert_eq!(branch.threads[0].anchor.path, "src/cart.ts");
    let ranged = elsewhere.iter().find(|e| e.scope == range.scope).unwrap();
    assert_eq!(ranged.label, git(c.root(), &["log", "-1", "--format=%s", &c.to]));
    let mine = threads_elsewhere(c.root(), &source.scope).await;
    assert!(mine.iter().all(|e| e.scope != source.scope));
}

#[tokio::test]
async fn t14_whole_file() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let asked = Question {
        path: Some("src/cart.ts".into()),
        ..q("What does it do?")
    };
    let t = answered(&source, asked, CLAUDE).await;
    assert_eq!(
        (t.anchor.path.as_str(), t.anchor.label.as_str(), t.anchor.code.as_str()),
        ("src/cart.ts", "whole file", "")
    );
    assert_eq!(t.anchor.hunk, None);
    let prompt = c.run(0).prompt;
    assert!(prompt.contains("a question about the whole of src/cart.ts"));
    assert!(prompt.contains("The diff of src/cart.ts"));
    assert!(!prompt.contains("<selection>"));
    assert!(prompt.contains("```review path="));
    let files = c.files().await;
    assert!(!prepare_threads(vec![t.clone()], &files)[0].outdated);
    assert!(prepare_threads(vec![t], &[])[0].outdated);
}

#[tokio::test]
async fn t15_whole_change() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let t = answered(&source, q("Ready to merge?"), CLAUDE).await;
    assert_eq!(
        (t.anchor.path.as_str(), t.anchor.label.as_str(), t.anchor.code.as_str()),
        ("", "whole change", "")
    );
    let prompt = c.run(0).prompt;
    assert!(prompt.contains("a question about the change as a whole"));
    assert!(
        Regex::new(r"<files>\n(?s:.)*src/cart\.ts \+\d+ −\d+")
            .unwrap()
            .is_match(&prompt)
    );
    assert!(!prepare_threads(vec![t], &[])[0].outdated);
}

#[tokio::test]
async fn t16_file_not_in_the_diff() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let asked = Question {
        path: Some("nope.ts".into()),
        ..q("Why?")
    };
    let err = ask(source, asked, CLAUDE).await.unwrap_err().to_string();
    assert!(err.contains("not in the diff"), "{err}");
}

/// The span on the added line with `item.quantity`.
async fn quantity(c: &Case) -> LineSpan {
    let files = c.files().await;
    let file = files.iter().find(|f| f.new_path == "src/cart.ts").unwrap();
    file.hunks
        .iter()
        .find_map(|h| {
            let at = h
                .lines
                .iter()
                .position(|l| l.kind == LineKind::Add && l.text.contains("item.quantity"))?;
            Some(LineSpan {
                hunk: h.id.clone(),
                start: at as u32,
                end: at as u32,
                side: None,
            })
        })
        .unwrap()
}

#[tokio::test]
async fn follow_answer_streams_the_answer_then_ends() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let missing = follow_answer(c.root(), &source.scope, "aaaaaabbbbbb").err().unwrap();
    assert!(matches!(missing, Error::NotFound(m) if m == "The agent is not answering in this thread"));
    let t = ask(source.clone(), q("Why the rename?"), CLAUDE).await.unwrap();
    let states: Vec<_> = follow_answer(c.root(), &source.scope, &t.id).unwrap().collect().await;
    let last = states.last().unwrap();
    assert_eq!(last.text, "It is ");
    assert!(last.thread.is_some());
}

// ---- 50 §9.2 ----

const CODEX_ENV: [(&str, &str); 3] = [
    ("AI_PROVIDER", "codex"),
    ("CODEX_CHAT_MODEL", "codex-stub-model"),
    ("CHAT_MODEL", "claude-stub-model"),
];

fn providers(t: &Thread) -> Vec<Option<AgentProvider>> {
    t.messages
        .iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.provider)
        .collect()
}

#[tokio::test]
async fn c1_codex_answer() {
    let c = Case::new(&CODEX_ENV);
    let source = c.range().await;
    let provider = sloppy_ai::default_provider().unwrap();
    let t = answered(&source, q("Why does the quantity change?"), provider).await;
    assert_eq!(t.provider, Some(CODEX));
    let t = saved(&source).await.remove(0);
    assert_eq!(t.provider, Some(CODEX));
    assert_eq!(t.session_id.as_deref(), Some("codex-session"));
    assert_eq!(t.session_tokens, Some(142));
    assert_eq!(t.session_cost, None);
    let reply = &t.messages[1];
    assert_eq!(reply.text, "Codex explains the quantity change.");
    assert_eq!(reply.provider, Some(CODEX));
    assert_eq!(reply.model.as_deref(), Some("codex-stub-model"));
    assert_eq!(reply.cost, None);
    let steps = reply.steps.as_ref().unwrap();
    assert!(steps.contains(&Step::Thinking {
        text: "Inspect the cart behavior.".into()
    }));
    assert!(steps.contains(&Step::Text {
        text: "Let me inspect the cart.".into()
    }));
    assert!(
        steps
            .iter()
            .any(|s| matches!(s, Step::Tool { text, .. } if text.contains("rg subtotal")))
    );
    let run = c.run(0);
    assert_eq!(run.provider, "codex");
    assert!(run.has("codex-stub-model") && !run.has("claude-stub-model"));
    assert!(run.prompt.contains("Why does the quantity change?") && run.prompt.contains(c.root()));
}

#[tokio::test]
async fn c2_follow_up_keeps_its_provider() {
    let c = Case::new(&CODEX_ENV);
    let source = c.range().await;
    let t = answered(&source, q("The first question."), CODEX).await;
    answered(&source, q("And then?").with_thread(&t.id), CLAUDE).await;
    let run = c.run(1);
    assert_eq!(run.provider, "codex");
    assert!(run.has("resume") && run.has("codex-session"));
    assert!(run.prompt.contains("And then?") && !run.prompt.contains("Earlier in this conversation"));
    let t = saved(&source).await.remove(0);
    assert_eq!(t.provider, Some(CODEX));
    assert_eq!(providers(&t), [Some(CODEX), Some(CODEX)]);
}

#[tokio::test]
async fn c3_a_legacy_thread_is_claude() {
    let c = Case::new(&CODEX_ENV);
    let source = c.range().await;
    let legacy = Thread {
        id: "aaaaaabbbbbb".into(),
        anchor: Anchor {
            hunk: None,
            start: None,
            end: None,
            side: None,
            path: String::new(),
            label: "whole change".into(),
            code: String::new(),
        },
        messages: vec![
            message(Role::User, "Before.".into()),
            message(Role::Assistant, "Answered.".into()),
        ],
        created_at: now_iso(),
        provider: None,
        session_id: Some("legacy-claude-session".into()),
        session_cost: None,
        session_tokens: None,
        outdated: false,
        model: None,
        effort: None,
    };
    save_thread(&source.root, &source.scope, legacy).await.unwrap();
    answered(
        &source,
        q("Continue the conversation.").with_thread("aaaaaabbbbbb"),
        CODEX,
    )
    .await;
    let run = c.run(0);
    assert_eq!(run.provider, "claude");
    assert!(run.has("legacy-claude-session"));
    assert_eq!(run.prompt, "Continue the conversation.");
    let t = saved(&source).await.remove(0);
    assert_eq!(t.provider, Some(CLAUDE));
    assert_eq!(t.messages.last().unwrap().provider, Some(CLAUDE));
}

#[tokio::test]
async fn c4_missing_codex_session() {
    let c = Case::new(&CODEX_ENV);
    let source = c.range().await;
    let t = answered(&source, q("The first question."), CODEX).await;
    c.mode("gone");
    answered(&source, q("And then?").with_thread(&t.id), CODEX).await;
    assert!(c.run(1).has("resume"));
    let run = c.run(2);
    assert_eq!(run.provider, "codex");
    assert!(!run.has("resume"));
    for part in [
        "Earlier in this conversation",
        "The first question.",
        "Codex explains the quantity change.",
    ] {
        assert!(run.prompt.contains(part), "missing {part}");
    }
}

#[tokio::test]
async fn c5_failed_initial_answer_and_retry_keep_the_provider() {
    let c = Case::new(&CODEX_ENV);
    c.mode("failure");
    let source = c.range().await;
    let t = ask(source.clone(), q("The first question."), CODEX).await.unwrap();
    let failed = ChatEvent::Error {
        message: "No Codex session found".into(),
    };
    assert_eq!(finished(&source, &t.id).await, failed);
    let saved_t = saved_with(&source, 2).await;
    assert_eq!(saved_t.provider, Some(CODEX));
    let last = saved_t.messages.last().unwrap();
    assert_eq!(
        (last.error.as_deref(), last.provider),
        (Some("No Codex session found"), Some(CODEX))
    );
    c.mode("answer");
    let retry = Question {
        retry: Some(true),
        ..follow(&t.id)
    };
    answered(&source, retry, CLAUDE).await;
    assert_eq!(c.run(1).provider, "codex");
    assert_eq!(saved(&source).await[0].messages.len(), 2);
}

#[tokio::test]
async fn c6_cancel() {
    let c = Case::new(&CODEX_ENV);
    c.mode("hang");
    let source = c.range().await;
    let t = ask(source.clone(), q("The first question."), CODEX).await.unwrap();
    c.started(0).await;
    cancel_chat(&source.root, &source.scope, &t.id);
    let cancelled = ChatEvent::Error {
        message: "Cancelled".into(),
    };
    assert_eq!(finished(&source, &t.id).await, cancelled);
    let saved_t = saved_with(&source, 2).await;
    assert_eq!(saved_t.provider, Some(CODEX));
    let last = saved_t.messages.last().unwrap();
    assert_eq!((last.error.as_deref(), last.provider), (Some("Cancelled"), Some(CODEX)));
}
