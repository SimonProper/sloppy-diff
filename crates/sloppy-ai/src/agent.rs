//! owner: D4-WP1 — 40 §6.2 R6–R12: AgentOptions, run_agent, AgentRun
//! `AgentEvent` is the shared contract (02 §3.8); both adapters normalise into it.
//! Also the R73 plumbing both adapters share: `launch` (spawn, stdin, stderr, cancel) and `lines`.

use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use futures::stream::{BoxStream, Stream, StreamExt};
use sloppy_core::js::to_fixed;
use sloppy_core::process::{Cmd, Exited, Killer, Spawned, StderrTail};
use sloppy_core::types::AgentProvider;
use sloppy_core::{Error, Failure, Result, log};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::ChildStdout;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Thinking,
    Text,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Thinking,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContentBlock {
    pub kind: BlockKind,
    /// a tool block's text is `describe_tool`'s (`Reading <path>`, …)
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    Init {
        session_id: Option<String>,
        model: Option<String>,
    },
    Delta {
        channel: Channel,
        text: String,
    },
    ThinkingTokens {
        tokens: u64,
    },
    Content {
        blocks: Vec<ContentBlock>,
        context_tokens: Option<u64>,
    },
    Result {
        text: Option<String>,
        structured: Option<serde_json::Value>,
        session_id: Option<String>,
        session_cost: Option<f64>,
        /// kept for the contract, never set (40 note 2)
        turn_cost: Option<f64>,
        thinking_tokens: Option<u64>,
        context_tokens: Option<u64>,
        error: Option<String>,
    },
}

pub struct AgentOptions {
    pub provider: AgentProvider,
    pub cwd: PathBuf,
    pub root: PathBuf,
    pub dirs: Vec<PathBuf>,
    pub input: String,
    /// image files sent with `input` (`paths::images_dir()`)
    pub images: Vec<PathBuf>,
    pub system: Option<String>,
    pub model: Option<String>,
    /// Claude only
    pub effort: Option<String>,
    pub resume: Option<String>,
    /// minified JSON, 40 Appendix C
    pub schema: Option<&'static str>,
    /// Claude only
    pub thinking: bool,
    /// Claude only: the user's settings too (their skills, plugins and hooks), not only the project's
    pub user_settings: bool,
    /// the old AbortSignal
    pub cancel: CancellationToken,
    pub on_spawn_error: Box<dyn FnOnce(std::io::Error) + Send>,
}

pub struct AgentRun {
    pub events: AgentEvents,
    /// kill() = SIGTERM once, a no-op after exit
    pub child: Killer,
    /// get() = the last 2000 chars of stderr
    pub stderr: StderrTail,
    /// wait() -> None = could not start or killed by a signal
    pub exited: Exited,
}

/// The run's events; dropping it before the end kills the child if it is still running (D4-R73 step 3).
pub struct AgentEvents {
    inner: BoxStream<'static, AgentEvent>,
    killer: Killer,
    /// The stream ended (stdout EOF): the child is exiting on its own, so Drop leaves it alone.
    ended: bool,
}

impl Stream for AgentEvents {
    type Item = AgentEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<AgentEvent>> {
        let next = self.inner.poll_next_unpin(cx);
        if let Poll::Ready(None) = next {
            self.ended = true;
        }
        next
    }
}

impl Drop for AgentEvents {
    fn drop(&mut self) {
        if !self.ended {
            self.killer.kill(); // a no-op once the child has exited
        }
    }
}

/// What an adapter hands back to `run_agent` (Claude in `claude.rs`, Codex in `codex.rs`).
pub(crate) struct Started {
    pub events: BoxStream<'static, AgentEvent>,
    pub child: Killer,
    pub stderr: StderrTail,
    pub exited: Exited,
}

/// Already cancelled → `Err("Generation cancelled")` without spawning (D4-R6); spawn failure → Ok (D4-R12).
pub async fn run_agent(o: AgentOptions) -> Result<AgentRun> {
    if o.cancel.is_cancelled() {
        return Err(Error::msg("Generation cancelled"));
    }
    let scope = match o.provider {
        AgentProvider::Claude => "claude",
        AgentProvider::Codex => "codex",
    };
    let model = o.model.as_deref().filter(|m| !m.is_empty()).map(|m| format!(" {m}"));
    let resumed = if o.resume.as_deref().is_some_and(|r| !r.is_empty()) {
        ", resumed,"
    } else {
        ""
    };
    log(
        scope,
        &format!("starting{}{resumed} in {}", model.unwrap_or_default(), o.root.display()),
    );
    let since = Instant::now();
    let started = match o.provider {
        AgentProvider::Claude => crate::claude::run(o),
        AgentProvider::Codex => crate::codex::run(o).await?,
    };
    let exited = started.exited.clone();
    sloppy_core::spawn(async move {
        let code = exited.wait().await.map_or("null".into(), |c| c.to_string());
        let secs = to_fixed(since.elapsed().as_secs_f64(), 1);
        log(scope, &format!("exited with code {code} after {secs}s"));
    });
    Ok(AgentRun {
        events: AgentEvents {
            inner: logged(scope, started.events),
            killer: started.child.clone(),
            ended: false,
        },
        child: started.child,
        stderr: started.stderr,
        exited: started.exited,
    })
}

/// D4-R7: passes the events through, logging each tool block and how the run ended.
fn logged(scope: &'static str, events: BoxStream<'static, AgentEvent>) -> BoxStream<'static, AgentEvent> {
    events
        .inspect(move |event| match event {
            AgentEvent::Content { blocks, .. } => {
                for b in blocks.iter().filter(|b| b.kind == BlockKind::Tool) {
                    log(scope, &b.text);
                }
            }
            AgentEvent::Result {
                error, session_cost, ..
            } => match (error, session_cost) {
                (Some(e), _) if !e.is_empty() => log(scope, &format!("failed: {e}")),
                (_, Some(cost)) => log(scope, &format!("done ${}", to_fixed(*cost, 3))),
                _ => log(scope, "done"),
            },
            _ => {}
        })
        .boxed()
}

/// A spawned child's pipes and handles, or child-less stand-ins when the spawn failed.
pub(crate) struct Launched {
    /// None when the spawn failed
    pub stdout: Option<ChildStdout>,
    pub killer: Killer,
    pub stderr: StderrTail,
    /// the raw exit code; Codex wraps it to run its cleanup first (D4-R24)
    pub exited: Exited,
}

/// D4-R73 steps 1, 2, 5 (shared by both adapters). `input` is written by its own task and stdin
/// closed, errors ignored (R8); stderr keeps its last 2000 chars (R10); `cancel` sends SIGTERM, also
/// when it fired during setup (R11). A failed spawn calls `on_spawn_error` once and returns the
/// C-WP5 `Default` stand-ins with `exited` = None (R12).
pub(crate) fn launch(
    cmd: Cmd,
    input: String,
    cancel: &CancellationToken,
    on_spawn_error: Box<dyn FnOnce(std::io::Error) + Send>,
) -> Launched {
    match cmd.kill_on_drop(false).stdin(input).spawn() {
        Ok(Spawned {
            mut child,
            killer,
            exited,
        }) => {
            let stdout = child.stdout.take();
            let stderr = child
                .stderr
                .take()
                .map(|e| StderrTail::capture(e, 2000, None))
                .unwrap_or_default();
            let (cancel, kill, done) = (cancel.clone(), killer.clone(), exited.clone());
            sloppy_core::spawn(async move {
                tokio::select! {
                    _ = cancel.cancelled() => kill.kill(),
                    _ = done.wait() => {}
                }
            });
            Launched {
                stdout,
                killer,
                stderr,
                exited,
            }
        }
        Err(e) => {
            on_spawn_error(spawn_error(e));
            Launched {
                stdout: None,
                killer: Killer::default(),
                stderr: StderrTail::default(),
                exited: Exited::new(async { None }),
            }
        }
    }
}

/// The io error carrying Node's message (`spawn claude ENOENT`), for `Couldn't start <label>: <message>`.
fn spawn_error(e: Error) -> std::io::Error {
    match e {
        Error::Process(p) => match p.failure {
            Failure::Spawn(kind) => std::io::Error::new(kind, p.message()),
            _ => std::io::Error::other(p.message()),
        },
        e => std::io::Error::other(e.to_string()),
    }
}

/// D4-R73 step 3: stdout line by line, lossy UTF-8, without the line break.
pub(crate) fn lines(stdout: Option<ChildStdout>) -> impl Stream<Item = String> + Send + 'static {
    async_stream::stream! {
        if let Some(out) = stdout {
            let mut reader = BufReader::new(out);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
                        let line = line.strip_suffix(b"\r").unwrap_or(line);
                        yield String::from_utf8_lossy(line).into_owned();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lines_split_and_strip_line_breaks() {
        let mut spawned = Cmd::new("/bin/sh")
            .args(["-c", r"printf 'a\r\nb\n\377\nlast'"])
            .spawn()
            .unwrap();
        let got: Vec<String> = lines(spawned.child.stdout.take()).collect().await;
        assert_eq!(got, ["a", "b", "\u{fffd}", "last"]);
        assert!(lines(None).collect::<Vec<_>>().await.is_empty());
    }

    #[tokio::test]
    async fn a_failed_spawn_reports_once_with_node_words() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = seen.clone();
        let l = launch(
            Cmd::new("/no/such/claude"),
            "x".into(),
            &CancellationToken::new(),
            Box::new(move |e| record.lock().unwrap().push((e.kind(), e.to_string()))),
        );
        assert!(l.stdout.is_none());
        assert_eq!(l.exited.wait().await, None);
        l.killer.kill();
        assert_eq!(l.stderr.get(), "");
        assert_eq!(
            *seen.lock().unwrap(),
            [(std::io::ErrorKind::NotFound, "spawn /no/such/claude ENOENT".to_string())]
        );
    }
}
