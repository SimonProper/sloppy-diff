//! owner: D4-WP1 — 40 §6.3 R13–R20, R73: claude argv, stream-json → AgentEvent, describe_tool

use std::path::{Component, PathBuf};

use futures::StreamExt;
use serde_json::Value;
use sloppy_core::env;
use sloppy_core::process::Cmd;

use crate::agent::{AgentEvent, AgentOptions, BlockKind, Channel, ContentBlock, Launched, Started, launch, lines};

const TOOLS: &str = "Read,Grep,Glob";

/// D4-R15: the exact argv, in order.
fn args(o: &AgentOptions) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--verbose",
        "--output-format",
        "stream-json",
        "--include-partial-messages",
    ]
    .map(String::from)
    .into();
    // unique([root, ...dirs]) compared as strings, first occurrence order (JS Set)
    let mut dirs: Vec<String> = Vec::new();
    for d in std::iter::once(&o.root).chain(&o.dirs) {
        let d = d.to_string_lossy().into_owned();
        if !dirs.contains(&d) {
            args.extend(["--add-dir".to_string(), d.clone()]);
            dirs.push(d);
        }
    }
    args.extend(
        [
            "--tools",
            TOOLS,
            "--allowedTools",
            TOOLS,
            "--disallowedTools",
            "Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch",
            "--strict-mcp-config",
        ]
        .map(String::from),
    );
    let sources = if o.user_settings { "user,project,local" } else { "project" };
    args.extend(["--setting-sources".to_string(), sources.to_string()]);
    let mut flag = |name: &str, value: Option<&str>| {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            args.extend([name.to_string(), v.to_string()]);
        }
    };
    flag("--append-system-prompt", o.system.as_deref());
    flag("--thinking-display", o.thinking.then_some("summarized"));
    flag("--model", o.model.as_deref());
    flag("--effort", o.effort.as_deref());
    flag("--resume", o.resume.as_deref());
    flag("--json-schema", o.schema);
    // plain text can't carry an image: the question goes as one stream-json message
    if !o.images.is_empty() {
        args.extend(["--input-format".to_string(), "stream-json".to_string()]);
    }
    args
}

/// What's written to stdin: the question, or with images the one message holding both.
fn stdin_of(o: &AgentOptions) -> String {
    if o.images.is_empty() {
        return o.input.clone();
    }
    let message = serde_json::json!({
        "type": "user",
        "message": {"role": "user", "content": crate::images::content(&o.input, &o.images)},
        "parent_tool_use_id": null,
    });
    format!("{message}\n")
}

/// D4-R14/R73: spawn `CLAUDE_BIN` (else `claude`) in `cwd` with the whole env plus the CLAUDE.md flag.
pub(crate) fn run(o: AgentOptions) -> Started {
    let bin = env::var("CLAUDE_BIN").unwrap_or_else(|| "claude".into());
    let cmd = Cmd::new(bin)
        .args(args(&o))
        .cwd(&o.cwd)
        .env("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD", "1");
    let Launched {
        stdout,
        killer,
        stderr,
        exited,
    } = launch(cmd, stdin_of(&o), &o.cancel, o.on_spawn_error);
    let mut parser = ClaudeParser::new(o.root);
    Started {
        events: lines(stdout)
            .flat_map(move |line| futures::stream::iter(parser.line(&line)))
            .boxed(),
        child: killer,
        stderr,
        exited,
    }
}

/// stream-json lines → `AgentEvent`s, no process involved (D4-R72).
pub struct ClaudeParser {
    root: PathBuf,
}

impl ClaudeParser {
    pub fn new(root: PathBuf) -> ClaudeParser {
        ClaudeParser { root }
    }

    /// D4-R9 + R16–R19: a line that is not a JSON object yields nothing.
    pub fn line(&mut self, line: &str) -> Vec<AgentEvent> {
        match serde_json::from_str::<Value>(line) {
            Ok(m) if m.is_object() => self.message(&m).into_iter().collect(),
            _ => vec![],
        }
    }

    fn message(&self, m: &Value) -> Option<AgentEvent> {
        let str_at = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        match (m["type"].as_str()?, m["subtype"].as_str()) {
            ("system", Some("init")) => Some(AgentEvent::Init {
                session_id: str_at(m, "session_id"),
                model: str_at(m, "model"),
            }),
            ("system", Some("thinking_tokens")) => Some(AgentEvent::ThinkingTokens {
                tokens: number(&m["estimated_tokens"]).unwrap_or(0),
            }),
            ("stream_event", _) => {
                let delta = &m["event"]["delta"];
                if m["event"]["type"] != "content_block_delta" {
                    return None;
                }
                let (channel, text) = match delta["type"].as_str()? {
                    "thinking_delta" => (Channel::Thinking, delta["thinking"].as_str()?),
                    "text_delta" => (Channel::Text, delta["text"].as_str()?),
                    _ => return None,
                };
                (!text.is_empty()).then(|| AgentEvent::Delta {
                    channel,
                    text: text.into(),
                })
            }
            ("assistant", _) => {
                let content = m["message"]["content"].as_array().map_or(&[][..], Vec::as_slice);
                let root = self.root.to_string_lossy();
                let blocks = content
                    .iter()
                    .filter_map(|b| {
                        let nonempty = |k: &str| b[k].as_str().filter(|t| !t.is_empty()).map(str::to_string);
                        let (kind, text) = match b["type"].as_str()? {
                            "thinking" => (BlockKind::Thinking, nonempty("thinking")?),
                            "text" => (BlockKind::Text, nonempty("text")?),
                            "tool_use" => (
                                BlockKind::Tool,
                                describe_tool(b["name"].as_str().unwrap_or("undefined"), &b["input"], &root),
                            ),
                            _ => return None,
                        };
                        Some(ContentBlock { kind, text })
                    })
                    .collect();
                Some(AgentEvent::Content {
                    blocks,
                    context_tokens: claude_tokens(m["message"].get("usage")),
                })
            }
            ("result", _) => Some(AgentEvent::Result {
                text: str_at(m, "result"),
                structured: m.get("structured_output").cloned(),
                session_id: str_at(m, "session_id"),
                session_cost: m["total_cost_usd"].as_f64(),
                turn_cost: None,
                thinking_tokens: number(&m["usage"]["output_tokens_details"]["thinking_tokens"]),
                context_tokens: claude_tokens(m.get("usage")),
                error: truthy(&m["is_error"]).then(|| match &m["result"] {
                    r if truthy(r) => js_string(Some(r)),
                    _ => format!("Claude stopped ({})", js_string(m.get("subtype"))),
                }),
            }),
            _ => None,
        }
    }
}

fn number(v: &Value) -> Option<u64> {
    v.as_f64().map(|n| n as u64)
}

/// D4-R17: None unless one of the four counts is a number; missing ones count as 0.
fn claude_tokens(usage: Option<&Value>) -> Option<u64> {
    let usage = usage?;
    let counts: Vec<f64> = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
        "output_tokens",
    ]
    .iter()
    .filter_map(|k| usage[k].as_f64())
    .collect();
    (!counts.is_empty()).then(|| counts.iter().sum::<f64>() as u64)
}

/// JS truthiness of a JSON value (missing = undefined = false).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// JS `String(v)` / template interpolation; a missing value is `undefined`.
fn js_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.as_f64().map_or_else(|| n.to_string(), sloppy_core::js::js_number),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| if i.is_null() { String::new() } else { js_string(Some(i)) })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// A tool call as one line for the UI (`Reading <path>`, …), paths relative to `root`.
pub fn describe_tool(name: &str, input: &serde_json::Value, root: &str) -> String {
    match name {
        "Read" => format!("Reading {}", rel(root, input.get("file_path"))),
        "Grep" => format!("Searching for {}", js_string(input.get("pattern"))),
        "Glob" => format!("Looking for {}", js_string(input.get("pattern"))),
        _ => name.to_string(),
    }
}

/// D4-R19: Node `path.relative(root, p) || "."`, or "" for a missing/empty path.
fn rel(root: &str, p: Option<&Value>) -> String {
    let p = match p {
        Some(v) if truthy(v) => js_string(Some(v)),
        _ => return String::new(),
    };
    let rel = pathdiff::diff_paths(resolve(&p), resolve(root)).unwrap_or_default();
    match rel.to_string_lossy() {
        r if r.is_empty() => ".".into(),
        r => r.into_owned(),
    }
}

/// Node `path.resolve`: absolute against the process cwd, `.` and `..` folded lexically.
fn resolve(p: &str) -> PathBuf {
    let joined = std::env::current_dir().unwrap_or_else(|_| "/".into()).join(p);
    let mut out = PathBuf::from("/");
    for c in joined.components() {
        match c {
            Component::Normal(part) => out.push(part),
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests;
