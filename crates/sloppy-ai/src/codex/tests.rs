use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use futures::StreamExt;
use sloppy_core::types::AgentProvider;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::agent::{BlockKind, Channel};

const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string"}},"required":["title"]}"#;

fn codex_answer(text: &str) -> Vec<String> {
    vec![
        r#"{"type":"thread.started","thread_id":"codex-session"}"#.into(),
        r#"{"type":"turn.started"}"#.into(),
        serde_json::json!({"type":"item.completed","item":{"id":"answer","type":"agent_message","text":text}})
            .to_string(),
        r#"{"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":20}}"#.into(),
    ]
}

// ---- parser ----

fn parse(lines: &[&str]) -> (Vec<AgentEvent>, CodexParser) {
    let mut p = CodexParser::new(None);
    let events = lines.iter().flat_map(|l| p.line(l)).collect();
    (events, p)
}

fn deltas(events: &[AgentEvent]) -> Vec<(Channel, &str)> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Delta { channel, text } => Some((*channel, text.as_str())),
            _ => None,
        })
        .collect()
}

fn contents(events: &[AgentEvent]) -> Vec<Vec<(BlockKind, &str)>> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Content { blocks, context_tokens } => {
                assert_eq!(*context_tokens, None);
                Some(blocks.iter().map(|b| (b.kind, b.text.as_str())).collect())
            }
            _ => None,
        })
        .collect()
}

fn result(e: Option<AgentEvent>) -> (Option<String>, Option<Value>, Option<String>) {
    match e {
        Some(AgentEvent::Result {
            text,
            structured,
            error,
            session_cost: None,
            turn_cost: None,
            thinking_tokens: None,
            ..
        }) => (text, structured, error),
        other => panic!("not a codex result: {other:?}"),
    }
}

fn error_of(lines: &[&str], code: Option<i32>, stderr: &str) -> Option<String> {
    result(parse(lines).1.finish(code, stderr, false, false)).2
}

#[test]
fn c3_deltas_and_contents_without_repeats() {
    let (events, p) = parse(&[
        "not JSON",
        "null",
        "42",
        r#"{"type":"thread.started","thread_id":"session"}"#,
        r#"{"type":"item.updated","item":{"id":"r","type":"reasoning","text":"Look"}}"#,
        r#"{"type":"item.completed","item":{"id":"r","type":"reasoning","text":"Looking closely."}}"#,
        r#"{"type":"item.completed","item":{"id":"before","type":"agent_message","text":"Let me read."}}"#,
        r#"{"type":"item.started","item":{"id":"tool","type":"command_execution","command":"cat src/a.ts"}}"#,
        r#"{"type":"item.completed","item":{"id":"tool","type":"command_execution","command":"cat src/a.ts"}}"#,
        r#"{"type":"item.updated","item":{"id":"a","type":"agent_message","text":"The "}}"#,
        r#"{"type":"item.completed","item":{"id":"a","type":"agent_message","text":"The answer."}}"#,
        r#"{"type":"item.completed","item":{"id":"a","type":"agent_message","text":"The answer."}}"#,
        r#"{"type":"turn.completed"}"#,
    ]);
    assert_eq!(
        events[0],
        AgentEvent::Init {
            session_id: Some("session".into()),
            model: None
        }
    );
    assert_eq!(
        deltas(&events),
        [
            (Channel::Thinking, "Look"),
            (Channel::Thinking, "ing closely."),
            (Channel::Text, "Let me read."),
            (Channel::Text, "The "),
            (Channel::Text, "answer."),
        ]
    );
    assert_eq!(
        contents(&events),
        [
            vec![(BlockKind::Thinking, "Looking closely.")],
            vec![(BlockKind::Text, "Let me read.")],
            vec![(BlockKind::Tool, "Running cat src/a.ts")],
            vec![(BlockKind::Text, "The answer.")],
        ]
    );
    assert_eq!(
        result(p.finish(Some(0), "", false, false)).0.as_deref(),
        Some("The answer.")
    );
}

#[test]
fn c4_structured_from_the_last_agent_message() {
    let (events, p) = parse(&[
        r#"{"type":"thread.started","thread_id":"session"}"#,
        r#"{"type":"item.completed","item":{"id":"comment","type":"agent_message","text":"Here is the explanation."}}"#,
        r#"{"type":"item.completed","item":{"id":"final","type":"agent_message","text":"{\"title\":\"The explanation\"}"}}"#,
        r#"{"type":"turn.completed"}"#,
    ]);
    assert!(contents(&events).contains(&vec![(BlockKind::Text, "Here is the explanation.")]));
    let (text, structured, error) = result(p.finish(Some(0), "", false, true));
    assert_eq!(text.as_deref(), Some(r#"{"title":"The explanation"}"#));
    assert_eq!(structured, Some(serde_json::json!({"title":"The explanation"})));
    assert_eq!(error, None);
}

#[test]
fn c5_diagnostic_then_success() {
    let mut lines = vec![r#"{"type":"error","message":"Reconnecting... 1/5"}"#.to_string()];
    lines.extend(codex_answer("The answer."));
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (text, _, error) = result(parse(&lines).1.finish(Some(0), "", false, false));
    assert_eq!((text.as_deref(), error), (Some("The answer."), None));
}

#[test]
fn c9_missing_final_output() {
    assert_eq!(
        error_of(&[r#"{"type":"turn.completed"}"#], Some(0), "").as_deref(),
        Some("Codex stopped without a final response")
    );
}

#[test]
fn c10_invalid_structured_output() {
    let lines = codex_answer("The answer.");
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(
        result(parse(&lines).1.finish(Some(0), "", false, true)).2.as_deref(),
        Some("Codex returned an invalid structured response")
    );
}

#[test]
fn c16_items_without_id_share_one() {
    let (events, p) = parse(&[
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"Hi"}}"#,
        r#"{"type":"item.completed","item":{"type":"agent_message","text":"Hi"}}"#,
        r#"{"type":"turn.completed"}"#,
    ]);
    assert_eq!(deltas(&events), [(Channel::Text, "Hi")]);
    assert_eq!(contents(&events), [vec![(BlockKind::Text, "Hi")]]);
    assert_eq!(result(p.finish(Some(0), "", false, false)).0.as_deref(), Some("Hi"));
}

#[test]
fn c17_mcp_tool_calls() {
    let (events, _) = parse(&[
        r#"{"type":"item.started","item":{"id":"m","type":"mcp_tool_call","server":"fs","tool":"read"}}"#,
        r#"{"type":"item.started","item":{"id":"n","type":"mcp_tool_call"}}"#,
    ]);
    assert_eq!(
        contents(&events),
        [
            vec![(BlockKind::Tool, "Using fs: read")],
            vec![(BlockKind::Tool, "Using tool")]
        ]
    );
}

#[test]
fn c18_turn_failed_wins_over_exit_code() {
    assert_eq!(
        error_of(
            &[r#"{"type":"turn.failed","error":{"message":"Boom"}}"#],
            Some(1),
            "other"
        )
        .as_deref(),
        Some("Boom")
    );
}

#[test]
fn c19_a_tool_call_clears_the_final_text() {
    let (events, p) = parse(&[
        r#"{"type":"thread.started","thread_id":"s"}"#,
        r#"{"type":"item.completed","item":{"id":"m","type":"agent_message","text":"Let me check."}}"#,
        r#"{"type":"item.started","item":{"id":"c","type":"command_execution","command":"ls"}}"#,
        r#"{"type":"turn.completed"}"#,
    ]);
    assert_eq!(
        contents(&events),
        [
            vec![(BlockKind::Text, "Let me check.")],
            vec![(BlockKind::Tool, "Running ls")]
        ]
    );
    assert_eq!(
        result(p.finish(Some(0), "", false, false)).2.as_deref(),
        Some("Codex stopped without a final response")
    );
}

#[test]
fn c20_error_text_shapes() {
    assert_eq!(
        error_of(&[r#"{"type":"turn.failed","error":"plain string"}"#], Some(0), "").as_deref(),
        Some("plain string")
    );
    assert_eq!(
        error_of(&[r#"{"type":"turn.failed","error":{},"message":""}"#], Some(0), "").as_deref(),
        Some("Codex could not complete the turn")
    );
}

#[test]
fn exit_code_and_stderr_fallbacks() {
    let answer = codex_answer("The answer.");
    let answer: Vec<&str> = answer.iter().map(String::as_str).collect();
    assert_eq!(
        error_of(&answer, Some(1), "  The CLI failed\n").as_deref(),
        Some("The CLI failed")
    );
    assert_eq!(
        error_of(&answer, None, "").as_deref(),
        Some("Codex exited with code null before finishing")
    );
    assert_eq!(parse(&answer).1.finish(None, "", true, false), None);
}

// ---- process (stub CLI) ----

#[derive(Default)]
struct Spec {
    lines: Vec<String>,
    exit: i32,
    stderr: &'static str,
    hang: bool,
    quit_before_input: bool,
}

/// The test dir D (realpath) with a `/bin/sh` stub `D/agent` that records into D.
struct Stub {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
}

impl Stub {
    fn new(spec: Spec) -> Stub {
        let tmp = tempfile::Builder::new()
            .prefix("sloppy-code-agent-test-")
            .tempdir()
            .unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let d = dir.display();
        let quit = if spec.quit_before_input {
            format!("exit {}\n", spec.exit)
        } else {
            String::new()
        };
        let hang = if spec.hang { "exec sleep 100000\n" } else { "" };
        let script = format!(
            "#!/bin/sh\nD='{d}'\nprintf '%s\\n' \"$@\" > \"$D/args.tmp\"\npwd -P > \"$D/cwd\"\nprev=\n\
             for a in \"$@\"; do\n  if [ \"$prev\" = --output-schema ]; then printf '%s' \"$a\" > \"$D/schema_path\"; \
             cp \"$a\" \"$D/schema\"; fi\n  prev=$a\ndone\nmv \"$D/args.tmp\" \"$D/args\"\n{quit}cat > \"$D/stdin\"\n{hang}\
             cat <<'EOF'\n{}\nEOF\nprintf '%s' '{}' >&2\nexit {}\n",
            spec.lines.join("\n"),
            spec.stderr,
            spec.exit
        );
        let bin = dir.join("agent");
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        Stub { _tmp: tmp, dir }
    }
    fn bin(&self) -> String {
        self.dir.join("agent").display().to_string()
    }
    fn root(&self) -> PathBuf {
        self.dir.join("reviewed-project")
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap()
    }
    fn args(&self) -> Vec<String> {
        self.read("args").lines().map(str::to_string).collect()
    }
    fn cwd(&self) -> PathBuf {
        PathBuf::from(self.read("cwd").trim_end())
    }
    fn opts(&self) -> AgentOptions {
        AgentOptions {
            provider: AgentProvider::Codex,
            cwd: self.dir.clone(),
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
            on_spawn_error: Box::new(|_| {}),
        }
    }
}

async fn run(bin: String, o: AgentOptions) -> (Vec<AgentEvent>, Option<i32>) {
    let run = run_codex_with(bin, o).await.unwrap();
    let events = run.events.collect().await;
    (events, run.exited.wait().await)
}

fn last_result(events: &[AgentEvent]) -> &AgentEvent {
    let last = events.last().expect("events");
    assert!(matches!(last, AgentEvent::Result { .. }), "{last:?}");
    last
}

fn last_error(events: &[AgentEvent]) -> String {
    match last_result(events) {
        AgentEvent::Result { error, .. } => error.clone().unwrap_or_default(),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn c1_isolated_read_only_run() {
    let stub = Stub::new(Spec {
        lines: codex_answer("The answer."),
        ..Spec::default()
    });
    let mut o = stub.opts();
    o.dirs = vec!["/extra/context".into()];
    o.system = Some("Be concise.".into());
    o.model = Some("codex-model".into());
    let (events, code) = run(stub.bin(), o).await;
    assert_eq!(code, Some(0));
    let cwd = stub.cwd();
    assert_ne!(cwd, stub.dir);
    assert_ne!(cwd, stub.root());
    let args = stub.args();
    assert_eq!(args[..3], ["--no-daemon", "exec", "--json"]);
    for a in [
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
        "sandbox_mode=\"read-only\"",
        "approval_policy=\"never\"",
        "sandbox_workspace_write.network_access=false",
        "web_search=\"disabled\"",
        "mcp_servers={}",
        "--model",
        "codex-model",
    ] {
        assert!(args.iter().any(|x| x == a), "missing {a}: {args:?}");
    }
    assert!(!args.iter().any(|a| a.contains("bypass")));
    assert!(!args.iter().any(|a| a == "--add-dir"));
    let stdin = stub.read("stdin");
    for s in [
        &*stub.root().display().to_string(),
        &*stub.dir.display().to_string(),
        "/extra/context",
        "Be concise.",
        "Explain the change.",
    ] {
        assert!(stdin.contains(s), "stdin lacks {s}");
    }
    assert!(!cwd.exists());
    assert_eq!(
        events[0],
        AgentEvent::Init {
            session_id: Some("codex-session".into()),
            model: Some("codex-model".into())
        }
    );
    assert_eq!(
        *last_result(&events),
        AgentEvent::Result {
            text: Some("The answer.".into()),
            structured: None,
            session_id: Some("codex-session".into()),
            session_cost: None,
            turn_cost: None,
            thinking_tokens: None,
            context_tokens: Some(120),
            error: None,
        }
    );
}

#[tokio::test]
async fn c2_resume_and_schema_file() {
    let stub = Stub::new(Spec {
        lines: codex_answer(r#"{"title":"A guide"}"#),
        ..Spec::default()
    });
    let mut o = stub.opts();
    o.schema = Some(SCHEMA);
    o.resume = Some("previous-thread".into());
    let (events, _) = run(stub.bin(), o).await;
    let args = stub.args();
    assert_eq!(args[..4], ["--no-daemon", "exec", "resume", "--json"]);
    assert_eq!(args[args.len() - 2..], ["previous-thread", "-"]);
    assert_eq!(
        serde_json::from_str::<Value>(&stub.read("schema")).unwrap(),
        serde_json::from_str::<Value>(SCHEMA).unwrap()
    );
    let schema_path = PathBuf::from(stub.read("schema_path"));
    assert_eq!(schema_path.file_name().unwrap(), "output-schema.json");
    assert_eq!(schema_path.parent().unwrap().file_name(), stub.cwd().file_name());
    assert!(!schema_path.exists());
    match last_result(&events) {
        AgentEvent::Result { structured, error, .. } => {
            assert_eq!(*structured, Some(serde_json::json!({"title":"A guide"})));
            assert_eq!(*error, None);
        }
        _ => unreachable!(),
    }
}

async fn reports(spec: Spec, error: &str) {
    let stub = Stub::new(spec);
    let (events, _) = run(stub.bin(), stub.opts()).await;
    assert_eq!(last_error(&events), error);
    assert!(!stub.cwd().exists());
}

#[tokio::test]
async fn c6_failed_turn() {
    let lines = vec![r#"{"type":"turn.failed","error":{"message":"Session not found"}}"#.into()];
    reports(
        Spec {
            lines,
            ..Spec::default()
        },
        "Session not found",
    )
    .await;
}

#[tokio::test]
async fn c7_protocol_error() {
    let lines = vec![r#"{"type":"error","message":"Authentication failed"}"#.into()];
    reports(
        Spec {
            lines,
            ..Spec::default()
        },
        "Authentication failed",
    )
    .await;
}

#[tokio::test]
async fn c8_nonzero_exit_after_output() {
    let spec = Spec {
        lines: codex_answer("The answer."),
        exit: 1,
        stderr: "The CLI failed",
        ..Spec::default()
    };
    reports(spec, "The CLI failed").await;
}

#[tokio::test]
async fn c11_spawn_failure() {
    let stub = Stub::new(Spec::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut o = stub.opts();
    o.input = "x".repeat(1_000_000);
    o.schema = Some(SCHEMA);
    let c = calls.clone();
    o.on_spawn_error = Box::new(move |_| {
        c.fetch_add(1, Ordering::SeqCst);
    });
    let (events, code) = run(stub.dir.join("missing-binary").display().to_string(), o).await;
    assert_eq!(code, None);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(last_error(&events), "Codex exited with code null before finishing");
}

#[tokio::test]
async fn c12_early_exit_with_large_stdin() {
    let stub = Stub::new(Spec {
        quit_before_input: true,
        exit: 2,
        ..Spec::default()
    });
    let mut o = stub.opts();
    o.input = "x".repeat(1_000_000);
    o.schema = Some(SCHEMA);
    let (events, _) = run(stub.bin(), o).await;
    assert!(last_error(&events).contains("code 2"), "{events:?}");
    assert!(!stub.cwd().exists());
}

#[tokio::test]
async fn c13_cancel_a_running_process() {
    let stub = Stub::new(Spec {
        hang: true,
        ..Spec::default()
    });
    let mut o = stub.opts();
    o.schema = Some(SCHEMA);
    let cancel = o.cancel.clone();
    let Started { events, exited, .. } = run_codex_with(stub.bin(), o).await.unwrap();
    let events = tokio::spawn(events.collect::<Vec<_>>());
    while !stub.dir.join("args").exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let cwd = stub.cwd();
    cancel.cancel();
    assert_eq!(events.await.unwrap(), []);
    exited.wait().await;
    assert!(!cwd.exists());
}

#[tokio::test]
async fn c14_no_spawn_after_cancellation() {
    let stub = Stub::new(Spec::default());
    let mut o = stub.opts();
    o.schema = Some(SCHEMA);
    o.cancel.cancel();
    let err = run_codex_with(stub.bin(), o).await.err().expect("cancelled");
    assert_eq!(err.to_string(), "Generation cancelled");
    assert!(!stub.dir.join("args").exists());
}

#[tokio::test]
async fn c15_dropping_the_stream_cleans_up() {
    let stub = Stub::new(Spec {
        lines: codex_answer("The answer."),
        ..Spec::default()
    });
    let mut o = stub.opts();
    o.schema = Some(SCHEMA);
    let Started { mut events, exited, .. } = run_codex_with(stub.bin(), o).await.unwrap();
    assert!(matches!(events.next().await, Some(AgentEvent::Init { .. })));
    drop(events);
    exited.wait().await;
    assert!(!stub.cwd().exists());
}

#[test]
fn preamble_and_argv() {
    let stub = Stub::new(Spec::default());
    let mut o = stub.opts();
    o.dirs = vec![stub.root(), "/x".into()];
    o.system = Some(String::new());
    let d = stub.dir.display();
    assert_eq!(
        stdin_of(&o),
        format!(
            "You are reviewing source code read-only. The repository is \"{d}/reviewed-project\". Read source and \
             context from these absolute directories as needed: \"{d}/reviewed-project\", \"{d}\", \"/x\". Do not \
             modify files, execute project scripts, access the network, or use external services.\n\nExplain the \
             change."
        )
    );
    o.model = Some("m".into());
    let args: Vec<String> = argv(&o, Some(Path::new("/t/output-schema.json")))
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect();
    assert_eq!(
        args.join(" "),
        "--no-daemon exec --json --skip-git-repo-check --ignore-user-config --ignore-rules -c \
         sandbox_mode=\"read-only\" -c approval_policy=\"never\" -c sandbox_workspace_write.network_access=false \
         -c web_search=\"disabled\" -c mcp_servers={} --disable apps --disable hooks --disable plugins --model m \
         --output-schema /t/output-schema.json -"
    );
}

// images: one `--image` value before the next flag on a new conversation; named in the prompt on a resume, which
// has no such option
#[test]
fn images_on_a_new_conversation_and_a_resumed_one() {
    let stub = Stub::new(Spec::default());
    let mut o = stub.opts();
    o.images = vec!["/i/a.png".into(), "/i/b.jpg".into()];
    let args = |o: &AgentOptions| -> Vec<String> {
        argv(o, None).into_iter().map(|a| a.into_string().unwrap()).collect()
    };
    assert_eq!(args(&o)[..4], ["--no-daemon", "exec", "--image=/i/a.png,/i/b.jpg", "--json"]);
    assert!(!stdin_of(&o).contains("/i/a.png"));
    o.resume = Some("s1".into());
    assert!(!args(&o).iter().any(|a| a.starts_with("--image")));
    assert!(stdin_of(&o).ends_with("The user attached these images; view them: \"/i/a.png\", \"/i/b.jpg\""));
}
