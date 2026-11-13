//! owner: D8-WP9 — 80 §7.1 R85–R87: the sidebar's pure rules (sync actions, standing, conflict texts, age)

use sloppy_core::types::{Operation, SessionStatus, WorktreeStatus};

pub(super) const BUSY: &str = "Wait for the agent's turn to end";

/// A sync action (R86).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pull,
    Push,
    Rebase,
}

/// Some session in `t` is running or starting.
pub fn busy(t: &WorktreeStatus) -> bool {
    t.tree
        .sessions
        .iter()
        .any(|x| matches!(x.status, SessionStatus::Running | SessionStatus::Starting))
}

/// Commits its upstream doesn't have, or the base's when never pushed.
pub fn unpushed(t: &WorktreeStatus) -> u32 {
    t.sync
        .ahead
        .unwrap_or(if t.tree.main { 0 } else { t.sync.ahead_base.unwrap_or(0) })
}

/// R86 as upstream: pull when only behind its upstream, else rebase when behind the base and push what's unpushed.
pub fn actions(t: &WorktreeStatus) -> Vec<Kind> {
    let x = &t.sync;
    if x.conflicts.is_some() {
        return vec![];
    }
    if x.behind.unwrap_or(0) > 0 && x.ahead.unwrap_or(0) == 0 {
        return vec![Kind::Pull];
    }
    let mut out = vec![];
    if x.behind_base.unwrap_or(0) > 0 {
        out.push(Kind::Rebase);
    }
    if t.tree.branch.is_some() && unpushed(t) > 0 {
        out.push(Kind::Push);
    }
    out
}

/// The button's text.
pub fn action_label(t: &WorktreeStatus, k: Kind) -> &'static str {
    match k {
        Kind::Pull => "Pull",
        Kind::Push if t.sync.behind.unwrap_or(0) > 0 => "Force push",
        Kind::Push => "Push",
        Kind::Rebase => "Rebase",
    }
}

/// The button's tooltip.
pub fn action_title(t: &WorktreeStatus, k: Kind) -> String {
    if busy(t) {
        return BUSY.into();
    }
    let stashed = if t.sync.dirty {
        ", its uncommitted changes stashed and put back"
    } else {
        ""
    };
    match k {
        Kind::Pull => format!("Fast-forwards to its upstream{stashed}"),
        Kind::Push if t.sync.behind.unwrap_or(0) > 0 => "Diverged from its upstream, a rebase rewrote it: git push \
             --force-with-lease --force-if-includes, refused if the remote has commits you haven't pulled"
            .into(),
        Kind::Push => format!(
            "git push{}{}",
            if t.sync.ahead.is_none() {
                " --set-upstream origin"
            } else {
                ""
            },
            if t.tree.main { "" } else { " --force-with-lease" }
        ),
        Kind::Rebase => format!(
            "git rebase {}{stashed}, conflicts are left for the agent",
            t.sync.base.as_deref().unwrap_or("")
        ),
    }
}

/// R85: what the ahead and behind counts say, for their tooltip.
pub fn standing(t: &WorktreeStatus) -> Vec<String> {
    let x = &t.sync;
    let mut out = vec![];
    if let Some(a) = x.ahead {
        let b = x.behind.unwrap_or(0);
        out.push(if a > 0 && b > 0 {
            format!("Diverged from its upstream: {a} ahead, {b} behind. Rebase or merge first")
        } else {
            format!("{a} ahead of its upstream, {b} behind")
        });
    }
    if let Some(n) = x.behind_base.filter(|n| *n > 0) {
        out.push(format!("{n} behind {}", x.base.as_deref().unwrap_or("")));
    }
    if x.added > 0 || x.removed > 0 {
        out.push(format!("uncommitted: +{} \u{2212}{}", x.added, x.removed));
    }
    out
}

pub(super) fn op_name(op: Operation) -> &'static str {
    match op {
        Operation::Rebase => "rebase",
        Operation::Merge => "merge",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
    }
}

pub(super) fn files(n: usize, one: &str, many: &str) -> String {
    let n_ = if n == 0 { "its".to_string() } else { n.to_string() };
    format!("{n_} {}", if n == 1 { one } else { many })
}

/// R87: what the box under a worktree in conflict says.
pub fn conflicted(t: &WorktreeStatus) -> String {
    let n = t.sync.conflicts.as_ref().map_or(0, Vec::len);
    match t.sync.operation {
        Some(Operation::Rebase) => format!("Rebase stopped on {}", files(n, "conflict", "conflicts")),
        Some(op) => format!("A {} is stopped on {}", op_name(op), files(n, "conflict", "conflicts")),
        None if t.sync.stash_conflict => format!(
            "Your stashed changes conflict in {}, and are kept in the stash too",
            files(n, "file", "files")
        ),
        None => format!("{} in conflict", files(n, "file is", "files are")),
    }
}

/// R87: the prompt for the agent.
pub fn resolution(t: &WorktreeStatus) -> String {
    let list = t
        .sync
        .conflicts
        .iter()
        .flatten()
        .map(|f| format!("`{f}`"))
        .collect::<Vec<_>>()
        .join(", ");
    match t.sync.operation {
        Some(Operation::Rebase) => format!(
            "The rebase of this branch onto {} stopped on conflicts in {list}. Resolve them, keeping what both sides \
             meant where they overlap, `git add` each file, then run `GIT_EDITOR=true git rebase --continue`, again \
             for each commit that stops, until the rebase is done. Don't abort it.",
            t.sync.base.as_deref().unwrap_or("the base")
        ),
        Some(op) => {
            let op = op_name(op);
            let finish = if op == "merge" {
                "commit --no-edit".to_string()
            } else {
                format!("{op} --continue")
            };
            format!(
                "A {op} in this worktree stopped on conflicts in {list}. Resolve them, keeping what both sides meant, \
                 `git add` each file, then finish it with `GIT_EDITOR=true git {finish}`."
            )
        }
        None if t.sync.stash_conflict => format!(
            "Bringing this branch up to date stashed the uncommitted changes, and putting them back conflicted in \
             {list}: they have conflict markers now, and the changes are also kept in the stash. Resolve the \
             markers, keeping both the changes and what the branch now has, then `git restore --staged` those files \
             so they stay uncommitted, and `git stash drop` once nothing in the stash is missing from the files. \
             Don't commit."
        ),
        None => format!(
            "These files are in conflict: {list}. Find out why, resolve them keeping what both sides meant, and tell \
             me what you did."
        ),
    }
}

/// `"now"`, `"5m"`, `"3h"`, `"2d"` since `at` (ms).
pub fn age(now: f64, at: f64) -> String {
    let m = ((now - at) / 60_000.0).floor();
    if m < 1.0 {
        "now".into()
    } else if m < 60.0 {
        format!("{m}m")
    } else if m < 1440.0 {
        format!("{}h", (m / 60.0).floor())
    } else {
        format!("{}d", (m / 1440.0).floor())
    }
}
