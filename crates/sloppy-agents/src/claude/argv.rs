//! owner: D8-WP1 — 80 §6.1: argv + env, wrapper substitution (R1–R3)

use serde::Serialize;
use sloppy_core::js::is_js_space;
use sloppy_core::types::{AgentSettings, Effort, Mode, Session};

/// R3: what a process is for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind {
    Session {
        mode: Mode,
        model: Option<String>,
        effort: Option<Effort>,
        resume: Option<String>,
        fork: bool,
    },
    /// R30: the models probe, run in the main checkout
    Models,
}

impl Kind {
    /// R31/R33: resume `claudeSession`, or a fork's `fork_of` with `--fork-session`.
    pub(crate) fn session(s: &Session) -> Kind {
        Kind::Session {
            mode: s.mode,
            model: s.model.clone(),
            effort: s.effort,
            resume: s.claude_session.clone().or_else(|| s.fork_of.clone()),
            fork: s.claude_session.is_none() && s.fork_of.is_some(),
        }
    }
}

const SANDBOX: &str = r#"{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"failIfUnavailable":true}}"#;

/// R1: `CLAUDE_BIN`, else `claude`.
pub(crate) fn bin() -> String {
    sloppy_core::env::var("CLAUDE_BIN").unwrap_or_else(|| "claude".into())
}

/// R1: the wrapper's words (`"[^"]*"|'[^']*'|\S+`), one pair of surrounding quotes stripped,
/// `{worktree}` and `{repo}` filled in.
pub(crate) fn wrapper_args(wrapper: &str, worktree: &str, repo: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = wrapper.trim_start_matches(is_js_space);
    while let Some(first) = rest.chars().next() {
        let quoted = matches!(first, '"' | '\'')
            .then(|| rest[1..].find(first).map(|i| i + 2))
            .flatten();
        let len = quoted.unwrap_or_else(|| rest.find(is_js_space).unwrap_or(rest.len()));
        words.push(
            unquote(&rest[..len])
                .replace("{worktree}", worktree)
                .replace("{repo}", repo),
        );
        rest = rest[len..].trim_start_matches(is_js_space);
    }
    words
}

/// JS `/^(["'])(.*)\1$/`: `.` stops at line terminators.
fn unquote(word: &str) -> &str {
    let b = word.as_bytes();
    if b.len() < 2 || !matches!(b[0], b'"' | b'\'') || b[0] != b[b.len() - 1] {
        return word;
    }
    let inner = &word[1..word.len() - 1];
    if inner.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        word
    } else {
        inner
    }
}

/// A serde unit variant's wire name (`plan`, `acceptEdits`, `high`).
pub(crate) fn name(v: impl Serialize) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// R3: the CLI's own args, in the SDK's order. `--x=v` is one element.
pub(crate) fn cli_args(kind: &Kind, sandbox: bool) -> Vec<String> {
    let mut a: Vec<String> = [
        "--output-format",
        "stream-json",
        "--verbose",
        "--input-format",
        "stream-json",
    ]
    .map(String::from)
    .into();
    match kind {
        Kind::Session {
            mode,
            model,
            effort,
            resume,
            fork,
        } => {
            if let Some(e) = effort.filter(|e| *e != Effort::Default) {
                a.push(format!("--effort={}", name(e)));
            }
            if let Some(m) = model.as_deref().filter(|m| *m != "default") {
                a.push(format!("--model={m}"));
            }
            a.push("--permission-prompt-tool=stdio".into());
            if let Some(r) = resume {
                a.push(format!("--resume={r}"));
            }
            a.push("--disallowedTools=AskUserQuestion".into());
            a.push("--setting-sources=user,project,local".into());
            a.push(format!("--permission-mode={}", name(mode)));
            a.push("--allow-dangerously-skip-permissions".into());
            a.push("--include-partial-messages".into());
            if *fork {
                a.push("--fork-session".into());
            }
        }
        Kind::Models => a.push("--setting-sources=user,project,local".into()),
    }
    if sandbox {
        a.extend(["--settings".into(), SANDBOX.into()]);
    }
    a
}

/// R1: `[...wrapper, bin, ...cli_args]`, and how many leading words the start log shows (wrapper + bin).
pub(crate) fn argv(settings: &AgentSettings, cwd: &str, repo: &str, kind: &Kind) -> (Vec<String>, usize) {
    let mut argv = wrapper_args(&settings.wrapper, cwd, repo);
    argv.push(bin());
    let shown = argv.len();
    argv.extend(cli_args(kind, settings.sandbox));
    (argv, shown)
}

/// R2: what changes in the app's env (`None` removes the variable), given the app's variables.
pub(crate) fn env_changes(vars: &[(String, String)]) -> Vec<(&'static str, Option<&'static str>)> {
    let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let mut out = vec![("CLAUDE_AGENT_SDK_CLIENT_APP", Some("sloppy-code"))];
    if get("CLAUDE_CODE_ENTRYPOINT").is_none_or(str::is_empty) {
        out.push(("CLAUDE_CODE_ENTRYPOINT", Some("sdk-ts")));
    }
    if get("CLAUDE_AGENT_SDK_VERSION").is_none_or(str::is_empty) {
        out.push(("CLAUDE_AGENT_SDK_VERSION", Some("0.3.318")));
    }
    if !vars
        .iter()
        .any(|(n, _)| n.to_uppercase() == "CLAUDE_CODE_SDK_READS_SESSION_STATE")
    {
        out.push(("CLAUDE_CODE_SDK_READS_SESSION_STATE", Some("1")));
    }
    out.push(("NODE_OPTIONS", None));
    // the SDK's `isTruthy`
    let debug = get("DEBUG_CLAUDE_AGENT_SDK")
        .is_some_and(|v| ["1", "true", "yes", "on"].contains(&v.trim().to_lowercase().as_str()));
    out.push(("DEBUG", debug.then_some("1")));
    out
}

#[cfg(test)]
mod tests;
