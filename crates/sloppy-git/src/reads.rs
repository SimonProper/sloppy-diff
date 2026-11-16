//! owner: D3a-WP1 — 30 §6.2 D3a-R10..R28 (relocated from lib.rs, 04 §1 rule 3)

use futures::future::join_all;
use sloppy_core::js::js_trim;
use sloppy_core::types::{Branch, BranchKind, Commit, CommitInfo};
use sloppy_core::{Error, Result};

use crate::run::{check_rev, git};

/// The unit separator between fields, one record per line (D3a-R4).
pub(crate) const SEP: &str = "\x1f";

/// The `a/` and `b/` the parser expects, whatever diff.mnemonicPrefix or diff.noprefix say.
const DIFF_FLAGS: [&str; 4] = ["--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/"];

/// More new files than this aren't shown, a forgotten build folder shouldn't stall the page.
const MAX_UNTRACKED: usize = 500;

/// JS `line.split(SEP)[i]`, with `""` for a missing field.
pub(crate) fn field<'a>(fields: &[&'a str], i: usize) -> &'a str {
    fields.get(i).copied().unwrap_or("")
}

/// Output split on `\n`, empty lines dropped.
pub(crate) fn lines(out: &str) -> impl Iterator<Item = &str> {
    out.split('\n').filter(|l| !l.is_empty())
}

/// `rev-parse --show-toplevel`, trimmed (D3a-R10).
pub async fn repo_root(repo: &str) -> Result<String> {
    Ok(js_trim(&git(repo, &["rev-parse", "--show-toplevel"]).await?).to_string())
}

/// None on any error; "HEAD" when detached (D3a-R11).
pub async fn current_branch(root: &str) -> Option<String> {
    let out = git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).await.ok()?;
    Some(js_trim(&out).to_string())
}

/// `to == ""` is the working tree: tracked plus untracked (D3a-R12, R13).
pub async fn read_diff(root: &str, from: &str, to: &str) -> Result<String> {
    let revs: Vec<&str> = [if from.is_empty() { "HEAD" } else { from }, to]
        .into_iter()
        .filter(|r| !r.is_empty())
        .collect();
    for rev in &revs {
        check_rev(rev)?;
    }
    let mut args = vec!["-c", "core.quotePath=false", "diff"];
    args.extend(DIFF_FLAGS);
    args.push("--find-renames");
    args.extend(&revs);
    args.push("--");
    let tracked = async { Ok::<_, Error>(git(root, &args).await?) };
    if !to.is_empty() {
        return tracked.await;
    }
    let (changes, added) = futures::try_join!(tracked, untracked(root))?;
    Ok(changes + &added)
}

/// New files git doesn't track yet, as diffs from nothing (D3a-R13).
async fn untracked(root: &str) -> Result<String> {
    let out = git(root, &["ls-files", "--others", "--exclude-standard", "-z"]).await?;
    let paths: Vec<&str> = out.split('\0').filter(|p| !p.is_empty()).take(MAX_UNTRACKED).collect();
    let mut diffs = String::new();
    for run in paths.chunks(16) {
        let batch = run.iter().map(|path| async move {
            let mut args = vec!["-c", "core.quotePath=false", "diff", "--no-index"];
            args.extend(DIFF_FLAGS);
            args.extend(["--", "/dev/null", path]);
            // --no-index exits with 1 when the files differ, which they always do here
            match git(root, &args).await {
                Ok(out) => out,
                Err(e) if e.code == Some(1) => e.stdout,
                Err(_) => String::new(),
            }
        });
        for diff in join_all(batch).await {
            diffs.push_str(&diff);
        }
    }
    Ok(diffs)
}

/// None when the file isn't there at `rev` (D3a-R14).
pub async fn read_file_at(root: &str, rev: &str, path: &str) -> Result<Option<String>> {
    if path.starts_with('/') || path.split('/').any(|s| s == "..") {
        return Err(Error::bad(format!("Invalid path: {path}")));
    }
    if rev.is_empty() {
        let file = std::path::Path::new(root).join(path);
        return Ok(tokio::fs::read(file)
            .await
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned()));
    }
    check_rev(rev)?;
    Ok(git(root, &["cat-file", "blob", &format!("{rev}:{path}")]).await.ok())
}

/// Every file at `rev`; for the working tree (""), the tracked ones and the new ones git doesn't ignore.
pub async fn list_files(root: &str, rev: &str) -> Result<Vec<String>> {
    let out = if rev.is_empty() {
        git(root, &["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).await?
    } else {
        check_rev(rev)?;
        git(root, &["ls-tree", "-r", "-z", "--name-only", rev]).await?
    };
    Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
}

/// Local branches, remote branches and tags, most recently touched first (D3a-R15).
pub async fn list_branches(root: &str) -> Result<Vec<Branch>> {
    let format = [
        "%(refname)",
        "%(refname:short)",
        "%(objectname:short)",
        "%(HEAD)",
        "%(creatordate:iso-strict)",
        "%(contents:subject)",
    ]
    .join(SEP);
    let out = git(
        root,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            &format!("--format={format}"),
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )
    .await?;
    Ok(lines(&out)
        .map(|line| line.split(SEP).collect::<Vec<_>>())
        // origin/HEAD is a pointer to another remote branch, not a branch of its own
        .filter(|f| !field(f, 0).ends_with("/HEAD"))
        .map(|f| {
            let r = field(&f, 0);
            Branch {
                name: field(&f, 1).into(),
                kind: if r.starts_with("refs/heads/") {
                    BranchKind::Local
                } else if r.starts_with("refs/tags/") {
                    BranchKind::Tag
                } else {
                    BranchKind::Remote
                },
                sha: field(&f, 2).into(),
                current: field(&f, 3) == "*",
                date: field(&f, 4).into(),
                subject: field(&f, 5).into(),
            }
        })
        .collect())
}

/// TS default limit 200, passed explicitly (D3a-R17).
pub async fn list_commits(root: &str, rev: &str, limit: usize) -> Result<Vec<Commit>> {
    // straight from the url, `--output=<file>` would have git log overwrite that file
    let rev = if rev.is_empty() { "HEAD" } else { rev };
    check_rev(rev)?;
    Ok(log(root, &[&format!("-n{limit}"), rev]).await)
}

/// TS default limit 300 (D3a-R17).
pub async fn recent_commits(root: &str, limit: usize) -> Result<Vec<Commit>> {
    Ok(log(
        root,
        &[
            &format!("-n{limit}"),
            "--date-order",
            "HEAD",
            "--branches",
            "--tags",
            "--remotes",
        ],
    )
    .await)
}

/// D3a-R16: any error gives no commits.
async fn log(root: &str, args: &[&str]) -> Vec<Commit> {
    let format = format!("--format={}", ["%h", "%s", "%an", "%cI", "%D", "%p"].join(SEP));
    let mut all = vec!["log", &format];
    all.extend(args);
    all.push("--");
    let out = git(root, &all).await.unwrap_or_default();
    lines(&out)
        .map(|line| {
            let f: Vec<&str> = line.split(SEP).collect();
            let (refs, parents) = (field(&f, 4), field(&f, 5));
            Commit {
                sha: field(&f, 0).into(),
                subject: field(&f, 1).into(),
                author: field(&f, 2).into(),
                date: field(&f, 3).into(),
                parents: split_list(parents),
                refs: if refs.is_empty() {
                    vec![]
                } else {
                    refs.split(", ")
                        .map(|r| {
                            let r = r.strip_prefix("HEAD -> ").unwrap_or(r);
                            r.strip_prefix("tag: ").unwrap_or(r)
                        })
                        .filter(|r| *r != "HEAD" && !r.ends_with("/HEAD"))
                        .map(String::from)
                        .collect()
                },
            }
        })
        .collect()
}

/// `s.split(' ')`, or none when empty.
fn split_list(s: &str) -> Vec<String> {
    if s.is_empty() {
        vec![]
    } else {
        s.split(' ').map(String::from).collect()
    }
}

/// Short but collision-safe sha of the commit `rev` points at (D3a-R18).
pub async fn resolve_commit(root: &str, rev: &str) -> Result<String> {
    check_rev(rev)?;
    let out = git(
        root,
        &["rev-parse", "--short=12", "--verify", &format!("{rev}^{{commit}}")],
    )
    .await?;
    Ok(js_trim(&out).to_string())
}

/// origin's HEAD, else main, master or trunk (D3a-R19).
pub async fn default_branch(root: &str) -> Option<String> {
    let remote = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .await
        .unwrap_or_default();
    if !js_trim(&remote).is_empty() {
        return Some(js_trim(&remote).to_string());
    }
    for name in ["main", "master", "trunk"] {
        let verify = git(
            root,
            &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{name}")],
        )
        .await;
        if verify.is_ok() {
            return Some(name.to_string());
        }
    }
    None
}

/// D3a-R20: None when git finds no merge base; a failed resolve still fails.
pub async fn merge_base(root: &str, a: &str, b: &str) -> Result<Option<String>> {
    match git(root, &["merge-base", a, b]).await {
        Ok(sha) => resolve_commit(root, js_trim(&sha)).await.map(Some),
        Err(_) => Ok(None),
    }
}

/// The empty tree, what a repository's first commit is compared against (D3a-R21).
pub async fn empty_tree(root: &str) -> Result<String> {
    Ok(js_trim(&git(root, &["hash-object", "-t", "tree", "/dev/null"]).await?).to_string())
}

/// `^[0-9a-f]{40,64}$`.
pub(crate) fn is_full_sha(s: &str) -> bool {
    (40..=64).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

async fn is_empty_tree(root: &str, rev: &str) -> Result<bool> {
    Ok(is_full_sha(rev) && rev == empty_tree(root).await?)
}

/// `stop` from the empty tree, else `start..stop` (D3a-R22, R23).
async fn range(root: &str, start: &str, stop: &str) -> Result<String> {
    check_rev(start)?;
    check_rev(stop)?;
    Ok(if is_empty_tree(root, start).await? {
        stop.to_string()
    } else {
        format!("{start}..{stop}")
    })
}

/// Commits in start..stop, oldest first (D3a-R22).
pub async fn commits_in_range(root: &str, start: &str, stop: &str) -> Result<Vec<Commit>> {
    let range = range(root, start, stop).await?;
    let mut commits = list_commits(root, &range, 500).await?;
    commits.reverse();
    Ok(commits)
}

/// Messages and file stats of start..stop, oldest first (D3a-R23).
pub async fn commit_log(root: &str, start: &str, stop: &str) -> Result<String> {
    let range = range(root, start, stop).await?;
    Ok(git(
        root,
        &[
            "log",
            "--reverse",
            "--format=commit %h%n%s%n%n%b",
            "--stat=100",
            &range,
            "--",
        ],
    )
    .await?)
}

/// Subject, message, author and parents of one commit (D3a-R24).
pub async fn commit_info(root: &str, rev: &str) -> Result<CommitInfo> {
    check_rev(rev)?;
    let format = format!(
        "--format={}",
        ["%h", "%s", "%an", "%cI", "%p", "%H", "%P", "%b"].join(SEP)
    );
    let out = git(root, &["show", "-s", &format, &format!("{rev}^{{commit}}")])
        .await
        .map_err(|_| Error::bad(format!("No commit named {rev}")))?;
    let f: Vec<&str> = out.split(SEP).collect();
    Ok(CommitInfo {
        sha: field(&f, 0).into(),
        subject: field(&f, 1).into(),
        author: field(&f, 2).into(),
        date: field(&f, 3).into(),
        parents: split_list(field(&f, 4)),
        hash: field(&f, 5).into(),
        parent_hashes: split_list(field(&f, 6)),
        body: js_trim(&f.get(7..).unwrap_or_default().join(SEP)).to_string(),
    })
}

/// A commit, or the empty tree for `<root commit>^` (D3a-R25).
pub async fn resolve_start(root: &str, rev: &str) -> Result<String> {
    check_rev(rev)?;
    if is_empty_tree(root, rev).await? {
        return Ok(rev.to_string());
    }
    let error = match resolve_commit(root, rev).await {
        Ok(sha) => return Ok(sha),
        Err(e) => e,
    };
    if let Some(first) = rev.strip_suffix('^')
        && let Ok(info) = commit_info(root, first).await
        && info.parents.is_empty()
    {
        return empty_tree(root).await;
    }
    Err(error)
}

/// Changes whenever a ref, HEAD or the checked-out branch does (D3a-R26).
pub async fn ref_state(root: &str) -> Result<String> {
    let (refs, head, branch) = tokio::join!(
        // %(symref) catches origin/HEAD pointing elsewhere, which moves the default branch
        git(root, &["for-each-ref", "--format=%(objectname) %(refname) %(symref)"]),
        git(root, &["rev-parse", "-q", "--verify", "HEAD"]),
        git(root, &["symbolic-ref", "-q", "HEAD"]),
    );
    Ok(format!(
        "{}{}{}",
        head.unwrap_or_default(),
        branch.unwrap_or_default(),
        refs?
    ))
}

/// The commits `name` pointed at, newest first, from its reflog (D3a-R27).
pub async fn former_tips(root: &str, name: &str) -> Result<Vec<String>> {
    check_rev(name)?;
    let out = git(root, &["log", "-g", "--format=%H", name, "--"])
        .await
        .unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    Ok(lines(&out).filter(|l| seen.insert(*l)).map(String::from).collect())
}

/// `name == default_base || default_base.ends_with("/" + name)` (D3a-R28).
pub fn is_default_branch(name: &str, default_base: Option<&str>) -> bool {
    default_base.is_some_and(|base| base == name || base.ends_with(&format!("/{name}")))
}
