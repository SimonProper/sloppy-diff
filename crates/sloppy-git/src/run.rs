//! owner: D3a-WP1 — 30 §6.1 D3a-R1..R7 (relocated from lib.rs, 04 §1 rule 3)
//! The git runner every read goes through.

use std::path::PathBuf;

use sloppy_core::process::Cmd;
use sloppy_core::{Error, Failure, GitError, Result};

/// `git -C <cwd> <args…>`: logged, the inherited env, 256 MiB stdout cap, no timeout (D3a-R1). A read doesn't
/// refresh the index: it's watched (`sloppy_agents`' Watchers), and a diff reloaded for a change would be one.
pub async fn git(cwd: &str, args: &[&str]) -> Result<String, GitError> {
    // C-R19: no spawn cwd, the -C dir goes on the error instead (gaps/C-WP5.md 3)
    Cmd::new("git")
        .args(["-C", cwd])
        .args(args)
        .display_args(args.iter().map(|a| a.to_string()).collect())
        .max_output(256 * 1024 * 1024)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .logged("git", format!("{} in {cwd}", args.join(" ")))
        .output()
        .await
        .map(|out| out.stdout)
        .map_err(|e| {
            let mut e = match e {
                Error::Process(p) => p,
                // an IO error reading the pipes after the spawn
                other => GitError {
                    program: "git".into(),
                    args: args.iter().map(|a| a.to_string()).collect(),
                    argv: ["-C", cwd].iter().chain(args).map(|a| a.to_string()).collect(),
                    cwd: None,
                    code: None,
                    failure: Failure::Spawn(std::io::ErrorKind::Other),
                    stdout: String::new(),
                    stderr: other.to_string(),
                },
            };
            e.cwd = Some(PathBuf::from(cwd));
            e
        })
}

/// D3a-R3: `Invalid revision: <rev>` for an empty rev, a leading `-` or any JS whitespace.
pub(crate) fn check_rev(rev: &str) -> Result<()> {
    if rev.is_empty() || rev.starts_with('-') || rev.chars().any(sloppy_core::js::is_js_space) {
        return Err(Error::bad(format!("Invalid revision: {rev}")));
    }
    Ok(())
}
