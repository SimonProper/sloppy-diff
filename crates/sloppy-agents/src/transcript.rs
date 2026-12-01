//! owner: D8-WP2 — 80 §6.2 R12–R21: slug, lookup, stitch, from_transcript
//! Claude Code's transcripts under `<config>/projects`, read the way the SDK's
//! `getSessionInfo` / `listSessions` did (SDK 0.3.318) and stitched the way the old app did.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};
use sloppy_core::js::{is_ascii_word, is_js_space, js_trim, utf16_len};
use sloppy_core::paths::{claude_projects_dir, path_slug};
use sloppy_core::types::Item;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::describe::{cut, describe, js_string, result_text};

/// A transcript row reduced to what stitch keeps (TS `SessionMessage`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TranscriptMessage {
    pub kind: Kind,
    pub uuid: String,
    pub session_id: String,
    pub message: Value,
    pub parent_tool_use_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    User,
    Assistant,
    System,
}

/// What the SDK's `getSessionInfo` told (its `SDKSessionInfo`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClaudeSessionInfo {
    pub session_id: String,
    pub summary: String,
    pub last_modified: i64,
    pub file_size: u64,
    pub custom_title: Option<String>,
    pub first_prompt: Option<String>,
    pub git_branch: Option<String>,
    pub cwd: Option<String>,
    pub tag: Option<String>,
    pub created_at: Option<i64>,
}

/// The longest slug kept whole (SDK `Mo`).
const SLUG_MAX: usize = 200;
/// How much of each end of a transcript the info reads (SDK `En`).
const ENDS: u64 = 65_536;

/// D8-R12: the project folder name of `dir`, after its realpath.
// GAP(D8-WP2-1): no NFC normalisation (no unicode-normalization dependency); macOS paths are NFC in practice.
pub(crate) fn slug(dir: &str) -> String {
    let real = std::fs::canonicalize(dir)
        .ok()
        .and_then(|p| p.to_str().map(str::to_string));
    project_name(real.as_deref().unwrap_or(dir))
}

/// D8-R12 steps 2–4, on the path as given.
fn project_name(p: &str) -> String {
    let s = path_slug(p);
    if s.len() <= SLUG_MAX {
        return s;
    }
    let h = p
        .encode_utf16()
        .fold(0i32, |h, u| (h << 5).wrapping_sub(h).wrapping_add(i32::from(u)));
    let mut n = i64::from(h).unsigned_abs();
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            break;
        }
    }
    format!("{}-{}", &s[..SLUG_MAX], digits.iter().rev().collect::<String>())
}

/// D8-R13: the session's file, in the project folder named after `cwd`, else wherever it is.
pub(crate) async fn transcript_file(claude: &str, cwd: &str) -> Option<PathBuf> {
    let projects = claude_projects_dir();
    let file = format!("{claude}.jsonl");
    let (raw, real) = (project_name(cwd), slug(cwd));
    let mut named = vec![projects.join(&raw).join(&file)];
    if real != raw {
        named.push(projects.join(real).join(&file));
    }
    for path in named {
        if exists(&path).await {
            return Some(path);
        }
    }
    let mut dirs = tokio::fs::read_dir(&projects).await.ok()?;
    while let Ok(Some(d)) = dirs.next_entry().await {
        let path = d.path().join(&file);
        if exists(&path).await {
            return Some(path);
        }
    }
    None
}

/// D8-R21 / R27: the session as Claude Code shows it on resume; `[]` when there's no file.
pub(crate) async fn transcript(claude: &str, cwd: &str) -> Vec<Item> {
    match transcript_file(claude, cwd).await {
        Some(file) => from_transcript(&stitch(&read_text(&file).await, false), cwd),
        None => Vec::new(),
    }
}

/// D8-R12 / R44: where a session file's subagents keep theirs.
pub(crate) fn subagents_dir(file: &Path) -> PathBuf {
    file.with_extension("").join("subagents")
}

/// D8-R44: the transcript of the subagent the Agent call `tool_use_id` started, if it's there yet.
pub(crate) async fn subagent_file(dir: &Path, tool_use_id: &str) -> Option<PathBuf> {
    let mut entries = tokio::fs::read_dir(dir).await.ok()?;
    while let Ok(Some(e)) = entries.next_entry().await {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(agent) = name.strip_suffix(".meta.json") else {
            continue;
        };
        let meta: Option<Value> = tokio::fs::read(e.path())
            .await
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if meta.and_then(|m| m.get("toolUseId").cloned()) == Some(json!(tool_use_id)) {
            return Some(dir.join(format!("{agent}.jsonl")));
        }
    }
    None
}

/// D8-R44: a subagent's transcript as items.
pub(crate) async fn subagent_items(file: &Path, cwd: &str) -> Vec<Item> {
    from_transcript(&stitch(&read_text(file).await, true), cwd)
}

/// D8-R15: the messages Claude Code shows on resume, from a transcript file's text: back from
/// the last message along its branch, across each compaction (kept as a `System` message).
pub(crate) fn stitch(text: &str, sidechain: bool) -> Vec<TranscriptMessage> {
    // a line still being written doesn't parse
    let rows: Vec<Value> = text
        .split('\n')
        .filter(|l| !js_trim(l).is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(Value::is_object)
        .collect();
    let s = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).map(str::to_string);
    let by_id: HashMap<String, &Value> = rows
        .iter()
        .filter_map(|r| s(r, "uuid").filter(|u| !u.is_empty()).map(|u| (u, r)))
        .collect();
    let ty = |r: &Value| s(r, "type").unwrap_or_default();
    let said = |r: &Value| matches!(ty(r).as_str(), "user" | "assistant") && truthy(r.get("isSidechain")) == sidechain;
    // a subagent reporting back, a background task's notice; tool results come back as user messages too, and stay
    let foreign = |r: &Value| {
        ty(r) == "user"
            && r.get("origin")
                .is_some_and(|o| o.get("kind").and_then(Value::as_str) != Some("human"))
            && !r
                .pointer("/message/content")
                .is_some_and(|c| c.to_string().contains("\"tool_result\""))
    };
    let boundary = |r: &Value| s(r, "subtype").as_deref() == Some("compact_boundary");

    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut row = rows.iter().rev().find(|r| said(r));
    while let Some(r) = row {
        if !seen.insert(s(r, "uuid")) {
            break;
        }
        chain.push(r);
        let compacted = r.get("parentUuid").is_none_or(Value::is_null) && boundary(r);
        let next = s(r, if compacted { "logicalParentUuid" } else { "parentUuid" });
        row = next.and_then(|n| by_id.get(&n).copied());
    }
    chain
        .into_iter()
        .rev()
        .filter(|r| {
            boundary(r) || (said(r) && !truthy(r.get("isMeta")) && !truthy(r.get("isCompactSummary")) && !foreign(r))
        })
        .map(|r| TranscriptMessage {
            kind: match ty(r).as_str() {
                _ if boundary(r) => Kind::System,
                "assistant" => Kind::Assistant,
                _ => Kind::User,
            },
            uuid: s(r, "uuid").unwrap_or_default(),
            session_id: s(r, "sessionId").unwrap_or_default(),
            message: r.get("message").cloned().unwrap_or(Value::Null),
            parent_tool_use_id: None,
        })
        .collect()
}

/// D8-R16: a transcript as session items, leaving out its commands and reminders.
pub(crate) fn from_transcript(messages: &[TranscriptMessage], cwd: &str) -> Vec<Item> {
    let mut items = Vec::new();
    // tool id → its index in `items`
    let mut tools: HashMap<String, usize> = HashMap::new();
    let of = |b: &Value| b.get("type").and_then(Value::as_str).map(str::to_string);
    for m in messages {
        if m.parent_tool_use_id.as_deref().is_some_and(|p| !p.is_empty()) {
            continue;
        }
        let one;
        let blocks: &[Value] = match m.message.get("content") {
            Some(Value::String(text)) => {
                one = [json!({"type": "text", "text": text})];
                &one
            }
            Some(Value::Array(blocks)) => blocks,
            _ => &[],
        };
        match m.kind {
            Kind::User => {
                for b in blocks.iter().filter(|b| of(b).as_deref() == Some("tool_result")) {
                    let Some(&i) = tools.get(&js_string(b.get("tool_use_id"))) else {
                        continue;
                    };
                    if let Item::Tool { output, failed, .. } = &mut items[i] {
                        *failed = Some(b.get("is_error") == Some(&Value::Bool(true)));
                        *output = Some(cut(&result_text(b.get("content").unwrap_or(&Value::Null)), 6000));
                    }
                }
                let text = blocks
                    .iter()
                    .filter(|b| of(b).as_deref() == Some("text"))
                    .map(|b| js_string(b.get("text")))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let text = js_trim(&text);
                // a pasted image is a block of its own, kept as a file to show
                let images: Vec<String> = blocks
                    .iter()
                    .filter(|b| of(b).as_deref() == Some("image"))
                    .filter_map(sloppy_ai::images::keep)
                    .collect();
                // what the terminal adds itself: /commands, their output, reminders; and a stop pressed there
                if text.starts_with("[Request interrupted by user") {
                    items.push(Item::Notice { text: "Stopped".into() });
                } else if (!text.is_empty() && !opens_tag(text) && !text.starts_with("Caveat: ")) || !images.is_empty() {
                    items.push(Item::User {
                        id: uuid::Uuid::new_v4().to_string(),
                        text: text.into(),
                        at: String::new(),
                        queued: false,
                        images,
                    });
                }
            }
            Kind::System => items.push(Item::Notice {
                text: "Compacted the conversation".into(),
            }),
            Kind::Assistant => {
                for b in blocks {
                    let text_of = |k: &str| b.get(k).filter(|v| !v.is_null()).map(|v| js_string(Some(v)));
                    match of(b).as_deref() {
                        Some("text") if !js_trim(&js_string(b.get("text"))).is_empty() => items.push(Item::Text {
                            text: js_string(b.get("text")),
                            refs: None,
                        }),
                        Some("thinking") if !js_trim(&text_of("thinking").unwrap_or_default()).is_empty() => items
                            .push(Item::Thinking {
                                text: text_of("thinking").unwrap_or_default(),
                            }),
                        Some("tool_use") => {
                            let (id, name) = (js_string(b.get("id")), js_string(b.get("name")));
                            let input = b
                                .get("input")
                                .filter(|v| !v.is_null())
                                .cloned()
                                .unwrap_or_else(|| json!({}));
                            let (title, detail) = describe(&name, &input, cwd);
                            tools.insert(id.clone(), items.len());
                            items.push(Item::Tool {
                                id,
                                name,
                                title,
                                detail,
                                output: None,
                                failed: None,
                                done: true,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    items
}

/// `^<[a-z-]+>`
fn opens_tag(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('<') else {
        return false;
    };
    let n = rest
        .bytes()
        .take_while(|b| b.is_ascii_lowercase() || *b == b'-')
        .count();
    n > 0 && rest[n..].starts_with('>')
}

/// JS truthiness of a JSON field.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// D8-R18: the SDK's `getSessionInfo`.
pub(crate) async fn session_info(claude: &str, dir: &str) -> Option<ClaudeSessionInfo> {
    if !is_uuid(claude) {
        return None;
    }
    let file = transcript_file(claude, dir).await?;
    info(claude, &read_ends(&file).await?)
}

/// D8-R20: the SDK's `listSessions({dir, includeWorktrees: false, includeProgrammatic: false})`.
// ponytail: no worktree-relocation filter (80 §12.6); add it if terminal sessions show up under the wrong worktree.
pub(crate) async fn list_claude_sessions(dir: &str) -> Vec<ClaudeSessionInfo> {
    let projects = claude_projects_dir();
    let name = slug(dir);
    let named = projects.join(&name);
    let mut dirs = Vec::new();
    if is_dir(&named).await {
        dirs.push(named.clone());
    }
    if name.len() > SLUG_MAX {
        let prefix = format!("{}-", &name[..SLUG_MAX]);
        if let Ok(mut entries) = tokio::fs::read_dir(&projects).await {
            while let Ok(Some(e)) = entries.next_entry().await {
                let path = e.path();
                if e.file_name().to_string_lossy().starts_with(&prefix) && path != named && is_dir(&path).await {
                    dirs.push(path);
                }
            }
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        let Ok(mut entries) = tokio::fs::read_dir(&d).await else {
            continue;
        };
        while let Ok(Some(e)) = entries.next_entry().await {
            let file = e.file_name().to_string_lossy().into_owned();
            let Some(id) = file.strip_suffix(".jsonl").filter(|id| is_uuid(id)) else {
                continue;
            };
            let Some(ends) = read_ends(&e.path()).await else {
                continue;
            };
            if programmatic(&ends) {
                continue;
            }
            if let Some(next) = continued_in(&ends.tail)
                && carries_on(&d.join(format!("{next}.jsonl"))).await
            {
                continue;
            }
            out.extend(info(id, &ends));
        }
    }
    out.sort_by(|a, b| {
        b.last_modified
            .cmp(&a.last_modified)
            .then_with(|| b.session_id.cmp(&a.session_id))
    });
    let mut seen = HashSet::new();
    out.retain(|i| seen.insert(i.session_id.clone()));
    out
}

/// The first and last 64 KiB of a non-empty file.
struct Ends {
    head: String,
    tail: String,
    mtime: i64,
    size: u64,
}

async fn read_ends(path: &Path) -> Option<Ends> {
    let mut f = tokio::fs::File::open(path).await.ok()?;
    let meta = f.metadata().await.ok()?;
    if !meta.is_file() {
        return None;
    }
    let mut head = Vec::new();
    (&mut f).take(ENDS).read_to_end(&mut head).await.ok()?;
    if head.is_empty() {
        return None;
    }
    let size = meta.len();
    let head = String::from_utf8_lossy(&head).into_owned();
    let tail = if size > ENDS {
        f.seek(std::io::SeekFrom::Start(size - ENDS)).await.ok()?;
        let mut tail = Vec::new();
        (&mut f).take(ENDS).read_to_end(&mut tail).await.ok()?;
        String::from_utf8_lossy(&tail).into_owned()
    } else {
        head.clone()
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    Some(Ends {
        head,
        tail,
        mtime,
        size,
    })
}

/// D8-R18's fields (SDK `ml`).
fn info(session_id: &str, ends: &Ends) -> Option<ClaudeSessionInfo> {
    let Ends { head, tail, .. } = ends;
    let first_line = head.split('\n').next().unwrap_or("");
    if flag(first_line, "isSidechain") {
        return None;
    }
    let custom_title = any([
        last(tail, "customTitle"),
        last(head, "customTitle"),
        last(tail, "aiTitle"),
        last(head, "aiTitle"),
    ]);
    let first_prompt = any([Some(first_prompt(head))]);
    let summary = any([
        custom_title.clone(),
        last(tail, "lastPrompt"),
        last(tail, "summary"),
        first_prompt.clone(),
        image_or_document(head),
    ])?;
    let tag = tail
        .split('\n')
        .rfind(|l| l.contains("\"type\":\"tag\"") && l.contains("\"tag\":\""))
        .and_then(|l| any([last(l, "tag")]));
    Some(ClaudeSessionInfo {
        session_id: session_id.into(),
        summary,
        last_modified: ends.mtime,
        file_size: ends.size,
        custom_title,
        first_prompt,
        git_branch: any([last(tail, "gitBranch"), first(head, "gitBranch")]),
        cwd: first(head, "cwd"),
        tag,
        created_at: first(head, "timestamp").and_then(|t| date_parse(&t)),
    })
}

/// JS `a || b || …`: the first non-empty one.
fn any<const N: usize>(options: [Option<String>; N]) -> Option<String> {
    options.into_iter().flatten().find(|s| !s.is_empty())
}

fn flag(line: &str, key: &str) -> bool {
    line.contains(&format!("\"{key}\":true")) || line.contains(&format!("\"{key}\": true"))
}

fn user_line(line: &str) -> bool {
    line.contains("\"type\":\"user\"") || line.contains("\"type\": \"user\"")
}

fn patterns(key: &str) -> [String; 2] {
    [format!("\"{key}\":\""), format!("\"{key}\": \"")]
}

/// The end of the JSON string starting at `start`: its closing quote.
fn close(s: &str, start: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = start;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

fn unescape(raw: &str) -> String {
    if !raw.contains('\\') {
        return raw.into();
    }
    serde_json::from_str(&format!("\"{raw}\"")).unwrap_or_else(|_| raw.into())
}

/// D8-R18 `first(s,k)` (SDK `tl`): `"k":"…"` first, else `"k": "…"`.
fn first(s: &str, key: &str) -> Option<String> {
    patterns(key).iter().find_map(|p| {
        let start = s.find(p.as_str())? + p.len();
        close(s, start).map(|end| unescape(&s[start..end]))
    })
}

/// D8-R18 `last(s,k)` (SDK `Qt`): the last occurrence of either spelling.
fn last(s: &str, key: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for p in patterns(key) {
        let mut from = 0;
        while let Some(at) = s[from..].find(p.as_str()).map(|a| a + from) {
            let start = at + p.len();
            let Some(end) = close(s, start) else { break };
            if best.as_ref().is_none_or(|(b, _)| at > *b) {
                best = Some((at, unescape(&s[start..end])));
            }
            from = end + 1;
        }
    }
    best.map(|(_, v)| v)
}

/// D8-R19: the session's first prompt as the terminal lists it (SDK `Sm`).
fn first_prompt(head: &str) -> String {
    let mut command = String::new();
    for line in head.split('\n') {
        if !user_line(line)
            || line.contains("\"tool_result\"")
            || flag(line, "isMeta")
            || flag(line, "isCompactSummary")
        {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(prompt) = prompt_of(&row, &mut command) {
            return prompt;
        }
    }
    command
}

/// D8-R19 for one row (SDK `Bi`); a `/command` is kept in `command` as the fallback.
// ponytail: the SDK's `Sb` markup unwrapping is not ported; text is read as written.
fn prompt_of(row: &Value, command: &mut String) -> Option<String> {
    if row.get("type")?.as_str()? != "user" {
        return None;
    }
    let is = |k: &str| row.get(k) == Some(&Value::Bool(true));
    if is("isMeta") || is("isCompactSummary") {
        return None;
    }
    let message = row.get("message").filter(|m| truthy(Some(m)))?;
    let mut texts = Vec::new();
    match message.get("content") {
        Some(Value::String(s)) => texts.push(s.as_str()),
        Some(Value::Array(blocks)) => {
            for b in blocks.iter().filter(|b| b.is_object()) {
                match b.get("type").and_then(Value::as_str) {
                    Some("tool_result") => return None,
                    Some("text") => texts.extend(b.get("text").and_then(Value::as_str)),
                    _ => {}
                }
            }
        }
        _ => {}
    }
    for text in texts {
        let line = text.replace('\n', " ");
        let line = js_trim(&line);
        if line.is_empty() {
            continue;
        }
        if let Some(name) = between(line, "<command-name>", "</command-name>") {
            if command.is_empty() {
                *command = name.into();
            }
            continue;
        }
        if let Some(input) = between(line, "<bash-input>", "</bash-input>") {
            return Some(format!("! {}", js_trim(input)));
        }
        if skipped(line) {
            continue;
        }
        if utf16_len(line) <= 200 {
            return Some(line.into());
        }
        // the first 200 UTF-16 units, without half a surrogate pair
        let mut units = 0;
        let end = line
            .char_indices()
            .find(|(_, c)| {
                units += c.len_utf16();
                units > 200
            })
            .map_or(line.len(), |(i, _)| i);
        return Some(format!("{}…", js_trim(&line[..end])));
    }
    None
}

/// `open(.*?)close`
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    s[start..].find(close).map(|end| &s[start..start + end])
}

/// `^(?:\s*<[a-z][\w-]*[\s>]|\[Request interrupted by user[^\]]*\])`, on trimmed text.
fn skipped(line: &str) -> bool {
    if let Some(rest) = line.strip_prefix('<') {
        let mut chars = rest.chars();
        if !chars.next().is_some_and(|c| c.is_ascii_lowercase()) {
            return false;
        }
        return chars
            .find(|c| !(is_ascii_word(*c) || *c == '-'))
            .is_some_and(|c| c == '>' || is_js_space(c));
    }
    line.strip_prefix("[Request interrupted by user")
        .is_some_and(|r| r.contains(']'))
}

/// D8-R18: `"Image"` / `"Document"` for a session that began with one (SDK `bL`).
fn image_or_document(head: &str) -> Option<String> {
    for line in head.split('\n') {
        if !user_line(line) || line.contains("\"tool_result\"") || flag(line, "isMeta") {
            continue;
        }
        if line.contains("\"type\":\"image\"") || line.contains("\"type\": \"image\"") {
            return Some("Image".into());
        }
        if line.contains("\"type\":\"document\"") || line.contains("\"type\": \"document\"") {
            return Some("Document".into());
        }
    }
    None
}

/// D8-R20 programmatic: run by an SDK or a daemon (SDK `SL`).
fn programmatic(ends: &Ends) -> bool {
    let entrypoint = first(&ends.head, "entrypoint").or_else(|| last(&ends.tail, "entrypoint"));
    if entrypoint.is_some_and(|e| matches!(e.as_str(), "sdk-cli" | "sdk-ts" | "sdk-py")) {
        return true;
    }
    let line = ends
        .head
        .split('\n')
        .find(|l| l.contains("\"parentUuid\":"))
        .unwrap_or(&ends.head);
    matches!(first(line, "sessionKind").as_deref(), Some("daemon" | "daemon-worker"))
}

/// D8-R20 continued: the session a `continued-in` row after the last finished message names (SDK `eF`).
fn continued_in(tail: &str) -> Option<String> {
    const MARK: &str = "\"type\":\"continued-in\"";
    if !tail.contains(MARK) {
        return None;
    }
    for line in tail.rsplit('\n') {
        let marked = line.contains(MARK);
        let said = line.contains("\"type\":\"user\"") || line.contains("\"type\":\"assistant\"");
        if !marked && !said {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if marked
            && row.get("type").and_then(Value::as_str) == Some("continued-in")
            && let Some(next) = row.get("continuedInSessionId").and_then(Value::as_str)
        {
            return is_uuid(next).then(|| next.into());
        }
        let finished = match row.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                row.get("isApiErrorMessage") != Some(&Value::Bool(true))
                    && row.pointer("/message/stop_reason").is_some_and(Value::is_string)
            }
            _ => row.is_object() && prompt_of(&row, &mut String::new()).is_some(),
        };
        if said && finished {
            return None;
        }
    }
    None
}

/// The session a transcript continued in exists as a conversation (SDK `tF`).
async fn carries_on(path: &Path) -> bool {
    const MARK: &str = "\"parentUuid\":";
    let Some(ends) = read_ends(path).await else {
        return false;
    };
    if ends.head.contains(MARK) || ends.tail.contains(MARK) {
        return true;
    }
    // ponytail: reads the whole file where the SDK streamed it in 1 MiB chunks
    ends.size > ENDS
        && tokio::fs::read(path)
            .await
            .is_ok_and(|b| b.windows(MARK.len()).any(|w| w == MARK.as_bytes()))
}

/// `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i`
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

/// `Date.parse` of the transcripts' `YYYY-MM-DDTHH:MM:SS(.sss)Z`.
// ponytail: only the UTC form Claude Code writes; other ISO spellings read as None.
fn date_parse(iso: &str) -> Option<i64> {
    let num = |at: usize, len: usize| -> Option<i64> {
        let t = iso.get(at..at + len)?;
        t.bytes().all(|b| b.is_ascii_digit()).then(|| t.parse().ok())?
    };
    let shape = iso.len() >= 20
        && [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')]
            .iter()
            .all(|&(i, c)| iso.as_bytes()[i] == c);
    if !shape || !iso.ends_with('Z') {
        return None;
    }
    let (y, mo, d, h, mi, s) = (
        num(0, 4)?,
        num(5, 2)?,
        num(8, 2)?,
        num(11, 2)?,
        num(14, 2)?,
        num(17, 2)?,
    );
    let frac = &iso[19..iso.len() - 1];
    let ms = match frac.strip_prefix('.') {
        None if frac.is_empty() => 0,
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => format!("{f:0<3}")[..3].parse().ok()?,
        _ => return None,
    };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 24 || mi > 59 || s > 59 {
        return None;
    }
    // days from 1970-01-01 (Hinnant's days_from_civil)
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(((days * 24 + h) * 60 + mi) * 60_000 + s * 1000 + ms)
}

async fn exists(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok()
}

async fn is_dir(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|m| m.is_dir())
}

async fn read_text(path: &Path) -> String {
    tokio::fs::read(path)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
