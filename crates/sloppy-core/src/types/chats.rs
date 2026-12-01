//! owner: C-WP3 — 02 §3.3 (behaviour D5); span.ts helpers
//! Threads, anchors, scopes and the ask events.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::agents::Effort;
use super::diff::{DiffLine, Hunk, LineKind};
use super::page::DiffMode;
use super::provider::AgentProvider;
use crate::serde_util::js_opt_f64;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Old,
    New,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineSpan {
    pub hunk: String,
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
}

/// TS: `Anchor extends Partial<LineSpan>`
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Anchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// "" = whole change
    pub path: String,
    /// "line 12", "lines 12–15", "whole file", "whole change"
    pub label: String,
    /// the lines as asked, "+"/"-"/" " prefixed, "\n"-joined
    pub code: String,
}

/// What an answer's refs point at, as its lines read when it was written, by ref as written.
pub type SavedRefs = std::collections::BTreeMap<String, String>;

/// Some when `hunk` is Some; a missing start/end reads as 0.
pub fn lines_of(a: &Anchor) -> Option<LineSpan> {
    Some(LineSpan {
        hunk: a.hunk.clone()?,
        start: a.start.unwrap_or(0),
        end: a.end.unwrap_or(0),
        side: a.side,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Step {
    Thinking {
        text: String,
    },
    Tool {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: Role,
    pub text: String,
    /// assistant: the lines its `path:line` refs point at, as the diff had them then
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refs: Option<SavedRefs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Vec<Anchor>>,
    /// user: the images asked about, files under `paths::images_dir()`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    pub created_at: String,
    /// derived on load (old `html`): the answer's display markdown, placed suggestion blocks cut out
    #[serde(default, skip_serializing)]
    pub display: Option<String>,
    /// derived on load
    #[serde(default, skip_serializing)]
    pub suggestions: Vec<ShownSuggestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<Step>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub thinking_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub duration_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<AgentProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    /// ^[0-9a-f]{12}$
    pub id: String,
    pub anchor: Anchor,
    pub messages: Vec<Message>,
    pub created_at: String,
    /// None = Claude
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<AgentProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub session_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_tokens: Option<u64>,
    /// derived
    #[serde(default, skip_serializing)]
    pub outdated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

/// threads/<scope>.json
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadsFile {
    /// 1
    pub version: u32,
    #[serde(default)]
    pub threads: Vec<Thread>,
}

/// Validated newtype; only `check_scope` / `branch_scope` / `Scope::worktree()` construct it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Scope(String);

impl Scope {
    pub fn worktree() -> Scope {
        Scope("worktree".into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Scope {
    type Error = Error;
    fn try_from(s: String) -> Result<Scope> {
        check_scope(&s)
    }
}

impl From<Scope> for String {
    fn from(s: Scope) -> String {
        s.0
    }
}

/// `"branch-"` + `encodeURIComponent(name)`.
pub fn branch_scope(name: &str) -> Scope {
    let mut s = String::from("branch-");
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    Scope(s)
}

/// Fails with `Invalid scope: {s}`.
pub fn check_scope(s: &str) -> Result<Scope> {
    static SCOPE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(worktree|pr-[1-9][0-9]{0,9}|branch-[A-Za-z0-9_.~!'()*%-]{1,240}|[0-9a-f]{4,64}\.\.[0-9a-f]{4,64})$",
        )
        .unwrap()
    });
    if SCOPE.is_match(s) {
        Ok(Scope(s.to_string()))
    } else {
        Err(Error::bad(format!("Invalid scope: {s}")))
    }
}

/// `^[0-9a-f]{12}$`; fails with `Invalid thread: {id}`.
pub fn check_thread_id(id: &str) -> Result<()> {
    if id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(())
    } else {
        Err(Error::bad(format!("Invalid thread: {id}")))
    }
}

/// 6 random bytes as lowercase hex.
pub fn new_thread_id() -> String {
    rand::random::<[u8; 6]>().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElsewhereAnchor {
    pub path: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElsewhereThread {
    pub id: String,
    pub question: String,
    pub anchor: ElsewhereAnchor,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Elsewhere {
    pub scope: Scope,
    pub kind: DiffMode,
    pub label: String,
    /// ordered: {pr}|{branch}|{from,to}|{}
    pub params: Vec<(String, String)>,
    /// newest first
    pub threads: Vec<ElsewhereThread>,
}

/// Implements `sloppy_ai::JobEvent` (D5): is_final = Done|Error, failed(m) = Error{message: m}.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Status {
        text: String,
    },
    Thinking {
        text: String,
    },
    Tool {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    Text {
        text: String,
    },
    ThinkingTokens {
        tokens: u64,
    },
    Done {
        thread: Thread,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Suggestion {
    Review {
        path: String,
        side: Side,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start_line: Option<u32>,
        body: String,
    },
    Reply {
        thread: String,
        body: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownSuggestion {
    #[serde(flatten)]
    pub suggestion: Suggestion,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<LineSpan>,
    /// derived (old `html`): the body's display markdown
    #[serde(default, skip_serializing)]
    pub display: Option<String>,
}

/// server/ask.ts
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub root: String,
    pub scope: Scope,
    pub from: String,
    /// "" = worktree
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
}

/// untagged: an object with `hunk` is a Span
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ContextRef {
    Span(LineSpan),
    Path { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub text: String,
    /// image files asked about with it (`paths::images_dir()`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<LineSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Vec<ContextRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

// span.ts

/// Whether a line is part of a span: only its side's lines when it has one.
pub fn in_span(span: &LineSpan, index: u32, line: &DiffLine, side: Option<Side>) -> bool {
    if index < span.start || index > span.end {
        return false;
    }
    if span.side.is_some() && side.is_some() && span.side != side {
        return false;
    }
    match span.side {
        Some(Side::Old) => line.kind != LineKind::Add,
        Some(Side::New) => line.kind != LineKind::Del,
        None => true,
    }
}

/// The lines a span covers (`slice(start, end + 1)`, clamped like JS).
pub fn span_lines<'a>(hunk: &'a Hunk, span: &LineSpan) -> Vec<&'a DiffLine> {
    let end = hunk.lines.len().min(span.end as usize + 1);
    let start = (span.start as usize).min(end);
    hunk.lines[start..end]
        .iter()
        .enumerate()
        .filter(|(i, l)| in_span(span, span.start + *i as u32, l, None))
        .map(|(_, l)| l)
        .collect()
}

/// The side (new unless only removed lines are in it), first and last line number; None without numbers.
pub fn span_numbers(hunk: &Hunk, span: &LineSpan) -> Option<(Side, u32, u32)> {
    let lines = span_lines(hunk, span);
    let side = span.side.unwrap_or(if lines.iter().any(|l| l.new.is_some()) {
        Side::New
    } else {
        Side::Old
    });
    let numbers = lines.iter().filter_map(|l| match side {
        Side::Old => l.old,
        Side::New => l.new,
    });
    numbers.fold(None, |acc, n| match acc {
        None => Some((side, n, n)),
        Some((s, lo, hi)) => Some((s, lo.min(n), hi.max(n))),
    })
}

/// `"no lines"`, `line {n}`, `lines {a}–{b}`, + `" (old)"` on the old side.
pub fn span_label(hunk: &Hunk, span: &LineSpan) -> String {
    let Some((side, first, last)) = span_numbers(hunk, span) else {
        return "no lines".into();
    };
    let lines = if first == last {
        format!("line {first}")
    } else {
        format!("lines {first}–{last}")
    };
    if side == Side::Old { lines + " (old)" } else { lines }
}

// with_picked / split_picked live in sloppy_chat::span (D5-WP1, 04 §10 G5).
