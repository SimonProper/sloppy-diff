//! owner: D4-WP2 — 40 §6.4 R21–R27: codex argv, temp cwd + schema, --json → AgentEvent

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

use futures::stream::StreamExt;
use serde_json::Value;
use sloppy_core::js::{js_number, js_trim};
use sloppy_core::process::{Cmd, Exited, Killer};
use sloppy_core::{Error, Result};

use crate::agent::{AgentEvent, AgentOptions, BlockKind, Channel, ContentBlock, Launched, Started, launch, lines};

/// D4-R21–R27 with the binary from env `CODEX_BIN` (else `codex`); `run_agent` does R6/R7.
pub(crate) async fn run(o: AgentOptions) -> Result<Started> {
    let bin = sloppy_core::env::var("CODEX_BIN").unwrap_or_else(|| "codex".into());
    run_codex_with(bin, o).await
}

async fn run_codex_with(bin: String, o: AgentOptions) -> Result<Started> {
    // D4-R21: dropping `tmp` removes it, so every early return below cleans up.
    let tmp = tempfile::Builder::new().prefix("sloppy-code-codex-").tempdir()?;
    let schema_path = match o.schema {
        Some(schema) => {
            let path = tmp.path().join("output-schema.json");
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?
                .write_all(schema.as_bytes())?;
            Some(path)
        }
        None => None,
    };
    if o.cancel.is_cancelled() {
        return Err(Error::msg("Generation cancelled"));
    }
    // cwd = the temp dir: no .codex config, hooks or plugins from the reviewed repo.
    let cmd = Cmd::new(&bin).args(argv(&o, schema_path.as_deref())).cwd(tmp.path());
    let input = stdin_of(&o);
    let AgentOptions {
        model,
        cancel,
        on_spawn_error,
        schema,
        ..
    } = o;
    let Launched {
        stdout,
        killer,
        stderr,
        exited: raw,
    } = launch(cmd, input, &cancel, on_spawn_error);

    // D4-R24: `exited` resolves only after the temp dir is gone (errors ignored by TempDir's drop).
    let waiter = sloppy_core::spawn(async move {
        let code = raw.wait().await;
        drop(tmp);
        code
    });
    let exited = Exited::new(async move { waiter.await.ok().flatten() });

    let (guard, tail, done) = (KillOnDrop(killer.clone()), stderr.clone(), exited.clone());
    let events = async_stream::stream! {
        let _guard = guard;
        let mut parser = CodexParser::new(model);
        let mut lines = std::pin::pin!(lines(stdout));
        while let Some(line) = lines.next().await {
            for event in parser.line(&line) {
                yield event;
            }
        }
        // Node's `close`: the exit and stderr's EOF (Exited alone can beat the stderr reader).
        let code = done.wait().await;
        tail.closed().await;
        if let Some(event) = parser.finish(code, &tail.get(), cancel.is_cancelled(), schema.is_some()) {
            yield event;
        }
    };
    Ok(Started {
        events: events.boxed(),
        child: killer,
        stderr,
        exited,
    })
}

/// Dropping the stream early kills a child that is still running (D4-R24); a no-op after exit.
struct KillOnDrop(Killer);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        self.0.kill();
    }
}

/// D4-R22.
fn argv(o: &AgentOptions, schema: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["--no-daemon".into(), "exec".into()];
    if o.resume.is_some() {
        args.push("resume".into());
    } else if !o.images.is_empty() {
        // one value, before a flag: `--image` takes several, and would take `resume` or `-` too. Not on a resume,
        // which has no such option: `stdin_of` names the files there
        let list: Vec<String> = o.images.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        args.push(format!("--image={}", list.join(",")).into());
    }
    args.extend(
        [
            "--json",
            "--skip-git-repo-check",
            "--ignore-user-config",
            "--ignore-rules",
            "-c",
            "sandbox_mode=\"read-only\"",
            "-c",
            "approval_policy=\"never\"",
            "-c",
            "sandbox_workspace_write.network_access=false",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "mcp_servers={}",
            "--disable",
            "apps",
            "--disable",
            "hooks",
            "--disable",
            "plugins",
        ]
        .map(OsString::from),
    );
    if let Some(model) = &o.model {
        args.extend(["--model".into(), model.into()]);
    }
    if let Some(path) = schema {
        args.extend(["--output-schema".into(), path.into()]);
    }
    if let Some(id) = &o.resume {
        args.push(id.into());
    }
    args.push("-".into());
    args
}

/// D4-R23: `[system, PREAMBLE, input]`, empty parts dropped, joined by a blank line.
fn stdin_of(o: &AgentOptions) -> String {
    let j = |s: &str| serde_json::to_string(s).expect("a string encodes");
    let root = o.root.to_string_lossy();
    let mut dirs: Vec<String> = Vec::new();
    for d in [&o.root, &o.cwd].into_iter().chain(&o.dirs) {
        let d = d.to_string_lossy().into_owned();
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    let dirs: Vec<String> = dirs.iter().map(|d| j(d)).collect();
    let preamble = format!(
        "You are reviewing source code read-only. The repository is {}. Read source and context from these absolute \
         directories as needed: {}. Do not modify files, execute project scripts, access the network, or use external \
         services.",
        j(&root),
        dirs.join(", ")
    );
    let images = match &o.resume {
        Some(_) if !o.images.is_empty() => {
            let list: Vec<String> = o.images.iter().map(|p| j(&p.to_string_lossy())).collect();
            format!("The user attached these images; view them: {}", list.join(", "))
        }
        _ => String::new(),
    };
    [o.system.as_deref().unwrap_or(""), &preamble, &o.input, &images]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// JS `String(v)`.
fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// D4-R25 `error_text`: a string, or an object's `message` (JS `String()`ed).
fn error_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => o.get("message").map(js_string),
        _ => None,
    }
}

/// `errorText(event.error) || event.message || 'Codex could not complete the turn'`.
fn failure_text(event: &Value) -> String {
    error_text(event.get("error"))
        .filter(|s| !s.is_empty())
        .or_else(|| {
            event
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Into::into)
        })
        .unwrap_or_else(|| "Codex could not complete the turn".into())
}

#[derive(Default)]
struct CodexState {
    session_id: Option<String>,
    failure: Option<String>,
    diagnostic: Option<String>,
    completed: bool,
    context_tokens: Option<u64>,
    final_text: String,
    streamed: HashMap<String, String>,
    finished: HashSet<String>,
    tools: HashSet<String>,
}

/// The `--json` wire protocol without a process (D4-R72).
pub struct CodexParser {
    state: CodexState,
    model: Option<String>,
}

impl CodexParser {
    pub fn new(model: Option<String>) -> CodexParser {
        CodexParser {
            state: CodexState::default(),
            model,
        }
    }

    /// D4-R25–R26: one stdout line → its events. Non-JSON and non-object lines are skipped (D4-R9).
    pub fn line(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(event @ Value::Object(_)) = serde_json::from_str::<Value>(line) else {
            return vec![];
        };
        let s = &mut self.state;
        match event.get("type").and_then(Value::as_str).unwrap_or("") {
            "thread.started" => {
                s.session_id = event.get("thread_id").and_then(Value::as_str).map(Into::into);
                return vec![AgentEvent::Init {
                    session_id: s.session_id.clone(),
                    model: self.model.clone(),
                }];
            }
            "turn.failed" => s.failure = Some(failure_text(&event)),
            // A transport diagnostic can precede a successful reconnect and completed turn.
            "error" => s.diagnostic = Some(failure_text(&event)),
            "turn.completed" => {
                s.completed = true;
                s.diagnostic = None;
                if let Some(usage) = event.get("usage").filter(|u| truthy(u)) {
                    // cached_input_tokens is already part of input_tokens
                    let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
                    s.context_tokens = Some(n("input_tokens") + n("output_tokens"));
                }
            }
            kind if kind.starts_with("item.") => {
                if let Some(item) = event.get("item").filter(|i| truthy(i)) {
                    return self.item(kind == "item.completed", item);
                }
            }
            _ => {}
        }
        vec![]
    }

    /// D4-R26 (JS `??` fallbacks, gaps/D4-WP2.md correction 1).
    fn item(&mut self, completed: bool, item: &Value) -> Vec<AgentEvent> {
        let s = &mut self.state;
        let get = |k: &str| item.get(k).filter(|v| !v.is_null());
        let id = match get("id") {
            Some(id) => js_string(id),
            None => format!(
                "{}:{}",
                item.get("type").map_or("undefined".into(), js_string),
                get("text").or(get("command")).map_or(String::new(), js_string)
            ),
        };
        match item.get("type").and_then(Value::as_str) {
            Some(kind @ ("reasoning" | "agent_message")) => {
                let Some(text) = item.get("text").and_then(Value::as_str) else {
                    return vec![];
                };
                let (channel, block) = match kind {
                    "reasoning" => (Channel::Thinking, BlockKind::Thinking),
                    _ => (Channel::Text, BlockKind::Text),
                };
                let mut events = vec![];
                let previous = s.streamed.get(&id).map_or("", String::as_str);
                let addition = text.strip_prefix(previous).unwrap_or("");
                if !addition.is_empty() {
                    events.push(AgentEvent::Delta {
                        channel,
                        text: addition.into(),
                    });
                }
                s.streamed.insert(id.clone(), text.into());
                if completed && s.finished.insert(id) && !text.is_empty() {
                    events.push(AgentEvent::Content {
                        blocks: vec![ContentBlock {
                            kind: block,
                            text: text.into(),
                        }],
                        context_tokens: None,
                    });
                    // The schema constrains only the last agent message, not the commentary before it.
                    if channel == Channel::Text {
                        s.final_text = text.into();
                    }
                }
                events
            }
            Some(kind @ ("command_execution" | "mcp_tool_call")) if s.tools.insert(id.clone()) => {
                s.final_text.clear();
                let text = if kind == "command_execution" {
                    format!(
                        "Running {}",
                        get("command").map_or("read-only command".into(), js_string)
                    )
                } else {
                    let tool = item.get("tool").filter(|t| truthy(t));
                    format!(
                        "Using {}{}",
                        get("server").map_or("tool".into(), js_string),
                        tool.map_or(String::new(), |t| format!(": {}", js_string(t)))
                    )
                };
                vec![AgentEvent::Content {
                    blocks: vec![ContentBlock {
                        kind: BlockKind::Tool,
                        text,
                    }],
                    context_tokens: None,
                }]
            }
            _ => vec![],
        }
    }

    /// D4-R27: the final `result`; None when cancelled.
    pub fn finish(self, code: Option<i32>, stderr: &str, cancelled: bool, schema: bool) -> Option<AgentEvent> {
        if cancelled {
            return None;
        }
        let s = self.state;
        let text = s.final_text;
        let mut failure = s.failure;
        let fallback = |m: String| {
            s.diagnostic
                .clone()
                .unwrap_or_else(|| Some(js_trim(stderr)).filter(|e| !e.is_empty()).map_or(m, Into::into))
        };
        if failure.is_none() && code != Some(0) {
            let code = code.map_or("null".into(), |c| c.to_string());
            failure = Some(fallback(format!("Codex exited with code {code} before finishing")));
        }
        if failure.is_none() && (!s.completed || js_trim(&text).is_empty()) {
            failure = Some(fallback("Codex stopped without a final response".into()));
        }
        let mut structured = None;
        if failure.is_none() && schema {
            match serde_json::from_str(&text) {
                Ok(v) => structured = Some(v),
                Err(_) => failure = Some("Codex returned an invalid structured response".into()),
            }
        }
        Some(AgentEvent::Result {
            text: Some(text),
            structured,
            session_id: s.session_id,
            session_cost: None,
            turn_cost: None,
            thinking_tokens: None,
            context_tokens: s.context_tokens,
            error: failure,
        })
    }
}

#[cfg(test)]
mod tests;
