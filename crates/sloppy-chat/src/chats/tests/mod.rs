use std::os::unix::fs::PermissionsExt;
use std::sync::MutexGuard;
use std::sync::atomic::{AtomicU32, Ordering};

use sloppy_core::env::{EnvGuard, override_var, test_lock};
use sloppy_core::types::{Anchor, DiffMode, LineKind, LineSpan, Side, check_effort};
use sloppy_git::testing::Fixture;

use super::*;
use crate::api::follow_answer;
use crate::threads::{delete_thread, prepare_threads, threads_elsewhere};

/// The stub CLI, as `claude` and `codex` (its own name says which). Each run is recorded in `runs/<n>/`:
/// `provider`, `args` (one per line), `cwd`, `diff` (`cat ./*.diff`), `prompt` (stdin). `STUB` picks the
/// behaviour (50 §9.1 / §9.2), `COST` claude's session cost.
const STUB: &str = r#"#!/bin/sh
S="$(cd "$(dirname "$0")" && pwd -P)"
name="$(basename "$0")"
mkdir -p "$S/runs"
n=0
while ! mkdir "$S/runs/$n" 2>/dev/null; do n=$((n+1)); done
R="$S/runs/$n"
printf '%s' "$name" > "$R/provider"
for a in "$@"; do printf '%s\n' "$a" >> "$R/args"; done
pwd -P > "$R/cwd"
cat ./*.diff > "$R/diff" 2>/dev/null
cat > "$R/prompt.tmp"
mv "$R/prompt.tmp" "$R/prompt"
mode="$(cat "$S/STUB" 2>/dev/null)"
if [ "$name" = codex ]; then
  echo '{"type":"thread.started","thread_id":"codex-session"}'
  failed='{"type":"turn.failed","error":{"message":"No Codex session found"}}'
  case "$mode" in
hang) exec sleep 20 ;;
failure) echo "$failed"; exit 1 ;;
gone) if grep -qx resume "$R/args"; then echo "$failed"; exit 1; fi ;;
  esac
  cat <<'EOF'
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"r","type":"reasoning","text":"Inspect the cart behavior."}}
{"type":"item.completed","item":{"id":"m1","type":"agent_message","text":"Let me inspect the cart."}}
{"type":"item.started","item":{"id":"c","type":"command_execution","command":"rg subtotal src/cart.ts"}}
{"type":"item.completed","item":{"id":"c","type":"command_execution","command":"rg subtotal src/cart.ts"}}
{"type":"item.completed","item":{"id":"m2","type":"agent_message","text":"Codex explains the quantity change."}}
{"type":"turn.completed","usage":{"input_tokens":120,"cached_input_tokens":10,"output_tokens":22}}
EOF
  exit 0
fi
case "$mode" in
  slow) sleep 0.5 ;;
  hang) exec sleep 5 ;;
  gone) if grep -qx -- --resume "$R/args"; then
  echo '{"type":"result","subtype":"error","is_error":true,"result":"No conversation found"}'; exit 1; fi ;;
  old) if grep -qx -- --thinking-display "$R/args"; then
  echo "error: unknown option '--thinking-display'" >&2; exit 1; fi ;;
esac
cost="$(cat "$S/COST" 2>/dev/null || echo 0.03)"
cat <<EOF
{"type":"system","subtype":"init","model":"stub","session_id":"sess-1"}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Hmm, "}}}
{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Hmm, a rename."}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Let me look."}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"$S/x.ts"}}]}}
{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"It is "}}}
{"type":"assistant","message":{"content":[{"type":"text","text":"It is **fine**."}],"usage":{"input_tokens":3,"cache_read_input_tokens":1000,"output_tokens":20}}}
{"type":"result","subtype":"success","result":"It is **fine**.","session_id":"sess-1","total_cost_usd":$cost,"usage":{"output_tokens_details":{"thinking_tokens":42}}}
EOF
"#;

const WAIT: Duration = Duration::from_secs(20);

struct Run {
    provider: String,
    args: Vec<String>,
    cwd: PathBuf,
    diff: String,
    prompt: String,
}

impl Run {
    /// The value after `flag`.
    fn flag(&self, flag: &str) -> Option<&str> {
        let at = self.args.iter().position(|a| a == flag)?;
        self.args.get(at + 1).map(String::as_str)
    }
    fn has(&self, arg: &str) -> bool {
        self.args.iter().any(|a| a == arg)
    }
}

/// A fixture repo, the stub CLIs and the env pointing at them; one at a time (`test_lock`).
struct Case {
    fx: Fixture,
    stub: PathBuf,
    from: String,
    to: String,
    _env: Vec<EnvGuard>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.stub);
    }
}

impl Case {
    fn new(vars: &[(&str, &str)]) -> Case {
        let lock = test_lock();
        sloppy_core::init_for_tests();
        static N: AtomicU32 = AtomicU32::new(0);
        let stub = std::env::temp_dir().join(format!(
            "sloppy-chat-stub-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&stub).unwrap();
        let stub = stub.canonicalize().unwrap();
        for name in ["claude", "codex"] {
            let bin = stub.join(name);
            std::fs::write(&bin, STUB).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut env: Vec<EnvGuard> = ["AI_PROVIDER", "CHAT_MODEL", "CODEX_MODEL", "CODEX_CHAT_MODEL"]
            .iter()
            .map(|v| override_var(v, None))
            .collect();
        env.push(override_var("CLAUDE_BIN", Some(stub.join("claude").to_str().unwrap())));
        env.push(override_var("CODEX_BIN", Some(stub.join("codex").to_str().unwrap())));
        env.extend(vars.iter().map(|(k, v)| override_var(k, Some(v))));
        let fx = Fixture::create();
        let rev = |r: &str| git(fx.root(), &["rev-parse", r]);
        let (from, to) = (rev("main"), rev("change"));
        Case {
            fx,
            stub,
            from,
            to,
            _env: env,
            _lock: lock,
        }
    }

    fn root(&self) -> &str {
        self.fx.root()
    }

    fn mode(&self, mode: &str) {
        std::fs::write(self.stub.join("STUB"), mode).unwrap();
    }

    fn cost(&self, cost: &str) {
        std::fs::write(self.stub.join("COST"), cost).unwrap();
    }

    fn runs(&self) -> usize {
        std::fs::read_dir(self.stub.join("runs")).map_or(0, |d| d.count())
    }

    fn run(&self, n: usize) -> Run {
        let dir = self.stub.join("runs").join(n.to_string());
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
        Run {
            provider: read("provider"),
            args: read("args").lines().map(str::to_string).collect(),
            cwd: PathBuf::from(read("cwd").trim_end()),
            diff: read("diff"),
            prompt: read("prompt"),
        }
    }

    /// Waits for run `n`'s prompt to be written.
    async fn started(&self, n: usize) {
        let prompt = self.stub.join("runs").join(n.to_string()).join("prompt");
        until(|| prompt.exists()).await;
    }

    async fn range(&self) -> Source {
        source_for(self.root(), &self.from, &self.to, None, None).await.unwrap()
    }

    async fn files(&self) -> Vec<DiffFile> {
        parse_diff(&read_diff(self.root(), &self.from, &self.to).await.unwrap())
    }

    /// The first added line of src/cart.ts, hunk 0.
    async fn span(&self) -> LineSpan {
        let files = self.files().await;
        let hunk = &files.iter().find(|f| f.new_path == "src/cart.ts").unwrap().hunks[0];
        let at = hunk.lines.iter().position(|l| l.kind == LineKind::Add).unwrap() as u32;
        LineSpan {
            hunk: hunk.id.clone(),
            start: at,
            end: at,
            side: None,
        }
    }
}

fn git(root: &str, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

async fn until(mut ready: impl FnMut() -> bool) {
    let since = Instant::now();
    while !ready() {
        assert!(since.elapsed() < WAIT, "timed out");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn q(text: &str) -> Question {
    Question {
        images: Vec::new(),
        text: text.into(),
        span: None,
        path: None,
        thread: None,
        context: None,
        section: None,
        retry: None,
        model: None,
        effort: None,
    }
}

fn follow(thread: &str) -> Question {
    Question {
        thread: Some(thread.into()),
        ..q("")
    }
}

/// The job's final event, once it has one.
async fn finished(source: &Source, id: &str) -> ChatEvent {
    let job = get_chat_job(&source.root, &source.scope, id).expect("a job");
    until(|| job.finished()).await;
    job.events().pop().unwrap()
}

/// Asks and waits for the answer; panics unless it is done.
async fn answered(source: &Source, question: Question, provider: AgentProvider) -> Thread {
    let thread = ask(source.clone(), question, provider).await.unwrap();
    match finished(source, &thread.id).await {
        ChatEvent::Done { thread } => thread,
        other => panic!("not done: {other:?}"),
    }
}

async fn saved(source: &Source) -> Vec<Thread> {
    load_threads(&source.root, &source.scope).await
}

/// Waits until the saved thread has `n` messages.
async fn saved_with(source: &Source, n: usize) -> Thread {
    let since = Instant::now();
    loop {
        if let Some(t) = saved(source).await.into_iter().next().filter(|t| t.messages.len() == n) {
            return t;
        }
        assert!(since.elapsed() < WAIT, "never saved {n} messages");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn errors(t: &Thread) -> Vec<Option<&str>> {
    t.messages.iter().map(|m| m.error.as_deref()).collect()
}

const CLAUDE: AgentProvider = AgentProvider::Claude;
const CODEX: AgentProvider = AgentProvider::Codex;

#[tokio::test]
async fn source_validation_and_retry_errors_do_not_save() {
    let c = Case::new(&[]);
    let worktree = source_for(c.root(), "", "", Some(0), None).await.unwrap();
    assert_eq!(worktree.from, "HEAD");
    assert_eq!(worktree.pr, None);
    for n in [0, 10_000_000_000] {
        let error = source_for(c.root(), &c.from, &c.to, Some(n), None).await.unwrap_err();
        assert_eq!(error.to_string(), format!("Invalid pull request number: {n}"));
    }
    let source = c.range().await;
    for (question, expected) in [
        (q("  \n"), "Ask a question first"),
        (
            Question {
                retry: Some(true),
                ..q("")
            },
            "Pick a thread to ask again in",
        ),
        (q("Why?").with_thread("aaaaaabbbbbb"), "That thread was deleted"),
        (
            Question {
                context: Some(vec![ContextRef::Path { path: String::new() }]),
                ..q("Why?")
            },
            "Pick lines or a file to add",
        ),
        (
            Question {
                model: Some("bad model".into()),
                ..q("Why?")
            },
            "Not a model",
        ),
    ] {
        assert_eq!(
            ask(source.clone(), question, CLAUDE).await.unwrap_err().to_string(),
            expected
        );
    }
    assert!(saved(&source).await.is_empty());
}

#[tokio::test]
async fn spawn_failure_is_streamed_and_persisted() {
    let c = Case::new(&[("CLAUDE_BIN", "/nonexistent/claude")]);
    let source = c.range().await;
    let t = ask(source.clone(), q("Why?"), CLAUDE).await.unwrap();
    let ChatEvent::Error { message } = finished(&source, &t.id).await else {
        panic!("expected spawn failure")
    };
    assert!(message.starts_with("Couldn't start Claude Code:"), "{message}");
    assert_eq!(
        saved_with(&source, 2).await.messages[1].error.as_deref(),
        Some(message.as_str())
    );
}

#[tokio::test]
async fn an_active_thread_rejects_another_question() {
    let c = Case::new(&[]);
    c.mode("hang");
    let source = c.range().await;
    let t = ask(source.clone(), q("First?"), CLAUDE).await.unwrap();
    c.started(0).await;
    assert_eq!(
        ask(source.clone(), q("Second?").with_thread(&t.id), CLAUDE)
            .await
            .unwrap_err()
            .to_string(),
        "The agent is still answering the last question"
    );
    cancel_chat(&source.root, &source.scope, &t.id);
    saved_with(&source, 2).await;
}

// ---- 50 §9.1 ----

#[tokio::test]
async fn t01_answer_saved_with_thinking_tools_cost() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let span = c.span().await;
    let thread = ask(
        source.clone(),
        Question {
            span: Some(span.clone()),
            ..q("Why the rename?")
        },
        CLAUDE,
    )
    .await
    .unwrap();
    assert_eq!(thread.anchor.path, "src/cart.ts");
    assert_eq!(thread.anchor.hunk.as_deref(), Some(span.hunk.as_str()));
    assert_eq!(thread.messages.iter().map(|m| m.role).collect::<Vec<_>>(), [Role::User]);
    let ChatEvent::Done { thread: done } = finished(&source, &thread.id).await else {
        panic!("not done")
    };
    assert_eq!(done.messages[1].display.as_deref(), Some("It is **fine**."));

    let t = saved(&source).await.remove(0);
    let reply = &t.messages[1];
    assert_eq!(reply.role, Role::Assistant);
    assert_eq!(reply.text, "It is **fine**.");
    assert_eq!(reply.thinking_tokens, Some(42));
    assert_eq!(reply.cost, Some(0.03));
    assert_eq!(reply.model.as_deref(), Some("stub"));
    let steps = reply.steps.as_ref().unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(
        steps[0],
        Step::Thinking {
            text: "Hmm, a rename.".into()
        }
    );
    assert_eq!(
        steps[1],
        Step::Text {
            text: "Let me look.".into()
        }
    );
    let Step::Tool { text, .. } = &steps[2] else {
        panic!("not a tool")
    };
    assert!(Regex::new(r"^Reading .*x\.ts$").unwrap().is_match(text), "{text}");
    assert_eq!(t.session_id.as_deref(), Some("sess-1"));
    assert_eq!(t.session_tokens, Some(1023));

    let run = c.run(0);
    assert!(run.prompt.contains("Why the rename?"));
    assert!(run.prompt.contains(&thread.anchor.code));
    assert!(run.has("--thinking-display") && run.has("--strict-mcp-config"));
    assert_eq!(run.flag("--tools"), Some("Read,Grep,Glob"));
    assert_eq!(run.flag("--add-dir"), Some(c.root()));
    let sessions = repo_dir(c.root()).join("sessions");
    assert_eq!(run.cwd, sessions.canonicalize().unwrap());
    assert_ne!(run.cwd, PathBuf::from(c.root()));
    assert!(run.diff.contains("src/cart.ts"));
    let diff_path = sessions.join(format!("{}.diff", t.id));
    assert!(run.prompt.contains(&diff_path.display().to_string()));
    until(|| !diff_path.exists()).await;
}

#[tokio::test]
async fn t02_follow_up_resumes_with_its_own_turn_cost() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let first = answered(&source, q("Why the rename?"), CLAUDE).await;
    c.cost("0.05");
    answered(&source, q("And then?").with_thread(&first.id), CLAUDE).await;
    let run = c.run(1);
    assert_eq!(run.flag("--resume"), Some("sess-1"));
    assert_eq!(run.prompt.trim(), "And then?");
    let t = saved(&source).await.remove(0);
    let costs: Vec<_> = t.messages.iter().map(|m| m.cost).collect();
    assert_eq!(costs, [None, Some(0.03), None, Some(0.02)]);
}

#[tokio::test]
async fn t03_model_and_effort_kept() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let first = Question {
        model: Some("opus".into()),
        effort: Some(Effort::High),
        ..q("Why?")
    };
    let t = answered(&source, first, CLAUDE).await;
    answered(&source, q("And?").with_thread(&t.id), CLAUDE).await;
    let reset = Question {
        effort: Some(Effort::Default),
        ..q("Then?").with_thread(&t.id)
    };
    answered(&source, reset, CLAUDE).await;
    let picked: Vec<_> = (0..3)
        .map(|n| {
            let run = c.run(n);
            (
                run.flag("--model").map(str::to_string),
                run.flag("--effort").map(str::to_string),
            )
        })
        .collect();
    let both = (Some("opus".to_string()), Some("high".to_string()));
    assert_eq!(picked, [both.clone(), both, (Some("opus".into()), None)]);
    assert_eq!(check_effort("huge").unwrap_err().to_string(), "Not an effort level");
}

#[tokio::test]
async fn t04_follow_up_context() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let span = c.span().await;
    let file = Question {
        path: Some("src/cart.ts".into()),
        ..q("What is this?")
    };
    let t = answered(&source, file, CLAUDE).await;
    let more = Question {
        context: Some(vec![ContextRef::Span(span.clone())]),
        ..q("And these?").with_thread(&t.id)
    };
    answered(&source, more, CLAUDE).await;
    let t = saved(&source).await.remove(0);
    let context = t.messages[2].context.as_ref().unwrap();
    assert_eq!(context[0].path, "src/cart.ts");
    assert_eq!(context[0].hunk.as_deref(), Some(span.hunk.as_str()));
    assert_eq!(context[0].start, Some(span.start));
    let run = c.run(1);
    assert!(run.prompt.contains(&context[0].code) && run.prompt.contains("And these?"));

    let empty = Question {
        span: Some(span.clone()),
        context: Some(vec![ContextRef::Span(span.clone())]),
        ..q("")
    };
    let err = ask(source.clone(), empty, CLAUDE).await.unwrap_err();
    assert_eq!(err.to_string(), "Ask a question first");

    let both = Question {
        span: Some(span.clone()),
        context: Some(vec![
            ContextRef::Span(span.clone()),
            ContextRef::Path {
                path: "src/cart.ts".into(),
            },
        ]),
        ..q("Why async?")
    };
    let t = answered(&source, both, CLAUDE).await;
    assert_eq!(t.anchor.hunk.as_deref(), Some(span.hunk.as_str()));
    assert_eq!(t.anchor.start, Some(span.start));
    let whole = Anchor {
        hunk: None,
        start: None,
        end: None,
        side: None,
        path: "src/cart.ts".into(),
        label: "whole file".into(),
        code: String::new(),
    };
    assert_eq!(t.messages[0].context, Some(vec![context[0].clone(), whole]));
    let run = c.run(2);
    assert!(run.prompt.contains(&context[0].code));
    assert!(!run.prompt.contains("The selected lines"));
    assert!(run.prompt.contains("Why async?") && run.prompt.contains("the whole of src/cart.ts"));
}

#[tokio::test]
async fn t05_session_gone_starts_fresh_with_history() {
    let c = Case::new(&[]);
    let source = c.range().await;
    let t = answered(&source, q("Why the rename?"), CLAUDE).await;
    c.mode("gone");
    answered(&source, q("And then?").with_thread(&t.id), CLAUDE).await;
    assert_eq!(c.run(1).flag("--resume"), Some("sess-1"));
    let run = c.run(2);
    assert!(!run.has("--resume"));
    assert!(run.prompt.contains("Earlier in this conversation") && run.prompt.contains("It is **fine**."));
}

#[tokio::test]
async fn t06_old_claude_without_the_thinking_flag() {
    let c = Case::new(&[]);
    c.mode("old");
    let source = c.range().await;
    answered(&source, q("Why the rename?"), CLAUDE).await;
    assert!(c.run(0).has("--thinking-display"));
    assert!(!c.run(1).has("--thinking-display"));
}

#[tokio::test]
async fn t07_cancel() {
    let c = Case::new(&[]);
    c.mode("hang");
    let source = c.range().await;
    let t = ask(source.clone(), q("Why the rename?"), CLAUDE).await.unwrap();
    c.started(0).await;
    cancel_chat(&source.root, &source.scope, &t.id);
    let cancelled = ChatEvent::Error {
        message: "Cancelled".into(),
    };
    assert_eq!(finished(&source, &t.id).await, cancelled);
    assert_eq!(errors(&saved_with(&source, 2).await), [None, Some("Cancelled")]);
}

#[tokio::test]
async fn t08_retry_replaces_the_failed_answer() {
    let c = Case::new(&[]);
    c.mode("hang");
    let source = c.range().await;
    let t = ask(source.clone(), q("Again?"), CLAUDE).await.unwrap();
    c.started(0).await;
    cancel_chat(&source.root, &source.scope, &t.id);
    saved_with(&source, 2).await;
    c.mode("answer");
    let retry = Question {
        retry: Some(true),
        ..follow(&t.id)
    };
    answered(&source, retry, CLAUDE).await;
    let t = saved(&source).await.remove(0);
    let got: Vec<_> = t
        .messages
        .iter()
        .map(|m| (m.role, m.text.as_str(), m.error.as_deref()))
        .collect();
    assert_eq!(
        got,
        [(Role::User, "Again?", None), (Role::Assistant, "It is **fine**.", None)]
    );
}

#[tokio::test]
async fn t09_deleted_while_answering() {
    let c = Case::new(&[]);
    c.mode("slow");
    let source = c.range().await;
    let t = ask(source.clone(), q("Why the rename?"), CLAUDE).await.unwrap();
    delete_thread(&source.root, &source.scope, &t.id).await.unwrap();
    let gone = ChatEvent::Error {
        message: "The thread was deleted while the agent answered".into(),
    };
    assert_eq!(finished(&source, &t.id).await, gone);
    assert!(saved(&source).await.is_empty());
}

trait WithThread {
    fn with_thread(self, id: &str) -> Question;
}

impl WithThread for Question {
    fn with_thread(self, id: &str) -> Question {
        Question {
            thread: Some(id.into()),
            ..self
        }
    }
}

mod threads;
