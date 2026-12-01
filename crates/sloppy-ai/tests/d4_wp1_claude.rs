//! owner: D4-WP1 — 40 §9.2 L1, L2, L8 (process goldens) and the R8/R11/R73 plumbing, against the stub CLI.
//! Parser-only goldens (L3–L7, L9) live in `src/claude.rs`, provider goldens (P1–P2) in `src/provider.rs`.

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures::StreamExt;
use serde_json::json;
use sloppy_ai::{AgentEvent, AgentOptions, BlockKind, Channel, ContentBlock, run_agent};
use sloppy_core::env::{override_var, test_lock};
use sloppy_core::types::AgentProvider;
use support::Stub;
use tokio_util::sync::CancellationToken;

const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string"}},"required":["title"]}"#;

struct Case {
    stub: Stub,
    d: tempfile::TempDir,
    spawn_errors: Arc<AtomicUsize>,
}

impl Case {
    fn new() -> Case {
        Case {
            stub: Stub::new(),
            d: tempfile::Builder::new()
                .prefix("sloppy-code-agent-test-")
                .tempdir()
                .unwrap(),
            spawn_errors: Arc::default(),
        }
    }

    /// The test dir D (real path, as `pwd -P` reports it).
    fn d(&self) -> PathBuf {
        self.d.path().canonicalize().unwrap()
    }

    fn root(&self) -> PathBuf {
        self.d().join("reviewed-project")
    }

    /// 40 §9 base options, provider claude.
    fn options(&self) -> AgentOptions {
        let calls = self.spawn_errors.clone();
        AgentOptions {
            provider: AgentProvider::Claude,
            cwd: self.d(),
            root: self.root(),
            dirs: vec![],
            input: "Explain the change.".into(),
            images: Vec::new(),
            system: None,
            model: None,
            effort: None,
            resume: None,
            schema: None,
            thinking: false,
            user_settings: false,
            cancel: CancellationToken::new(),
            on_spawn_error: Box::new(move |_| {
                calls.fetch_add(1, Ordering::SeqCst);
            }),
        }
    }
}

/// Env overrides are process-global: hold the lock, override `CLAUDE_BIN`, run on a fresh runtime.
fn with_claude_bin<T>(bin: &Path, test: impl Future<Output = T>) -> T {
    let _lock = test_lock();
    let _bin = override_var("CLAUDE_BIN", Some(bin.to_str().unwrap()));
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(60), test)
            .await
            .expect("timed out")
    })
}

fn block(kind: BlockKind, text: &str) -> ContentBlock {
    ContentBlock {
        kind,
        text: text.into(),
    }
}

#[test]
fn l1_restrictions_partial_messages_content_and_usage() {
    let case = Case::new();
    let root = case.root();
    case.stub.events(&[
        json!({"type":"system","subtype":"init","session_id":"claude-session","model":"claude-model"}),
        json!({"type":"system","subtype":"thinking_tokens","estimated_tokens":12}),
        json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Hmm"}}}),
        json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Answer"}}}),
        json!({"type":"assistant","message":{"content":[
            {"type":"thinking","thinking":"Hmm."},
            {"type":"text","text":"Answer."},
            {"type":"tool_use","name":"Read","input":{"file_path": root.join("a.ts")}}
        ],"usage":{"input_tokens":10,"cache_read_input_tokens":20,"cache_creation_input_tokens":5,"output_tokens":3}}}),
        json!({"type":"result","result":"Answer.","structured_output":{"title":"A guide"},"session_id":"claude-session",
               "total_cost_usd":0.12,"usage":{"output_tokens_details":{"thinking_tokens":42}}}),
    ]);
    let (events, code) = with_claude_bin(&case.stub.bin, async {
        let run = run_agent(AgentOptions {
            system: Some("Answer carefully.".into()),
            dirs: vec!["/extra/context".into()],
            model: Some("claude-model".into()),
            resume: Some("previous-session".into()),
            thinking: true,
            user_settings: false,
            schema: Some(SCHEMA),
            ..case.options()
        })
        .await
        .unwrap();
        let events: Vec<AgentEvent> = run.events.collect().await;
        (events, run.exited.wait().await)
    });
    assert_eq!(code, Some(0));
    let record = case.stub.record();
    assert_eq!(record.cwd, case.d());
    assert_eq!(record.extra_directories.as_deref(), Some("1"));
    assert_eq!(record.input, "Explain the change.");
    for arg in [
        "--include-partial-messages",
        "--add-dir",
        root.to_str().unwrap(),
        "/extra/context",
        "--tools",
        "Read,Grep,Glob",
        "--allowedTools",
        "--strict-mcp-config",
        "--setting-sources",
        "project",
        "--append-system-prompt",
        "Answer carefully.",
        "--thinking-display",
        "summarized",
        "--resume",
        "previous-session",
        "--json-schema",
        SCHEMA,
    ] {
        assert!(
            record.args.iter().any(|a| a == arg),
            "missing {arg:?} in {:?}",
            record.args
        );
    }
    assert_eq!(
        events,
        vec![
            AgentEvent::Init {
                session_id: Some("claude-session".into()),
                model: Some("claude-model".into()),
            },
            AgentEvent::ThinkingTokens { tokens: 12 },
            AgentEvent::Delta {
                channel: Channel::Thinking,
                text: "Hmm".into(),
            },
            AgentEvent::Delta {
                channel: Channel::Text,
                text: "Answer".into(),
            },
            AgentEvent::Content {
                blocks: vec![
                    block(BlockKind::Thinking, "Hmm."),
                    block(BlockKind::Text, "Answer."),
                    block(BlockKind::Tool, "Reading a.ts"),
                ],
                context_tokens: Some(38),
            },
            AgentEvent::Result {
                text: Some("Answer.".into()),
                structured: Some(json!({"title":"A guide"})),
                session_id: Some("claude-session".into()),
                session_cost: Some(0.12),
                turn_cost: None,
                thinking_tokens: Some(42),
                context_tokens: None,
                error: None,
            },
        ]
    );
}

/// D4-R15: the exact argv, in order (the 40 §6.5 guide example plus every optional flag).
#[test]
fn argv_is_exact_and_ordered() {
    let case = Case::new();
    let root = case.root();
    with_claude_bin(&case.stub.bin, async {
        let run = run_agent(AgentOptions {
            dirs: vec![root.clone(), "/b".into(), "/a".into(), "/b".into()],
            system: Some("Sys".into()),
            thinking: true,
            user_settings: false,
            model: Some("opus".into()),
            effort: Some("high".into()),
            resume: Some("s1".into()),
            schema: Some(SCHEMA),
            ..case.options()
        })
        .await
        .unwrap();
        run.events.collect::<Vec<_>>().await;
        run.exited.wait().await
    });
    let root = root.to_str().unwrap();
    let expected: Vec<&str> = vec![
        "-p",
        "--verbose",
        "--output-format",
        "stream-json",
        "--include-partial-messages",
        "--add-dir",
        root,
        "--add-dir",
        "/b",
        "--add-dir",
        "/a",
        "--tools",
        "Read,Grep,Glob",
        "--allowedTools",
        "Read,Grep,Glob",
        "--disallowedTools",
        "Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch",
        "--strict-mcp-config",
        "--setting-sources",
        "project",
        "--append-system-prompt",
        "Sys",
        "--thinking-display",
        "summarized",
        "--model",
        "opus",
        "--effort",
        "high",
        "--resume",
        "s1",
        "--json-schema",
        SCHEMA,
    ];
    assert_eq!(case.stub.record().args, expected);
}

#[test]
fn l2_error_results_are_kept() {
    let case = Case::new();
    case.stub
        .events(&[json!({"type":"result","subtype":"error","is_error":true,"result":"No session"})]);
    let events = with_claude_bin(&case.stub.bin, async {
        let run = run_agent(case.options()).await.unwrap();
        let events: Vec<AgentEvent> = run.events.collect().await;
        run.exited.wait().await;
        events
    });
    match events.last() {
        Some(AgentEvent::Result { error, .. }) => assert_eq!(error.as_deref(), Some("No session")),
        other => panic!("expected a result, got {other:?}"),
    }
}

#[test]
fn l8_missing_binary_is_a_reported_spawn_error() {
    let case = Case::new();
    let missing = case.d().join("missing-claude");
    let (ok, events, code) = with_claude_bin(&missing, async {
        let run = run_agent(case.options()).await.unwrap();
        let events: Vec<AgentEvent> = run.events.collect().await;
        (true, events, run.exited.wait().await)
    });
    assert!(ok);
    assert_eq!(case.spawn_errors.load(Ordering::SeqCst), 1);
    assert_eq!(events, vec![]);
    assert_eq!(code, None);
}

/// D4-R6: already cancelled → Err without spawning.
#[test]
fn cancelled_before_start_never_spawns() {
    let case = Case::new();
    let err = with_claude_bin(&case.stub.bin, async {
        let o = case.options();
        o.cancel.cancel();
        run_agent(o).await.err().unwrap()
    });
    assert_eq!(err.to_string(), "Generation cancelled");
    assert!(!case.stub.recorded());
}

/// D4-R8: a CLI that quits before reading 1 MB of stdin gives a reported exit, not a crash.
#[test]
fn early_quit_with_a_large_input_reports_the_exit() {
    let case = Case::new();
    case.stub.quit_before_input().exit_code(2);
    let (events, code) = with_claude_bin(&case.stub.bin, async {
        let run = run_agent(AgentOptions {
            input: "x".repeat(1024 * 1024),
            images: Vec::new(),
            ..case.options()
        })
        .await
        .unwrap();
        let events: Vec<AgentEvent> = run.events.collect().await;
        (events, run.exited.wait().await)
    });
    assert_eq!(events, vec![]);
    assert_eq!(code, Some(2));
}

/// D4-R11/R20: cancelling after spawn sends SIGTERM; the stream just ends; exit = None (signal).
#[test]
fn cancel_after_spawn_terminates_the_child() {
    let case = Case::new();
    case.stub.hang();
    let (events, code) = with_claude_bin(&case.stub.bin, async {
        let o = case.options();
        let cancel = o.cancel.clone();
        let run = run_agent(o).await.unwrap();
        case.stub.wait_recorded().await;
        cancel.cancel();
        let events: Vec<AgentEvent> = run.events.collect().await;
        (events, run.exited.wait().await)
    });
    assert_eq!(events, vec![]);
    assert_eq!(code, None);
}

/// D4-R73 step 3: dropping the stream early kills a running child.
#[test]
fn dropping_the_stream_early_kills_the_child() {
    let case = Case::new();
    case.stub.hang();
    let code = with_claude_bin(&case.stub.bin, async {
        let run = run_agent(case.options()).await.unwrap();
        case.stub.wait_recorded().await;
        drop(run.events);
        run.exited.wait().await
    });
    assert_eq!(code, None);
}

/// D4-R10: stderr keeps its tail.
#[test]
fn stderr_is_captured() {
    let case = Case::new();
    case.stub.stderr("not signed in").exit_code(1);
    let (tail, code) = with_claude_bin(&case.stub.bin, async {
        let run = run_agent(case.options()).await.unwrap();
        run.events.collect::<Vec<_>>().await;
        let code = run.exited.wait().await;
        // GAP(D4-WP1-2): `exited` does not wait for the stderr reader (Node's `close` did), so poll.
        for _ in 0..200 {
            if !run.stderr.get().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        (run.stderr.get(), code)
    });
    assert_eq!(code, Some(1));
    assert_eq!(tail, "not signed in");
}
