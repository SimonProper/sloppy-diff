//! owner: D3a-WP1 — 30 §6.3 D3a-R30..R33: where a branch split off, its description, the nearest branch

use std::cmp::Ordering;
use std::collections::HashSet;

use futures::future::join_all;
use sloppy_core::js::js_trim;
use sloppy_core::types::{BranchBase, BranchInfo};
use sloppy_core::{Error, Result};

use crate::reads::{
    SEP, commits_in_range, empty_tree, field, is_default_branch, is_full_sha, lines, merge_base, resolve_commit,
};
use crate::run::{check_rev, git};

/// Each candidate costs a few git calls, the right one is almost always near the front.
const MAX_CANDIDATES: usize = 25;

/// One line of the "ref list" (30 §6.3).
#[derive(Debug)]
struct Ref {
    refname: String,
    short: String,
    part: String,
    local: bool,
    /// commits the ref has that X lacks
    ahead: i64,
    /// commits X has that the ref lacks; 0 = the ref contains X
    behind: i64,
}

/// `feature` for both refs/heads/feature and refs/remotes/origin/feature.
fn branch_part(refname: &str) -> String {
    let r = refname.strip_prefix("refs/heads/").unwrap_or(refname);
    match r.strip_prefix("refs/remotes/") {
        Some(rest) => match rest.split_once('/') {
            Some((remote, branch)) if !remote.is_empty() => branch.to_string(),
            _ => r.to_string(),
        },
        None => r.to_string(),
    }
}

/// `for-each-ref` with `%(ahead-behind:<x>)` over local and remote branches, `/HEAD` refs dropped.
async fn ref_list(root: &str, x: &str, contains: bool) -> Result<Vec<Ref>> {
    let format = format!(
        "--format={}",
        ["%(refname)", "%(refname:short)", &format!("%(ahead-behind:{x})")].join(SEP)
    );
    let contains_arg = format!("--contains={x}");
    let mut args = vec!["for-each-ref", &format];
    if contains {
        args.push(&contains_arg);
    }
    args.extend(["refs/heads", "refs/remotes"]);
    let out = git(root, &args).await?;
    Ok(lines(&out)
        .map(|line| {
            let f: Vec<&str> = line.split(SEP).collect();
            let refname = field(&f, 0);
            let mut counts = field(&f, 2).split(' ').map(|n| n.parse::<i64>().unwrap_or(0));
            Ref {
                refname: refname.into(),
                short: field(&f, 1).into(),
                part: branch_part(refname),
                local: refname.starts_with("refs/heads/"),
                ahead: counts.next().unwrap_or(0),
                behind: counts.next().unwrap_or(0),
            }
        })
        .filter(|r| !r.refname.ends_with("/HEAD"))
        .collect())
}

/// Where `name` split off (D3a-R30). None when there's nothing to compare against.
pub async fn branch_base(root: &str, name: &str, default_base: Option<&str>) -> Result<Option<BranchBase>> {
    check_rev(name)?;
    let refs = ref_list(root, name, false).await?;
    let me = refs
        .iter()
        .find(|r| r.short == name)
        .ok_or_else(|| Error::bad(format!("{name} isn't a branch")))?;
    let main = default_base
        .and_then(|d| refs.iter().find(|r| r.short == d))
        .map(|r| r.part.as_str());
    let is_main = |r: &Ref| Some(r.part.as_str()) == main;
    // the most recent shared history, then the default branch, a local copy,
    // and the branch that moved on the least since
    let order = |a: &&Ref, b: &&Ref| -> Ordering {
        a.behind
            .cmp(&b.behind)
            .then(is_main(b).cmp(&is_main(a)))
            .then(b.local.cmp(&a.local))
            .then(a.ahead.cmp(&b.ahead))
    };

    if is_main(me) {
        // the default branch split off nothing, the best it can do is what isn't pushed yet
        let mut upstream: Vec<&Ref> = refs
            .iter()
            .filter(|r| is_main(r) && !std::ptr::eq(*r, me) && r.behind > 0)
            .collect();
        upstream.sort_by(order);
        let Some(base) = upstream.first() else { return Ok(None) };
        let point = merge_base(root, &base.short, name).await?;
        return Ok(point.map(|merge_base| BranchBase {
            name: base.short.clone(),
            merge_base,
            merged: false,
        }));
    }
    let common = js_trim(&git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?).to_string();
    // a new branch nothing was committed on yet, a worktree's with only uncommitted work: what the branch it
    // was taken off has is not its change. One that's on a remote too may have got its commits elsewhere
    let unpushed = me.local && !refs.iter().any(|r| r.part == me.part && !std::ptr::eq(r, me));
    let mut holders: Vec<&Ref> = refs.iter().filter(|r| r.part != me.part && r.behind == 0).collect();
    holders.sort_by(order);
    if let (true, Some(holder)) = (unpushed, holders.first())
        && never_committed_on(&common, &me.refname).await
    {
        return Ok(Some(BranchBase {
            name: holder.short.clone(),
            merge_base: resolve_commit(root, name).await?,
            merged: false,
        }));
    }
    if let Some(into) = refs.iter().find(|r| is_main(r) && r.behind == 0) {
        return merged_base(root, name, &into.short).await.map(Some);
    }

    // its own copies on remotes would only show what isn't pushed
    let mut candidates: Vec<&Ref> = refs.iter().filter(|r| r.part != me.part && r.behind > 0).collect();
    candidates.sort_by(order);
    // a branch taken off this one shares as much history with it as its real base does, the reflog
    // tells them apart by where each was created. Checked out again from a remote, the local copy is
    // newer than the branch, its copies there say when it really started
    let copies = refs
        .iter()
        .filter(|r| r.part == me.part)
        .map(|r| created_at(&common, &r.refname));
    let mut created: Vec<Creation> = join_all(copies).await.into_iter().flatten().collect();
    created.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(Ordering::Equal));
    let started = created.into_iter().next();
    // its own line of work, a branch merged into it forks off somewhere else
    let line_out = git(root, &["rev-list", "--first-parent", "-n5000", name]).await?;
    let line: HashSet<&str> = line_out.split('\n').collect();

    // candidates sharing as much history form a tier, the closest tier decides
    let mut tiers: Vec<(i64, Vec<&Ref>)> = Vec::new();
    for candidate in candidates.into_iter().take(MAX_CANDIDATES) {
        match tiers.iter_mut().find(|(behind, _)| *behind == candidate.behind) {
            Some((_, tier)) => tier.push(candidate),
            None => tiers.push((candidate.behind, vec![candidate])),
        }
    }
    for (_, tier) in tiers {
        let mut fallback: Option<(&str, String)> = None;
        for candidate in tier {
            // a remote branch's reflog starts when it was first fetched, one first seen further
            // along this one or later was still taken off it
            if let Some(started) = &started
                && let Some(other) = created_at(&common, &candidate.refname).await
                && taken_off(root, &other, started).await
            {
                continue;
            }
            let point = git(root, &["merge-base", &candidate.short, name])
                .await
                .unwrap_or_default();
            let point = js_trim(&point);
            if point.is_empty() {
                continue;
            }
            if line.contains(point) {
                return Ok(Some(BranchBase {
                    name: candidate.short.clone(),
                    merge_base: resolve_commit(root, point).await?,
                    merged: false,
                }));
            }
            // merging the default branch in to catch up leaves its merge-base on the merged side,
            // what's new since is still what the branch changed. Only when nothing as close forks
            // off the branch's own line, a merged-in sibling would look the same
            if is_main(candidate) && fallback.is_none() {
                fallback = Some((&candidate.short, point.to_string()));
            }
        }
        if let Some((name, point)) = fallback {
            return Ok(Some(BranchBase {
                name: name.to_string(),
                merge_base: resolve_commit(root, &point).await?,
                merged: false,
            }));
        }
    }
    Ok(None)
}

#[derive(Debug)]
struct Creation {
    sha: String,
    /// seconds since the epoch
    time: f64,
}

/// The commit a ref was created at and when, from the first line of its reflog.
async fn created_at(common: &str, refname: &str) -> Option<Creation> {
    let path = std::path::Path::new(common).join("logs").join(refname);
    let log = tokio::fs::read(path)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    parse_creation(&log)
}

/// The branch's reflog still starts where it was made and shows it only ever moved along other branches:
/// rebased, reset (`branch -f` too) or fast-forwarded, never committed on. No reflog, or one cut short, doesn't say.
async fn never_committed_on(common: &str, refname: &str) -> bool {
    let path = std::path::Path::new(common).join("logs").join(refname);
    let log = tokio::fs::read(path)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let moved_only = |line: &str| {
        let message = line.split_once('\t').map_or("", |(_, m)| m);
        ["branch:", "rebase (finish)", "reset:"]
            .iter()
            .any(|p| message.starts_with(p))
            || message.contains("Fast-forward")
    };
    parse_creation(&log).is_some() && lines(&log).all(moved_only)
}

/// "<old sha> <new sha> <who> <when> <zone>\t<message>", old is zeros on creation.
fn parse_creation(log: &str) -> Option<Creation> {
    // JS `log.slice(0, log.indexOf('\t'))`: without a tab that drops the last char
    let head = match log.find('\t') {
        Some(i) => &log[..i],
        None => log.char_indices().last().map_or("", |(i, _)| &log[..i]),
    };
    let fields: Vec<&str> = head.split(' ').collect();
    let (old, sha) = (fields[0], field(&fields, 1));
    let time = fields.len().checked_sub(2).map_or(f64::NAN, |i| js_number(fields[i]));
    let created = !old.is_empty() && old.bytes().all(|b| b == b'0') && is_full_sha(sha);
    (created && time.is_finite()).then(|| Creation { sha: sha.into(), time })
}

/// JS `Number(s)` for a decimal field: `""` is 0, anything unparsable NaN.
fn js_number(s: &str) -> f64 {
    let s = js_trim(s);
    if s.is_empty() {
        0.0
    } else {
        s.parse().unwrap_or(f64::NAN)
    }
}

/// A branch created at `other` was taken off one that `started`, further along it or later.
async fn taken_off(root: &str, other: &Creation, started: &Creation) -> bool {
    if other.sha == started.sha {
        return other.time > started.time;
    }
    git(root, &["merge-base", "--is-ancestor", &started.sha, &other.sha])
        .await
        .is_ok()
}

/// A branch merged into `into`: compared against where it split off the first-parent line of
/// `into`, just before the merge commit (D3a-R31).
async fn merged_base(root: &str, name: &str, into: &str) -> Result<BranchBase> {
    // first-parent commits of `into` that contain the branch, the oldest is the merge
    let out = git(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--ancestry-path",
            &format!("{name}..{into}"),
        ],
    )
    .await?;
    let merge = lines(&out).last().map(|m| format!("{m}^1"));
    let point = async {
        match &merge {
            Some(m) => merge_base(root, m, name).await,
            None => Ok(None),
        }
    };
    let (point, tip) = futures::try_join!(point, resolve_commit(root, name))?;
    // fast-forwarded, or simply behind: it has nothing of its own, its last commit is what it
    // shows, against nothing when that's the first commit
    match point {
        Some(point) if point != tip => Ok(BranchBase {
            name: into.into(),
            merge_base: point,
            merged: true,
        }),
        _ => {
            let previous = match resolve_commit(root, &format!("{tip}^")).await {
                Ok(sha) => sha,
                Err(_) => empty_tree(root).await?,
            };
            Ok(BranchBase {
                name: into.into(),
                merge_base: previous,
                merged: false,
            })
        }
    }
}

/// Fails with `Error::NoUnpushedCommits(name)` on the default branch with nothing unpushed (D3a-R32).
pub async fn describe_branch(root: &str, name: &str, default_base: Option<&str>) -> Result<BranchInfo> {
    let (base, tip) = futures::try_join!(branch_base(root, name, default_base), resolve_commit(root, name))?;
    let Some(base) = base else {
        if is_default_branch(name, default_base) {
            return Err(Error::NoUnpushedCommits(name.into()));
        }
        return Err(Error::msg(format!(
            "Couldn't tell which branch {name} was taken from, pick a range instead"
        )));
    };
    let commits = commits_in_range(root, &base.merge_base, &tip).await?;
    Ok(BranchInfo {
        name: name.into(),
        base: base.name,
        merge_base: base.merge_base,
        merged: base.merged,
        tip,
        commits,
    })
}

/// The branch `rev` belongs to most (D3a-R33): the default branch when it's on its own line,
/// else the containing branch whose tip it's nearest to, ties to `prefer` in order, then local.
pub async fn nearest_branch(
    root: &str,
    rev: &str,
    default_base: Option<&str>,
    prefer: &[&str],
) -> Result<Option<String>> {
    check_rev(rev)?;
    let all = ref_list(root, rev, true).await?;
    // a remote copy of a local branch is the same branch, the local one stands for both
    let locals: HashSet<&str> = all.iter().filter(|r| r.local).map(|r| r.part.as_str()).collect();
    let mut refs: Vec<&Ref> = all
        .iter()
        .filter(|r| r.local || !locals.contains(r.part.as_str()))
        .collect();

    let main = default_base
        .and_then(|d| all.iter().find(|r| r.short == d))
        .map(|r| r.part.as_str());
    if let Some(mainline) = refs.iter().find(|r| Some(r.part.as_str()) == main)
        && on_first_parent_line(root, rev, &mainline.short).await
    {
        return Ok(Some(mainline.short.clone()));
    }

    let rank = |name: &str| prefer.iter().position(|p| *p == name).unwrap_or(prefer.len());
    refs.sort_by(|a, b| {
        a.ahead
            .cmp(&b.ahead)
            .then(rank(&a.short).cmp(&rank(&b.short)))
            .then(b.local.cmp(&a.local))
    });
    Ok(refs.first().map(|r| r.short.clone()))
}

/// Whether `rev` was committed on `branch` itself, not on a branch merged into it.
async fn on_first_parent_line(root: &str, rev: &str, branch: &str) -> bool {
    let (of_rev, of_branch) = (format!("{rev}^{{commit}}"), format!("{branch}^{{commit}}"));
    let (a, b) = (
        ["rev-parse", "--verify", &of_rev],
        ["rev-parse", "--verify", &of_branch],
    );
    let (sha, tip) = tokio::join!(git(root, &a), git(root, &b));
    let (Ok(sha), Ok(tip)) = (sha, tip) else { return false };
    let sha = js_trim(&sha);
    if sha.is_empty() {
        return false;
    }
    if sha == js_trim(&tip) {
        return true;
    }
    // first-parent commits of the branch that contain rev, each with its parents
    let after = git(
        root,
        &[
            "rev-list",
            "--first-parent",
            "--ancestry-path",
            "--parents",
            &format!("{sha}..{branch}"),
        ],
    )
    .await
    .unwrap_or_default();
    // the oldest follows rev directly when rev is on the line, else it's the merge that brought it in
    js_trim(&after)
        .split('\n')
        .next_back()
        .and_then(|l| l.split(' ').nth(1))
        == Some(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts() {
        assert_eq!(branch_part("refs/heads/feature"), "feature");
        assert_eq!(branch_part("refs/remotes/origin/feature"), "feature");
        assert_eq!(branch_part("refs/remotes/origin/a/b"), "a/b");
        assert_eq!(branch_part("refs/heads/refs/remotes/x/y"), "y");
    }

    #[test]
    fn creation_from_the_first_reflog_line() {
        let z = "0".repeat(40);
        let sha = "a".repeat(40);
        let c = parse_creation(&format!("{z} {sha} t <t@t> 3 +0000\tbranch: Created\n")).unwrap();
        assert_eq!((c.sha.as_str(), c.time), (sha.as_str(), 3.0));
        assert!(parse_creation(&format!("{sha} {sha} t <t@t> 3 +0000\tx")).is_none());
        assert!(parse_creation("").is_none());
        // no tab: JS drops the last char, which here is the zone's last digit
        assert_eq!(parse_creation(&format!("{z} {sha} t 5 +0000")).unwrap().time, 5.0);
    }
}
