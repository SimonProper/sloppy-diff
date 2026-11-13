//! owner: D7-WP1 — 70 §6.1 R1–R4: gh()/git()/git_fetch(), viewer login, check_pr_number

use sloppy_core::process::Cmd;
use sloppy_core::{Error, Result};
use tokio::sync::OnceCell;

/// D7-R1: what a missing gh says.
pub(crate) const NEED_GH: &str = "Pull requests need gh, the GitHub CLI: https://cli.github.com";

/// One spawn as the test stub sees it; `root` is the gh cwd or the git `-C` dir.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub program: &'static str,
    pub root: String,
    pub args: Vec<String>,
    pub input: Option<String>,
}

/// Runs `cmd`, unless a test stubbed `call.root`: tests never spawn gh.
async fn run(call: Call, cmd: Cmd) -> Result<String> {
    #[cfg(test)]
    if let Some(stub) = stub::get(&call.root) {
        return stub(&call);
    }
    let _ = call;
    cmd.output().await.map(|out| out.stdout)
}

/// D7-R1: `gh <args>` in `root`, `input` on stdin (closed either way), stdout with no size cap.
pub(crate) async fn gh(root: &str, args: &[&str], input: Option<&str>) -> Result<String> {
    let cmd = Cmd::new("gh")
        .args(args)
        .cwd(root)
        .stdin(input.unwrap_or_default().as_bytes().to_vec())
        // no cap (`take(max + 1)` must not overflow)
        .max_output(usize::MAX >> 1)
        .logged("gh", args.join(" "));
    let call = Call {
        program: "gh",
        root: root.to_string(),
        args: args.iter().map(|a| a.to_string()).collect(),
        input: input.map(String::from),
    };
    match run(call, cmd).await {
        Err(Error::Process(p)) if p.not_found() => Err(Error::msg(NEED_GH)),
        r => r,
    }
}

/// D7-R2: `git -C <root> <args>`, logged as `<args> in <root>`.
pub(crate) async fn git(root: &str, args: &[&str]) -> Result<String> {
    Ok(sloppy_git::git(root, args).await?)
}

/// D7-R3: `git fetch` with gh's login and no terminal prompt. Not logged.
pub(crate) async fn git_fetch(root: &str, args: &[&str]) -> Result<String> {
    let mut argv = vec![
        "-C",
        root,
        "-c",
        "credential.helper=",
        "-c",
        "credential.helper=!gh auth git-credential",
        "fetch",
    ];
    argv.extend_from_slice(args);
    let cmd = Cmd::new("git").args(&argv).env("GIT_TERMINAL_PROMPT", "0");
    let call = Call {
        program: "git",
        root: root.to_string(),
        args: argv.iter().map(|a| a.to_string()).collect(),
        input: None,
    };
    run(call, cmd).await
}

/// D7-R6: the signed-in login, cached process-wide on success only; concurrent callers share one call.
pub(crate) async fn viewer(root: &str) -> Result<String> {
    static LOGIN: OnceCell<String> = OnceCell::const_new();
    LOGIN
        .get_or_try_init(|| async {
            Ok(gh(root, &["api", "user", "--jq", ".login"], None)
                .await?
                .trim()
                .to_string())
        })
        .await
        .cloned()
}

/// D7-R4: `^[1-9]\d{0,9}$`, else `Invalid pull request number: <value>`.
pub fn check_pr_number(value: &str) -> Result<u64> {
    let b = value.as_bytes();
    let ok = (1..=10).contains(&b.len()) && b[0] != b'0' && b.iter().all(u8::is_ascii_digit);
    match value.parse() {
        Ok(n) if ok => Ok(n),
        _ => Err(Error::bad(format!("Invalid pull request number: {value}"))),
    }
}

/// Test stubs, by root: every gh/git_fetch spawn under that root answers from the closure instead.
#[cfg(test)]
pub(crate) mod stub {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use super::Call;
    use sloppy_core::Result;

    pub(crate) type Stub = Arc<dyn Fn(&Call) -> Result<String> + Send + Sync>;

    static STUBS: Mutex<Option<HashMap<String, Stub>>> = Mutex::new(None);

    pub(crate) fn set(root: &str, f: impl Fn(&Call) -> Result<String> + Send + Sync + 'static) {
        STUBS
            .lock()
            .unwrap()
            .get_or_insert_default()
            .insert(root.to_string(), Arc::new(f));
    }

    pub(super) fn get(root: &str) -> Option<Stub> {
        STUBS.lock().unwrap().as_ref()?.get(root).cloned()
    }
}

#[cfg(test)]
mod tests;
