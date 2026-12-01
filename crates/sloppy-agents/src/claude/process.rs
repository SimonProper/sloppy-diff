//! owner: D8-WP1 — 80 §6.1: spawn, NDJSON reader/writer, close escalation (R1, R4–R10)
//! One `claude` process speaking stream-json. A writer task owns stdin and writes lines in send order,
//! so `initialize` always goes first (R5). A reader task owns stdout: it settles control traffic itself
//! and hands everything else, in order, to the session's pump as `Event`s. The last handle dropped
//! closes the process (R9).

use std::collections::HashMap;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use serde_json::{Value, json};
use sloppy_core::process::{Cmd, Killer, StderrTail};
use sloppy_core::types::{AgentSettings, Decision, Effort, Mode};
use sloppy_core::{Error, Result, log};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, ChildStdout};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::argv::{self, Kind};
use super::control::{self, Incoming, InitResponse};

const NOT_RUNNING: &str = "Claude Code isn't running";

/// What to run (R1–R3).
pub(crate) struct Spawn<'a> {
    pub settings: &'a AgentSettings,
    pub cwd: &'a str,
    /// the main checkout, for the wrapper's `{repo}`
    pub repo: &'a str,
    pub kind: Kind,
}

/// For the pump, in stdout order.
#[derive(Debug)]
pub(crate) enum Event {
    /// R11: any stdout object that isn't control traffic
    Message(Value),
    /// R7/R40: a `can_use_tool` to decide
    Approval(Approval),
    /// R10: the process failed (spawn or abnormal exit) without being closed; always the last event
    Failed(String),
}

/// R7: answer through `answer`. `cancelled` fires on a `control_cancel_request` or when the process
/// ends; either already answered Deny (R40 step 3). A dropped `answer` is a Deny too.
#[derive(Debug)]
pub(crate) struct Approval {
    pub tool_name: String,
    pub input: Value,
    pub suggestions: Option<Value>,
    pub cancelled: CancellationToken,
    pub answer: oneshot::Sender<Decision>,
}

/// A handle on one process (TS `query`). Clones share it; the last one dropped closes it.
#[derive(Clone)]
pub(crate) struct ClaudeProcess(Arc<Handle>);

struct Handle(Arc<Inner>);

impl Drop for Handle {
    fn drop(&mut self) {
        self.0.close();
    }
}

type Reply = Result<Value, String>;

struct Inner {
    lines: mpsc::UnboundedSender<String>,
    /// close(): the writer flushes what is queued, then drops stdin
    closing: CancellationToken,
    state: Mutex<State>,
    init: Mutex<Option<oneshot::Receiver<Reply>>>,
    killer: Killer,
    status: Shared<BoxFuture<'static, Option<ExitStatus>>>,
    /// makes `status` SIGKILL the child (R9's last step)
    kill9: Mutex<Option<oneshot::Sender<()>>>,
}

#[derive(Default)]
struct State {
    /// our control requests awaiting their control_response
    pending: HashMap<String, oneshot::Sender<Reply>>,
    /// incoming can_use_tool requests in flight
    approvals: HashMap<String, CancellationToken>,
    /// stdout ended: requests fail at once
    ended: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ClaudeProcess {
    /// R1–R5: spawns and writes `initialize`. Never fails: a spawn failure is the receiver's only event.
    pub(crate) fn spawn(opts: Spawn<'_>) -> (ClaudeProcess, mpsc::UnboundedReceiver<Event>) {
        let (argv, shown) = argv::argv(opts.settings, opts.cwd, opts.repo, &opts.kind);
        log(
            "agent",
            &format!("starting {} in {}", argv[..shown].join(" "), opts.cwd),
        );
        let vars: Vec<(String, String)> = std::env::vars_os()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
            .collect();
        let mut cmd = Cmd::new(&argv[0]).args(&argv[1..]).cwd(opts.cwd).kill_on_drop(false);
        for (k, v) in argv::env_changes(&vars) {
            cmd = match v {
                Some(v) => cmd.env(k, v),
                None => cmd.env_remove(k),
            };
        }

        let (events, events_rx) = mpsc::unbounded_channel();
        let (lines, lines_rx) = mpsc::unbounded_channel();
        let (init, init_rx) = oneshot::channel();
        let init_id = control::request_id();
        let _ = lines.send(control::control_request(&init_id, control::initialize(&opts.kind)) + "\n");
        let mut state = State::default();
        state.pending.insert(init_id, init);
        let (kill9, kill9_rx) = oneshot::channel::<()>();

        let (spawned, failed) = match cmd.spawn() {
            Ok(s) => (Some(s), None),
            Err(e) => {
                let os = match e {
                    Error::Process(p) => p.message(),
                    e => e.to_string(),
                };
                (None, Some(format!("Failed to spawn Claude Code process: {os}")))
            }
        };
        let (killer, status, pipes) = match spawned {
            Some(s) => {
                let mut child = s.child;
                let pipes = (
                    child.stdin.take(),
                    child.stdout.take(),
                    child.stderr.take().map(|e| StderrTail::capture(e, 2048, Some("agent"))),
                );
                let status = async move {
                    tokio::select! {
                        s = child.wait() => s.ok(),
                        Ok(()) = kill9_rx => {
                            let _ = child.start_kill();
                            child.wait().await.ok()
                        }
                    }
                };
                (s.killer, status.boxed().shared(), Some(pipes))
            }
            None => (Killer::default(), async { None }.boxed().shared(), None),
        };
        let inner = Arc::new(Inner {
            lines,
            closing: CancellationToken::new(),
            state: Mutex::new(state),
            init: Mutex::new(Some(init_rx)),
            killer,
            status,
            kill9: Mutex::new(Some(kill9)),
        });
        match (pipes, failed) {
            (Some((stdin, stdout, stderr)), _) => {
                sloppy_core::spawn(write(stdin, lines_rx, inner.closing.clone()));
                sloppy_core::spawn(read(inner.clone(), stdout, stderr.unwrap_or_default(), events));
            }
            (None, failed) => {
                let failed = failed.unwrap_or_else(|| NOT_RUNNING.into());
                inner.end(&failed);
                let _ = events.send(Event::Failed(failed));
            }
        }
        (ClaudeProcess(Arc::new(Handle(inner))), events_rx)
    }

    fn inner(&self) -> &Arc<Inner> {
        &(self.0).0
    }

    /// R39: whether `other` is a handle on this same process.
    pub(crate) fn same(&self, other: &ClaudeProcess) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// R8
    pub(crate) fn send_user(&self, id: &str, text: &str, images: &[String]) -> Result<()> {
        let inner = self.inner();
        if inner.closing.is_cancelled() || lock(&inner.state).ended {
            return Err(Error::msg(NOT_RUNNING));
        }
        inner.write(control::user_message(id, text, images));
        Ok(())
    }

    /// R5/R30: the response to the `initialize` written at spawn. Once per process.
    pub(crate) async fn initialize(&self) -> Result<InitResponse> {
        let rx = lock(&self.inner().init).take().ok_or_else(|| Error::msg(NOT_RUNNING))?;
        match rx.await {
            Ok(Ok(Value::Null)) => Ok(InitResponse::default()),
            Ok(Ok(v)) => Ok(serde_json::from_value(v)?),
            Ok(Err(e)) => Err(Error::msg(e)),
            Err(_) => Err(Error::msg(NOT_RUNNING)),
        }
    }

    /// R6
    pub(crate) async fn interrupt(&self) -> Result<()> {
        self.request(json!({"subtype": "interrupt"})).await
    }

    pub(crate) async fn set_permission_mode(&self, mode: Mode) -> Result<()> {
        self.request(json!({"subtype": "set_permission_mode", "mode": mode}))
            .await
    }

    /// `None` (the `default` model) leaves the `model` key out.
    pub(crate) async fn set_model(&self, model: Option<&str>) -> Result<()> {
        let mut r = json!({"subtype": "set_model"});
        if let Some(m) = model {
            r["model"] = m.into();
        }
        self.request(r).await
    }

    /// `effortLevel` is null for `default`.
    pub(crate) async fn apply_flag_settings(&self, effort: Effort) -> Result<()> {
        let level = (effort != Effort::Default).then_some(effort);
        self.request(json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": level}}))
            .await
    }

    pub(crate) async fn stop_task(&self, task_id: &str) -> Result<()> {
        self.request(json!({"subtype": "stop_task", "task_id": task_id})).await
    }

    /// R6: an `error` reply fails with its text; a closed or ended process with "Claude Code isn't running".
    async fn request(&self, request: Value) -> Result<()> {
        let inner = self.inner();
        let id = control::request_id();
        let (reply, rx) = oneshot::channel();
        {
            let mut state = lock(&inner.state);
            if inner.closing.is_cancelled() || state.ended {
                return Err(Error::msg(NOT_RUNNING));
            }
            state.pending.insert(id.clone(), reply);
        }
        inner.write(control::control_request(&id, request));
        match rx.await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(Error::msg(e)),
            Err(_) => Err(Error::msg(NOT_RUNNING)),
        }
    }

    /// R9: silent; returns at once, the escalation runs on its own.
    pub(crate) fn close(&self) {
        self.inner().close();
    }
}

impl Inner {
    fn write(&self, line: String) {
        let _ = self.lines.send(line + "\n");
    }

    /// R9: close stdin; SIGTERM after 2000 ms, SIGKILL 5000 ms later.
    fn close(&self) {
        if self.closing.is_cancelled() {
            return;
        }
        self.closing.cancel();
        let (status, killer, kill9) = (self.status.clone(), self.killer.clone(), lock(&self.kill9).take());
        sloppy_core::spawn(async move {
            let exited = |ms| tokio::time::timeout(Duration::from_millis(ms), status.clone());
            if exited(2000).await.is_ok() {
                return;
            }
            killer.kill();
            if exited(5000).await.is_ok() {
                return;
            }
            if let Some(k) = kill9 {
                let _ = k.send(());
            }
            status.await;
        });
    }

    /// Stdout ended: pending requests fail with `reason`, approvals in flight are cancelled (Deny).
    fn end(&self, reason: &str) {
        let mut state = lock(&self.state);
        state.ended = true;
        for (_, reply) in state.pending.drain() {
            let _ = reply.send(Err(reason.to_string()));
        }
        for cancelled in state.approvals.values() {
            cancelled.cancel();
        }
    }

    fn take(self: &Arc<Self>, incoming: Incoming, events: &mpsc::UnboundedSender<Event>) {
        match incoming {
            Incoming::Message(m) => {
                // 80 §12.8
                if m["type"] == "system"
                    && m["subtype"] == "init"
                    && let Some(v) = m["claude_code_version"].as_str()
                {
                    log("agent", &format!("Claude Code {v}"));
                }
                let _ = events.send(Event::Message(m));
            }
            Incoming::Response { id, result } => {
                if let Some(reply) = lock(&self.state).pending.remove(&id) {
                    let _ = reply.send(result);
                }
            }
            Incoming::CanUseTool {
                id,
                tool_name,
                input,
                suggestions,
                tool_use_id,
            } => {
                let cancelled = CancellationToken::new();
                {
                    let mut state = lock(&self.state);
                    if state.approvals.contains_key(&id) {
                        return; // R7: a duplicate of one still in flight
                    }
                    state.approvals.insert(id.clone(), cancelled.clone());
                }
                let (answer, decided) = oneshot::channel();
                let _ = events.send(Event::Approval(Approval {
                    tool_name,
                    input: input.clone(),
                    suggestions: suggestions.clone(),
                    cancelled: cancelled.clone(),
                    answer,
                }));
                let inner = self.clone();
                sloppy_core::spawn(async move {
                    let decision = tokio::select! {
                        d = decided => d.unwrap_or(Decision::Deny),
                        _ = cancelled.cancelled() => Decision::Deny,
                    };
                    lock(&inner.state).approvals.remove(&id);
                    inner.write(control::permission_response(
                        &id,
                        decision,
                        input,
                        suggestions,
                        tool_use_id.as_deref(),
                    ));
                });
            }
            Incoming::Cancel(id) => {
                if let Some(cancelled) = lock(&self.state).approvals.get(&id) {
                    cancelled.cancel();
                }
            }
            Incoming::Unsupported { id, subtype } => self.write(control::unsupported(&id, &subtype)),
            Incoming::Ignored => {}
        }
    }
}

/// Lines in send order until close; a dead child's broken pipe is reported by its exit (02 §11 rule 6).
async fn write(stdin: Option<ChildStdin>, mut lines: mpsc::UnboundedReceiver<String>, closing: CancellationToken) {
    let Some(mut stdin) = stdin else { return };
    loop {
        let line = tokio::select! {
            biased;
            line = lines.recv() => line,
            _ = closing.cancelled() => None,
        };
        let Some(line) = line else { break };
        let _ = stdin.write_all(line.as_bytes()).await;
    }
}

/// R4, R10: stdout until EOF, then the ending.
async fn read(
    inner: Arc<Inner>,
    stdout: Option<ChildStdout>,
    stderr: StderrTail,
    events: mpsc::UnboundedSender<Event>,
) {
    if let Some(out) = stdout {
        let mut reader = BufReader::new(out);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf);
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match control::parse(line) {
                Some(incoming) => inner.take(incoming, &events),
                None => log("agent", &format!("skipped a stdout line that isn't JSON: {line}")),
            }
        }
    }
    let status = inner.status.clone().await;
    // the SDK waits up to 200 ms for stderr to close before it reports the exit
    let _ = tokio::time::timeout(Duration::from_millis(200), stderr.closed()).await;
    let failed = if inner.closing.is_cancelled() {
        None
    } else {
        exit_error(status, &stderr.get())
    };
    inner.end(failed.as_deref().unwrap_or(NOT_RUNNING));
    if let Some(failed) = failed {
        let _ = events.send(Event::Failed(failed));
    }
}

/// R10: None for a clean exit.
fn exit_error(status: Option<ExitStatus>, stderr: &str) -> Option<String> {
    let status = status?;
    let tail = stderr.trim();
    let suffix = if tail.is_empty() {
        String::new()
    } else {
        format!(". stderr: {tail}")
    };
    match (status.code(), status.signal()) {
        (Some(0), _) | (None, None) => None,
        (Some(code), _) => Some(format!("Claude Code process exited with code {code}{suffix}")),
        (None, Some(sig)) => Some(format!(
            "Claude Code process terminated by signal {}{suffix}",
            signal_name(sig)
        )),
    }
}

/// Node's `signalCode`.
fn signal_name(sig: i32) -> String {
    let name = match sig {
        libc::SIGHUP => "SIGHUP",
        libc::SIGINT => "SIGINT",
        libc::SIGQUIT => "SIGQUIT",
        libc::SIGILL => "SIGILL",
        libc::SIGTRAP => "SIGTRAP",
        libc::SIGABRT => "SIGABRT",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGKILL => "SIGKILL",
        libc::SIGUSR1 => "SIGUSR1",
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGUSR2 => "SIGUSR2",
        libc::SIGPIPE => "SIGPIPE",
        libc::SIGALRM => "SIGALRM",
        libc::SIGTERM => "SIGTERM",
        libc::SIGXCPU => "SIGXCPU",
        libc::SIGXFSZ => "SIGXFSZ",
        _ => return format!("SIG{sig}"),
    };
    name.to_string()
}

/// 80 §9.6 protocol goldens, against the fake CLI (`tests/support/fake_claude.sh`).
#[cfg(test)]
mod tests;
