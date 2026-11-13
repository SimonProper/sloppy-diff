//! owner: C-WP3 — 02 §3.8

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentProvider {
    Claude,
    Codex,
}

pub const AGENT_PROVIDERS: [(AgentProvider, &str); 2] =
    [(AgentProvider::Claude, "Claude Code"), (AgentProvider::Codex, "Codex")];

/// Codex → "Codex", else "Claude Code".
pub fn provider_label(p: AgentProvider) -> &'static str {
    match p {
        AgentProvider::Codex => "Codex",
        AgentProvider::Claude => "Claude Code",
    }
}
