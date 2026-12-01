//! owner: C-WP4 — 02 §3.7 (behaviour D8)

use serde::{Deserialize, Serialize};

use super::pr::from_wire;
use crate::serde_util::{is_false, js_f64, js_opt_f64};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "acceptEdits")]
    AcceptEdits,
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "plan")]
    Plan,
    #[serde(rename = "bypassPermissions")]
    BypassPermissions,
}

/// Static choice data for pickers; no serde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Choice<T> {
    pub value: T,
    pub label: &'static str,
    pub title: &'static str,
}

pub const MODES: [Choice<Mode>; 5] = [
    Choice {
        value: Mode::Default,
        label: "Ask",
        title: "Asks before edits and commands",
    },
    Choice {
        value: Mode::AcceptEdits,
        label: "Accept edits",
        title: "Edits files without asking, asks for commands",
    },
    Choice {
        value: Mode::Auto,
        label: "Auto",
        title: "A classifier approves what is safe, asks for the rest",
    },
    Choice {
        value: Mode::Plan,
        label: "Plan",
        title: "Reads and plans, changes nothing",
    },
    Choice {
        value: Mode::BypassPermissions,
        label: "Bypass",
        title: "Never asks. Only inside a sandbox",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Default,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

pub const EFFORTS: [Choice<Effort>; 6] = [
    Choice {
        value: Effort::Default,
        label: "Default effort",
        title: "The model's own default",
    },
    Choice {
        value: Effort::Low,
        label: "Low",
        title: "Fastest, thinks least",
    },
    Choice {
        value: Effort::Medium,
        label: "Medium",
        title: "Thinks some",
    },
    Choice {
        value: Effort::High,
        label: "High",
        title: "Thinks more",
    },
    Choice {
        value: Effort::Xhigh,
        label: "Extra high",
        title: "Thinks a lot",
    },
    Choice {
        value: Effort::Max,
        label: "Max",
        title: "Thinks most, for this session only",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Always,
    Deny,
}

/// Fails with `Not an effort level`.
pub fn check_effort(s: &str) -> Result<Effort> {
    from_wire(s, "Not an effort level")
}

/// `^[\w.\-\[\]]+$` (ASCII `\w`); fails with `Not a model`.
pub fn check_model(s: &str) -> Result<()> {
    let ok = !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-[]".contains(&b));
    if ok { Ok(()) } else { Err(Error::bad("Not a model")) }
}

/// Fails with `Not a permission mode`.
pub fn check_mode(s: &str) -> Result<Mode> {
    from_wire(s, "Not a permission mode")
}

/// The cycle `[Default, AcceptEdits, Auto, Plan]`; Bypass maps to Default.
pub fn next_mode(m: Mode) -> Mode {
    match m {
        Mode::Default => Mode::AcceptEdits,
        Mode::AcceptEdits => Mode::Auto,
        Mode::Auto => Mode::Plan,
        Mode::Plan | Mode::BypassPermissions => Mode::Default,
    }
}

/// `tab && shift && !handled && rich`
pub fn cycles_mode(key_is_tab: bool, shift: bool, already_handled: bool, focus_in_rich_field: bool) -> bool {
    key_is_tab && shift && !already_handled && focus_in_rich_field
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Item {
    User {
        id: String,
        text: String,
        at: String,
        #[serde(default, skip_serializing_if = "is_false")]
        queued: bool,
        /// the images sent with it: files under `paths::images_dir()`
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<String>,
    },
    Thinking {
        text: String,
    },
    /// `refs`: the lines its `path:line` refs point at, as they read then
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refs: Option<super::chats::SavedRefs>,
    },
    Tool {
        id: String,
        name: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failed: Option<bool>,
        done: bool,
    },
    Approval {
        id: String,
        tool: String,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        plan: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decision: Option<Decision>,
    },
    Turn {
        #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
        duration_ms: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
        cost: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Notice {
        text: String,
    },
}

impl Item {
    /// A text block with no refs saved yet.
    pub fn text(text: impl Into<String>) -> Item {
        Item::Text {
            text: text.into(),
            refs: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Closed,
    Starting,
    Idle,
    Running,
}

/// <repoDir(main)>/agent-sessions/<id>.json (compact JSON)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// UUID v4, ^[a-f0-9-]{36}$
    pub id: String,
    /// main checkout
    pub repo: String,
    pub cwd: String,
    pub title: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_session: Option<String>,
    /// NEW (S9): the Claude session a fork was made from, until its first system/init
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fork_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub synced_at: Option<f64>,
    /// None (old files) = open
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub done_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub seen_at: Option<f64>,
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    pub status: SessionStatus,
    pub items: Vec<Item>,
    #[serde(serialize_with = "js_f64")]
    pub cost: f64,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub cost_total: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tasks: Option<Vec<Task>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    pub description: String,
    pub background: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub id: String,
    pub cwd: String,
    pub title: String,
    pub status: SessionStatus,
    pub waiting: bool,
    #[serde(serialize_with = "js_f64")]
    pub updated_at: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub claude: bool,
    pub open: bool,
    pub unread: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub branch: Option<String>,
    pub head: String,
    pub main: bool,
    pub sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sync {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind_base: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead_base: Option<u32>,
    pub added: u32,
    pub removed: u32,
    pub dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub stash_conflict: bool,
    /// Some(vec![]) (operation in progress, nothing unmerged) is distinct from None
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflicts: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    Rebase,
    Merge,
    CherryPick,
    Revert,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeStatus {
    #[serde(flatten)]
    pub tree: Worktree,
    #[serde(flatten)]
    pub sync: Sync,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchState {
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "js_opt_f64")]
    pub at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub fetching: bool,
}

/// ~/.sloppy-code/agent-settings.json (tab JSON); read field by field (C-WP4), a missing or mistyped
/// field takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "serde_json::Value")]
pub struct AgentSettings {
    pub wrapper: String,
    pub sandbox: bool,
    pub mode: Mode,
    pub model: String,
    pub effort: Effort,
    pub auto_pull: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        AgentSettings {
            wrapper: String::new(),
            sandbox: true,
            mode: Mode::Auto,
            model: "default".into(),
            effort: Effort::Default,
            auto_pull: false,
        }
    }
}

/// Old `{ ...DEFAULTS, ...saved }`, except that a field of the wrong type also takes its default.
impl From<serde_json::Value> for AgentSettings {
    fn from(v: serde_json::Value) -> Self {
        fn field<T: serde::de::DeserializeOwned>(v: &serde_json::Value, key: &str, default: T) -> T {
            v.get(key).and_then(|x| T::deserialize(x).ok()).unwrap_or(default)
        }
        let d = AgentSettings::default();
        AgentSettings {
            wrapper: field(&v, "wrapper", d.wrapper),
            sandbox: field(&v, "sandbox", d.sandbox),
            mode: field(&v, "mode", d.mode),
            model: field(&v, "model", d.model),
            effort: field(&v, "effort", d.effort),
            auto_pull: field(&v, "autoPull", d.auto_pull),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub efforts: Vec<Effort>,
}

/// A `/` command or skill of Claude Code's, as its `initialize` response lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashCommand {
    /// without the `/`
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub argument_hint: String,
    /// Claude Code's own (commands and its bundled skills), not the user's, a project's or a plugin's
    #[serde(default)]
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    pub cwd: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exited: Option<i32>,
}

/// Raw PTY bytes (a chunk can split a UTF-8 sequence). Not serialised anywhere.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TerminalEvent {
    Data(Vec<u8>),
    Exit(i32),
}

/// <repoDir(main)>/worktree-scripts.json (tab JSON); missing fields = ""
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Scripts {
    pub setup: String,
    pub run: String,
    /// what decides whether a flow's build works (the factory): tests, lints, the build
    pub checks: String,
}
