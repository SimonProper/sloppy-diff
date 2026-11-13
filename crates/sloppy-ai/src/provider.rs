//! owner: D4-WP1 — 40 §6.1 R1–R5: providers, model_for, get/set_agent_provider

use sloppy_core::types::AgentProvider;
use sloppy_core::{Error, Result, env, prefs};

pub use sloppy_core::types::provider::{AGENT_PROVIDERS, provider_label};

/// The prefs key holding `"claude"` | `"codex"` (D4-R3).
pub const PROVIDER_PREF: &str = "ai-provider";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Purpose {
    Guide,
    Chat,
}

fn parse(value: &str) -> Option<AgentProvider> {
    match value {
        "claude" => Some(AgentProvider::Claude),
        "codex" => Some(AgentProvider::Codex),
        _ => None,
    }
}

fn name(p: AgentProvider) -> &'static str {
    match p {
        AgentProvider::Claude => "claude",
        AgentProvider::Codex => "codex",
    }
}

/// env `AI_PROVIDER`; empty/unset = claude, else `AI_PROVIDER must be claude or codex` (D4-R1).
pub fn default_provider() -> Result<AgentProvider> {
    let value = env::var("AI_PROVIDER").unwrap_or_else(|| "claude".into());
    parse(&value).ok_or_else(|| Error::msg("AI_PROVIDER must be claude or codex"))
}

/// A valid `value` wins, else `default_provider()` (D4-R2).
pub fn provider_from_pref(value: Option<&str>) -> Result<AgentProvider> {
    match value.and_then(parse) {
        Some(p) => Ok(p),
        None => default_provider(),
    }
}

/// Reads env at call time; empty = unset (D4-R4). Claude's variables never reach Codex.
pub fn model_for(p: AgentProvider, purpose: Purpose) -> Option<String> {
    match (p, purpose) {
        (AgentProvider::Codex, Purpose::Guide) => env::var("CODEX_GUIDE_MODEL").or_else(|| env::var("CODEX_MODEL")),
        (AgentProvider::Codex, Purpose::Chat) => env::var("CODEX_CHAT_MODEL").or_else(|| env::var("CODEX_MODEL")),
        (AgentProvider::Claude, Purpose::Guide) => env::var("GUIDE_MODEL"),
        (AgentProvider::Claude, Purpose::Chat) => env::var("CHAT_MODEL"),
    }
}

/// `provider_from_pref(prefs().get(PROVIDER_PREF))` (D4-R3).
pub fn get_agent_provider() -> Result<AgentProvider> {
    provider_from_pref(prefs().get_str(PROVIDER_PREF).as_deref())
}

/// Writes the pref, returns `p` (D4-R3).
pub fn set_agent_provider(p: AgentProvider) -> Result<AgentProvider> {
    prefs().set_str(PROVIDER_PREF, name(p));
    Ok(p)
}

/// 40 §9.3, env cleared before each test (every variable read is overridden to unset).
#[cfg(test)]
mod tests {
    use sloppy_core::env::{EnvGuard, override_var, test_lock};

    use super::*;

    const VARS: [&str; 7] = [
        "AI_PROVIDER",
        "GUIDE_MODEL",
        "CHAT_MODEL",
        "CODEX_MODEL",
        "CODEX_GUIDE_MODEL",
        "CODEX_CHAT_MODEL",
        "EXPLAINER_MODEL",
    ];

    fn cleared() -> Vec<EnvGuard> {
        VARS.iter().map(|v| override_var(v, None)).collect()
    }

    #[test]
    fn p1_provider_choice() {
        let _lock = test_lock();
        let _env = cleared();
        assert_eq!(default_provider().unwrap(), AgentProvider::Claude);
        {
            let _p = override_var("AI_PROVIDER", Some("codex"));
            assert_eq!(default_provider().unwrap(), AgentProvider::Codex);
            assert_eq!(provider_from_pref(Some("claude")).unwrap(), AgentProvider::Claude);
            assert_eq!(provider_from_pref(Some("invalid")).unwrap(), AgentProvider::Codex);
            assert_eq!(provider_from_pref(None).unwrap(), AgentProvider::Codex);
        }
        let _p = override_var("AI_PROVIDER", Some("unknown"));
        assert_eq!(
            default_provider().unwrap_err().to_string(),
            "AI_PROVIDER must be claude or codex"
        );
        assert!(provider_from_pref(Some("bogus")).is_err());
        assert_eq!(provider_from_pref(Some("codex")).unwrap(), AgentProvider::Codex);
    }

    #[test]
    fn p2_models_never_cross_providers() {
        let _lock = test_lock();
        let _env = cleared();
        let _g = override_var("GUIDE_MODEL", Some("claude-guide"));
        let _a = override_var("CHAT_MODEL", Some("claude-chat"));
        let _x = override_var("EXPLAINER_MODEL", Some("claude-explainer"));
        assert_eq!(model_for(AgentProvider::Codex, Purpose::Guide), None);
        assert_eq!(model_for(AgentProvider::Codex, Purpose::Chat), None);
        let _cm = override_var("CODEX_MODEL", Some("codex-default"));
        assert_eq!(
            model_for(AgentProvider::Codex, Purpose::Chat).as_deref(),
            Some("codex-default")
        );
        let _cg = override_var("CODEX_GUIDE_MODEL", Some("codex-guide"));
        assert_eq!(
            model_for(AgentProvider::Codex, Purpose::Guide).as_deref(),
            Some("codex-guide")
        );
        assert_eq!(
            model_for(AgentProvider::Codex, Purpose::Chat).as_deref(),
            Some("codex-default")
        );
        let _ca = override_var("CODEX_CHAT_MODEL", Some("codex-chat"));
        assert_eq!(
            model_for(AgentProvider::Codex, Purpose::Chat).as_deref(),
            Some("codex-chat")
        );
        assert_eq!(
            model_for(AgentProvider::Claude, Purpose::Guide).as_deref(),
            Some("claude-guide")
        );
        assert_eq!(
            model_for(AgentProvider::Claude, Purpose::Chat).as_deref(),
            Some("claude-chat")
        );
        let _empty = override_var("GUIDE_MODEL", Some(""));
        assert_eq!(model_for(AgentProvider::Claude, Purpose::Guide), None);
    }

    // get/set_agent_provider go through the global `prefs()`, which has no test path (it would write
    // the user's real prefs.json), so they are covered by the fake build and M3, not here.
}
