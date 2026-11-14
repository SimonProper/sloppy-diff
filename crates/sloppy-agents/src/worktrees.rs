//! owner: D8-WP3 — 80 §6.4 R45–R52: add/remove/check_worktree/branch_for; re-exports sloppy_git::{list_worktrees, main_checkout}

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use sloppy_core::js::js_trim;
use sloppy_core::types::AgentsPage;
use sloppy_core::{Error, Result, env, paths};
use sloppy_git::git;

use crate::branch::slug_of;
use crate::sync::{base_ref, fetch_now, strip_remote};

/// The code lives in `sloppy_git` (04 §10 G1); `sloppy_git`'s own `fake` switch covers them.
pub use sloppy_git::{list_worktrees, main_checkout};

/// D8-R47: `cwd` if some worktree path equals it exactly, else "<cwd> isn't a worktree of <repo>".
pub async fn check_worktree(repo: &str, cwd: &str) -> Result<String> {
    if !list_worktrees(repo).await?.iter().any(|w| w.path == cwd) {
        return Err(Error::bad(format!("{cwd} isn't a worktree of {repo}")));
    }
    Ok(cwd.to_string())
}

/// `GET /agents` load (02 §10.1): `repo` param, else `REPO`, else the cwd; `here` = its repo_root,
/// `repo` = main_checkout(here).
pub async fn agents_page(repo: Option<&str>) -> Result<AgentsPage> {
    let param = match repo
        .filter(|r| !r.is_empty())
        .map(str::to_string)
        .or_else(|| env::var("REPO"))
    {
        Some(param) => param,
        None => std::env::current_dir()?.to_string_lossy().into_owned(),
    };
    let load = async {
        let here = sloppy_git::repo_root(&param).await?;
        Ok::<_, Error>(AgentsPage {
            repo: main_checkout(&here).await?,
            here,
        })
    };
    load.await.map_err(|e| match e {
        Error::BadRequest(_) => e,
        e => Error::bad(e.to_string()),
    })
}

/// R49
pub(crate) async fn branch_for(repo: &str, text: &str) -> Result<String> {
    let slug = slug_of(text);
    let out = git(repo, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]).await?;
    let taken: HashSet<&str> = out.split('\n').collect();
    let mut name = slug.clone();
    let mut n = 2;
    while taken.contains(name.as_str()) {
        name = format!("{slug}-{n}");
        n += 1;
    }
    Ok(name)
}

/// The folder a new worktree of `main` gets, beside the others the app made.
fn worktree_path(main: &str, name: &str) -> String {
    let repo = Path::new(main).file_name().unwrap_or_default();
    paths::worktrees_dir()
        .join(repo)
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// R50
pub(crate) async fn add_worktree(repo: &str, branch: &str, base: &str) -> Result<String> {
    let main = main_checkout(repo).await?;
    let branch = js_trim(&git(&main, &["check-ref-format", "--branch", js_trim(branch)]).await?).to_string();
    if base.starts_with('-') {
        return Err(Error::bad(format!("{base} isn't a branch")));
    }
    let path = worktree_path(&main, &branch.replace('/', "-"));
    // off the remote's copy of the base as it is now, not a local one that may be behind
    fetch_now(&main, None).await;
    let origin = format!("origin/{base}");
    let remote = !base.is_empty() && git(&main, &["rev-parse", "--verify", "--quiet", &origin]).await.is_ok();
    let start = if remote {
        origin.as_str()
    } else if base.is_empty() {
        "HEAD"
    } else {
        base
    };
    git(&main, &["worktree", "add", "--no-track", "-b", &branch, &path, start]).await?;
    Ok(path)
}

/// A worktree on a branch there already is: `branch` itself if it's local, else the local branch git
/// makes to track the remote one (`origin/x` as `x`).
pub(crate) async fn add_branch_worktree(repo: &str, branch: &str) -> Result<String> {
    let main = main_checkout(repo).await?;
    let name = js_trim(&git(&main, &["check-ref-format", "--branch", js_trim(branch)]).await?).to_string();
    let exists = async |r: String| git(&main, &["rev-parse", "--verify", "--quiet", &r]).await.is_ok();
    let local = if exists(format!("refs/heads/{name}")).await {
        name.as_str()
    } else {
        // the remote's copy as it is now
        fetch_now(&main, None).await;
        if !exists(format!("refs/remotes/{name}")).await {
            return Err(Error::bad(format!("{name} isn't a branch")));
        }
        strip_remote(&name)
    };
    let path = worktree_path(&main, &local.replace('/', "-"));
    git(&main, &["worktree", "add", &path, local]).await?;
    Ok(path)
}

/// R51
pub(crate) async fn add_pr_worktree(repo: &str, number: u64) -> Result<String> {
    let main = main_checkout(repo).await?;
    let n = sloppy_gh::check_pr_number(&number.to_string())?;
    let path = worktree_path(&main, &format!("pr-{n}"));
    git(&main, &["worktree", "add", "--detach", &path]).await?;
    if let Err(e) = sloppy_gh::checkout_pull_request(Path::new(&path), number).await {
        let _ = git(&main, &["worktree", "remove", "--force", &path]).await;
        return Err(e);
    }
    Ok(path)
}

/// R52
pub(crate) async fn remove_worktree(repo: &str, path: &str, force: bool) -> Result<()> {
    let main = main_checkout(repo).await?;
    if path == main {
        return Err(Error::bad("The main checkout isn't removed"));
    }
    let Some(tree) = list_worktrees(&main).await?.into_iter().find(|w| w.path == path) else {
        return Err(Error::bad(format!("{path} isn't a worktree of {repo}")));
    };
    let args: &[&str] = if force {
        &["worktree", "remove", "--force", path]
    } else {
        &["worktree", "remove", path]
    };
    if let Err(e) = git(&main, args).await {
        // git unregisters it even when the folder won't go, something writing into it as it's
        // deleted: what's left is finished here
        if list_worktrees(&main).await?.iter().any(|w| w.path == path) {
            return Err(e.into());
        }
        remove_dir(path).await?;
    }
    let base = base_ref(&main).await;
    if let Some(branch) = tree
        .branch
        .filter(|b| Some(b.as_str()) != base.as_deref().map(strip_remote))
    {
        git(&main, &["branch", "-D", &branch]).await?;
    }
    Ok(())
}

/// Node's `rm(path, {recursive, force, maxRetries: 5})`: gone already is fine.
async fn remove_dir(path: &str) -> Result<()> {
    let mut retries = 0;
    loop {
        match tokio::fs::remove_dir_all(path).await {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) if retries == 5 => return Err(e.into()),
            Err(_) => {
                retries += 1;
                tokio::time::sleep(Duration::from_millis(100 * retries)).await;
            }
            Ok(()) => return Ok(()),
        }
    }
}
