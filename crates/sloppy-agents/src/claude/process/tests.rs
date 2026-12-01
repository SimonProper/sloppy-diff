use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use sloppy_core::env::{override_var, test_lock};

use super::*;

const SCRIPT: &str = include_str!("../../../tests/support/fake_claude.sh");

/// The fake CLI in a temp dir of its own, removed on drop.
struct Fake {
    dir: PathBuf,
}

impl Fake {
    fn new() -> Fake {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sloppy-fake-claude-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let bin = dir.join("claude");
        std::fs::write(&bin, SCRIPT).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        Fake { dir }
    }

    fn path(&self) -> String {
        self.dir.to_string_lossy().into_owned()
    }

    fn set(&self, file: &str, text: &str) -> &Fake {
        std::fs::write(self.dir.join(file), text).unwrap();
        self
    }

    /// stdout lines to play back; strings are written as is.
    fn events(&self, lines: &[Value]) -> &Fake {
        let text: String = lines
            .iter()
            .map(|v| match v {
                Value::String(s) => format!("{s}\n"),
                v => format!("{v}\n"),
            })
            .collect();
        self.set("events", &text)
    }

    fn spawn_with(&self, kind: Kind, settings: &AgentSettings) -> (ClaudeProcess, mpsc::UnboundedReceiver<Event>) {
        let _lock = test_lock();
        let bin = self.dir.join("claude");
        let _bin = override_var("CLAUDE_BIN", bin.to_str());
        let path = self.path();
        ClaudeProcess::spawn(Spawn {
            settings,
            cwd: &path,
            repo: &path,
            kind,
        })
    }

    fn spawn(&self) -> (ClaudeProcess, mpsc::UnboundedReceiver<Event>) {
        self.spawn_with(session(), &plain())
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(file)).ok()
    }

    async fn args(&self) -> Vec<String> {
        let args = until("args", || self.read("args")).await;
        args.split_terminator('\0').map(str::to_string).collect()
    }

    fn input(&self) -> Vec<String> {
        self.read("input")
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }

    /// The control_response we wrote for request `id`.
    async fn response(&self, id: &str) -> Value {
        until("a control_response", || {
            self.input()
                .iter()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find(|v| v["type"] == "control_response" && v["response"]["request_id"] == id)
        })
        .await
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    // a fresh script's first exec can take seconds under a sandbox that vets new executables
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(t) = f() {
            return t;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn next(rx: &mut mpsc::UnboundedReceiver<Event>) -> Option<Event> {
    tokio::time::timeout(Duration::from_secs(45), rx.recv())
        .await
        .expect("an event in time")
}

async fn drain(rx: &mut mpsc::UnboundedReceiver<Event>) -> Vec<Event> {
    let mut all = Vec::new();
    while let Some(e) = next(rx).await {
        all.push(e);
    }
    all
}

fn session() -> Kind {
    Kind::Session {
        mode: Mode::Plan,
        model: Some("opus".into()),
        effort: Some(Effort::High),
        resume: Some("X".into()),
        fork: false,
    }
}

fn plain() -> AgentSettings {
    AgentSettings {
        sandbox: false,
        ..AgentSettings::default()
    }
}

fn can_use_tool(id: &str, tool: &str) -> Value {
    json!({"type": "control_request", "request_id": id, "request": {
        "subtype": "can_use_tool", "tool_name": tool, "input": {"command": "ls"},
        "permission_suggestions": [{"type": "addRules", "rules": [{"toolName": tool}], "behavior": "allow",
                                    "destination": "localSettings"}],
        "tool_use_id": "toolu_1"
    }})
}

// §9.6: the argv for a session with effort high, model opus, resume X, mode plan and sandbox on
#[tokio::test(flavor = "multi_thread")]
async fn the_cli_gets_the_r3_argv_in_cwd() {
    let fake = Fake::new();
    let (p, _rx) = fake.spawn_with(session(), &AgentSettings::default());
    assert_eq!(
        fake.args().await,
        [
            "--output-format",
            "stream-json",
            "--verbose",
            "--input-format",
            "stream-json",
            "--effort=high",
            "--model=opus",
            "--permission-prompt-tool=stdio",
            "--resume=X",
            "--disallowedTools=AskUserQuestion",
            "--setting-sources=user,project,local",
            "--permission-mode=plan",
            "--allow-dangerously-skip-permissions",
            "--include-partial-messages",
            "--settings",
            r#"{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"failIfUnavailable":true}}"#,
        ]
    );
    assert_eq!(fake.read("cwd").unwrap().trim(), fake.path()); // written before `args`
    p.close();
}

// §9.6: the initialize line is written before the first user line
#[tokio::test(flavor = "multi_thread")]
async fn initialize_is_written_before_the_first_user_line() {
    let fake = Fake::new();
    let (p, _rx) = fake.spawn();
    p.send_user("u1", "hello", &[]).unwrap();
    let input = until("two lines", || Some(fake.input()).filter(|i| i.len() >= 2)).await;
    let init: Value = serde_json::from_str(&input[0]).unwrap();
    assert_eq!(init["type"], "control_request");
    assert_eq!(init["request"], crate::claude::control::initialize(&session()));
    assert_eq!(init["request_id"].as_str().unwrap().len(), 13);
    assert_eq!(
        input[1],
        r#"{"type":"user","uuid":"u1","message":{"role":"user","content":"hello"},"parent_tool_use_id":null,"origin":{"kind":"human"}}"#
    );
}

// §9.6: a can_use_tool answered with Always carries the suggestions and toolUseID
#[tokio::test(flavor = "multi_thread")]
async fn always_answers_with_the_suggestions_and_tool_use_id() {
    let fake = Fake::new();
    fake.events(&[can_use_tool("r1", "Bash")]);
    let (_p, mut rx) = fake.spawn();
    let Some(Event::Approval(a)) = next(&mut rx).await else {
        panic!("an approval")
    };
    assert_eq!((a.tool_name.as_str(), &a.input), ("Bash", &json!({"command": "ls"})));
    let suggestions = can_use_tool("r1", "Bash")["request"]["permission_suggestions"].clone();
    assert_eq!(a.suggestions.as_ref(), Some(&suggestions));
    a.answer.send(Decision::Always).unwrap();
    assert_eq!(
        fake.response("r1").await,
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "r1", "response": {
            "behavior": "allow", "updatedInput": {"command": "ls"}, "updatedPermissions": suggestions,
            "toolUseID": "toolu_1"
        }}})
    );
}

// §9.6: a control_cancel_request produces a deny
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_request_denies() {
    let fake = Fake::new();
    fake.events(&[
        can_use_tool("r2", "Write"),
        json!({"type": "control_cancel_request", "request_id": "r2"}),
    ]);
    let (_p, mut rx) = fake.spawn();
    let Some(Event::Approval(a)) = next(&mut rx).await else {
        panic!("an approval")
    };
    tokio::time::timeout(Duration::from_secs(5), a.cancelled.cancelled())
        .await
        .unwrap();
    assert_eq!(
        fake.response("r2").await,
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "r2", "response": {
            "behavior": "deny", "message": "The user said no.", "toolUseID": "toolu_1"
        }}})
    );
    drop(a); // held until here: the deny came from the cancel, not from a dropped answer
}

// §9.6: an unknown subtype produces an error response
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_subtype_gets_an_error() {
    let fake = Fake::new();
    fake.events(&[json!({"type": "control_request", "request_id": "r3", "request": {"subtype": "mcp_message"}})]);
    let (_p, _rx) = fake.spawn();
    assert_eq!(
        fake.response("r3").await,
        json!({"type": "control_response", "response": {
            "subtype": "error", "request_id": "r3", "error": "Unsupported control request subtype: mcp_message"
        }})
    );
}

// R7
#[tokio::test(flavor = "multi_thread")]
async fn a_duplicate_request_in_flight_is_ignored() {
    let fake = Fake::new();
    fake.events(&[
        can_use_tool("r4", "Bash"),
        can_use_tool("r4", "Bash"),
        json!({"type": "system", "subtype": "status"}),
    ]);
    let (_p, mut rx) = fake.spawn();
    let Some(Event::Approval(_a)) = next(&mut rx).await else {
        panic!("an approval")
    };
    assert!(matches!(next(&mut rx).await, Some(Event::Message(m)) if m["subtype"] == "status"));
}

// R4, R11
#[tokio::test(flavor = "multi_thread")]
async fn control_traffic_stays_out_of_the_messages() {
    let fake = Fake::new();
    let init = json!({"type": "system", "subtype": "init", "session_id": "s1", "claude_code_version": "2.1.0"});
    let delta = json!({"type": "stream_event", "event": {"type": "content_block_start"}, "parent_tool_use_id": null});
    fake.events(&[
        init.clone(),
        json!({"type": "keep_alive"}),
        json!({"type": "transcript_mirror"}),
        Value::String("not json".into()),
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": "nobody"}}),
        delta.clone(),
    ])
    .set("quit", "0");
    let (_p, mut rx) = fake.spawn();
    let got: Vec<Value> = drain(&mut rx)
        .await
        .into_iter()
        .map(|e| match e {
            Event::Message(m) => m,
            e => panic!("{e:?}"),
        })
        .collect();
    assert_eq!(got, [init, delta]);
}

// R5, R6
#[tokio::test(flavor = "multi_thread")]
async fn control_requests_round_trip() {
    let fake = Fake::new();
    fake.set(
        "init",
        r#"{"models":[{"value":"default","displayName":"Default","description":"Opus 5.5 · Best","supportsEffort":true,"supportedEffortLevels":["low","high"]}]}"#,
    );
    let (p, _rx) = fake.spawn_with(Kind::Models, &plain());
    let init = p.initialize().await.unwrap();
    assert_eq!(init.models.len(), 1);
    assert_eq!(init.models[0].description, "Opus 5.5 · Best");
    assert_eq!(
        init.models[0].supported_effort_levels,
        Some(vec!["low".into(), "high".into()])
    );
    p.interrupt().await.unwrap();
    p.set_permission_mode(Mode::AcceptEdits).await.unwrap();
    p.set_model(None).await.unwrap();
    p.set_model(Some("opus")).await.unwrap();
    p.apply_flag_settings(Effort::Default).await.unwrap();
    p.apply_flag_settings(Effort::Xhigh).await.unwrap();
    assert_eq!(p.stop_task("t1").await.unwrap_err().to_string(), "No such task");
    let sent: Vec<Value> = fake
        .input()
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["request"].clone())
        .collect();
    assert_eq!(
        sent,
        [
            json!({"subtype": "initialize"}),
            json!({"subtype": "interrupt"}),
            json!({"subtype": "set_permission_mode", "mode": "acceptEdits"}),
            json!({"subtype": "set_model"}),
            json!({"subtype": "set_model", "model": "opus"}),
            json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": null}}),
            json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": "xhigh"}}),
            json!({"subtype": "stop_task", "task_id": "t1"}),
        ]
    );
    p.close();
    assert_eq!(p.interrupt().await.unwrap_err().to_string(), NOT_RUNNING);
    assert_eq!(p.send_user("u", "x", &[]).unwrap_err().to_string(), NOT_RUNNING);
}

// R10
#[tokio::test(flavor = "multi_thread")]
async fn an_abnormal_exit_fails_with_the_stderr_tail() {
    let fake = Fake::new();
    fake.set("stderr", "  boom\n").set("quit", "3");
    let (p, mut rx) = fake.spawn();
    let all = drain(&mut rx).await;
    assert!(
        matches!(&all[..], [Event::Failed(m)] if m == "Claude Code process exited with code 3. stderr: boom"),
        "{all:?}"
    );
    // what get_models (R30) would show
    assert_eq!(
        p.initialize().await.unwrap_err().to_string(),
        "Claude Code process exited with code 3. stderr: boom"
    );
    assert_eq!(p.interrupt().await.unwrap_err().to_string(), NOT_RUNNING);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signal_fails_with_its_name() {
    let fake = Fake::new();
    fake.set("kill_self", "");
    let (_p, mut rx) = fake.spawn();
    let all = drain(&mut rx).await;
    assert!(
        matches!(&all[..], [Event::Failed(m)] if m == "Claude Code process terminated by signal SIGKILL"),
        "{all:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spawn_failure_is_the_only_event() {
    let (p, mut rx) = {
        let _lock = test_lock();
        let _bin = override_var("CLAUDE_BIN", Some("/no/such/claude"));
        ClaudeProcess::spawn(Spawn {
            settings: &plain(),
            cwd: "/",
            repo: "/",
            kind: Kind::Models,
        })
    };
    let failed = "Failed to spawn Claude Code process: spawn /no/such/claude ENOENT";
    let all = drain(&mut rx).await;
    assert!(matches!(&all[..], [Event::Failed(m)] if m == failed), "{all:?}");
    assert_eq!(p.initialize().await.unwrap_err().to_string(), failed);
    assert_eq!(p.send_user("u", "x", &[]).unwrap_err().to_string(), NOT_RUNNING);
    p.close();
}

// R9: closing is silent, and SIGTERM comes 2 s after stdin closed
#[tokio::test(flavor = "multi_thread")]
async fn close_is_silent_and_terminates_after_2s() {
    let fake = Fake::new();
    fake.set("hang", "");
    let (p, mut rx) = fake.spawn();
    until("init", || Some(fake.input()).filter(|i| !i.is_empty())).await;
    let since = Instant::now();
    p.close();
    assert!(drain(&mut rx).await.is_empty());
    let took = since.elapsed();
    assert!(fake.read("eof").is_some());
    assert!(
        took >= Duration::from_millis(1900) && took < Duration::from_millis(4500),
        "{took:?}"
    );
}

// R9: SIGKILL 5 s after an ignored SIGTERM
#[tokio::test(flavor = "multi_thread")]
async fn close_kills_what_ignores_sigterm() {
    let fake = Fake::new();
    fake.set("ignore_term", "");
    let (p, mut rx) = fake.spawn();
    until("init", || Some(fake.input()).filter(|i| !i.is_empty())).await;
    let since = Instant::now();
    drop(p); // the last handle closes it
    assert!(drain(&mut rx).await.is_empty());
    let took = since.elapsed();
    assert!(
        took >= Duration::from_millis(6900) && took < Duration::from_millis(10_000),
        "{took:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn clones_share_one_process() {
    let fake = Fake::new();
    let (p, mut rx) = fake.spawn();
    let q = p.clone();
    assert!(p.same(&q));
    let other = Fake::new();
    assert!(!p.same(&other.spawn().0));
    drop(p);
    q.send_user("u1", "still open", &[]).unwrap();
    until("the user line", || Some(fake.input()).filter(|i| i.len() >= 2)).await;
    drop(q);
    assert!(drain(&mut rx).await.is_empty());
    assert!(fake.read("eof").is_some());
}
