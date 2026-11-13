//! owner: D8-WP3 — 80 D8-R45, D8-R46 (here to break the gh↔agents crate cycle, 04 §10 G1;
//! re-exported by sloppy_agents). Runs with D8's sync-git settings (60 s, 16 MiB, unlogged).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use sloppy_core::js::js_trim;
use sloppy_core::process::Cmd;
use sloppy_core::types::Worktree;
use sloppy_core::{Error, Result};

/// `worktree list --porcelain`, first block = the main checkout; `sessions` is left empty.
pub async fn list_worktrees(repo: &str) -> Result<Vec<Worktree>> {
    // read every few seconds by the sidebar: unlogged, as sync's status reads are.
    // D8-R53's runner; its twin for every other sync read is sloppy_agents::sync::told
    let args = ["worktree", "list", "--porcelain"];
    let out = Cmd::new("git")
        .args(["-C", repo])
        .args(args)
        .display_args(args.map(String::from).to_vec())
        .timeout(Duration::from_secs(60))
        .max_output(16 * 1024 * 1024)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .env("GIT_EDITOR", "true")
        .env(
            "GIT_SSH_COMMAND",
            std::env::var("GIT_SSH_COMMAND").unwrap_or_else(|_| "ssh -o BatchMode=yes".into()),
        )
        .output()
        .await
        .map_err(|e| match e {
            // C-R19: the -C dir goes on the error
            Error::Process(mut p) => {
                p.cwd = Some(PathBuf::from(repo));
                Error::Process(p)
            }
            other => other,
        })?;
    Ok(parse(&out.stdout))
}

fn parse(out: &str) -> Vec<Worktree> {
    js_trim(out)
        .split("\n\n")
        .enumerate()
        .map(|(i, block)| {
            let field = |key: &str| {
                block
                    .split('\n')
                    .find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
            };
            Worktree {
                path: field("worktree").unwrap_or_default().to_string(),
                head: field("HEAD").unwrap_or_default().to_string(),
                branch: field("branch").map(|b| b.strip_prefix("refs/heads/").unwrap_or(b).to_string()),
                main: i == 0,
                sessions: vec![],
            }
        })
        .filter(|w| !w.path.is_empty() && !w.path.ends_with(".bare"))
        .collect()
}

/// `list_worktrees(repo)[0].path`, memoised per input string; failures are not cached.
pub async fn main_checkout(repo: &str) -> Result<String> {
    // ponytail: only answers are kept, so two first asks at once both run git; share the future if that matters
    static MAINS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    if let Some(main) = MAINS.lock().unwrap_or_else(|e| e.into_inner()).get(repo) {
        return Ok(main.clone());
    }
    let main = list_worktrees(repo)
        .await?
        .into_iter()
        .next()
        // a bare repo's only block is filtered out (the old app threw a TypeError here)
        .ok_or_else(|| Error::msg(format!("{repo} has no main checkout")))?
        .path;
    MAINS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(repo.to_string(), main.clone());
    Ok(main)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_blocks() {
        let out = "worktree /r\nHEAD aaa\nbranch refs/heads/main\n\n\
                   worktree /w/x\nHEAD bbb\ndetached\n\n\
                   worktree /r/.bare\nbare\n\n\
                   worktree /w/y\nHEAD ccc\nbranch refs/heads/feat/refs/heads/z\n";
        let rows: Vec<_> = parse(out)
            .into_iter()
            .map(|w| (w.path, w.head, w.branch, w.main))
            .collect();
        let row = |p: &str, h: &str, b: Option<&str>, m| (p.to_string(), h.to_string(), b.map(String::from), m);
        assert_eq!(
            rows,
            [
                row("/r", "aaa", Some("main"), true),
                row("/w/x", "bbb", None, false),
                row("/w/y", "ccc", Some("feat/refs/heads/z"), false),
            ]
        );
    }
}
