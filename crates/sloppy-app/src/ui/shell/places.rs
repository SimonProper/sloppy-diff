//! owner: D1-WP5 — 10 §6.7 R56–R58, §3.3: Place, Tabs, signal, pure tab logic (places.ts)

use serde::{Deserialize, Serialize};
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{PrSummary, SessionStatus, SessionSummary, Worktree, WorktreeStatus};

/// Where the strip is (D1-R94).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    Prs,
    Tree { path: String },
    Pr { number: u64, root: String },
}

/// Pref `worktree-tabs:<main>` as JSON `{order, closed, prs, preview}`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tabs {
    pub order: Vec<String>,
    pub closed: Vec<String>,
    pub prs: Vec<u64>,
    pub preview: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Dot,
    Check,
}

/// places.ts SIGNALS (D1-R57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signal {
    pub glyph: Glyph,
    pub class_token: &'static str,
    pub title: &'static str,
}

pub const LAST_SESSION_KEY: &str = "agents-last-session";

/// Loudest first; the last one always matches.
const SIGNALS: [Signal; 5] = [
    Signal {
        glyph: Glyph::Dot,
        class_token: "bg-mod",
        title: "Needs you",
    },
    Signal {
        glyph: Glyph::Dot,
        class_token: "bg-accent animate-pulse",
        title: "Working",
    },
    Signal {
        glyph: Glyph::Dot,
        class_token: "bg-del",
        title: "Stopped or failed, not looked at yet",
    },
    Signal {
        glyph: Glyph::Check,
        class_token: "text-accent",
        title: "Done, not looked at yet",
    },
    Signal {
        glyph: Glyph::Dot,
        class_token: "bg-muted/50",
        title: "Idle",
    },
];

/// The index of the first signal `s` matches.
fn rank(s: &SessionSummary) -> usize {
    let working = matches!(s.status, SessionStatus::Running | SessionStatus::Starting);
    if s.waiting {
        0
    } else if working {
        1
    } else if s.unread && s.failed {
        2
    } else if s.unread {
        3
    } else {
        4
    }
}

/// D1-R56.
pub fn linked_pr<'a>(tree: &Worktree, prs: &'a [PrSummary]) -> Option<&'a PrSummary> {
    // `/\/pr-(\d+)$/` on the path: a worktree made by Check out, whatever its branch is called
    let made = tree
        .path
        .rsplit_once("/pr-")
        .map(|(_, n)| n)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    // ponytail: by name only, a fork's branch named like one here matches it too
    let branch = tree.branch.as_deref().filter(|b| !b.is_empty());
    prs.iter().find(|p| {
        made.is_some_and(|m| p.number.to_string() == m)
            || branch.is_some_and(|b| p.head_ref_name == b && p.head_ref_name != p.base_ref_name)
    })
}

/// D1-R56: the first tree whose `linked_pr` has number `n`.
pub fn worktree_of_pr<'a>(n: u64, trees: &'a [WorktreeStatus], prs: &[PrSummary]) -> Option<&'a WorktreeStatus> {
    trees
        .iter()
        .find(|t| linked_pr(&t.tree, prs).is_some_and(|p| p.number == n))
}

/// D1-R57: loudest first, the first match wins.
pub fn signal(s: &SessionSummary) -> Signal {
    SIGNALS[rank(s)]
}

/// D1-R57: the open session with the lowest rank, if its rank is under 4.
pub fn loudest(sessions: &[SessionSummary]) -> Option<&SessionSummary> {
    // min_by_key keeps the first of equals, as the stable sort did
    sessions
        .iter()
        .filter(|s| s.open)
        .min_by_key(|s| rank(s))
        .filter(|s| rank(s) < SIGNALS.len() - 1)
}

/// D1-R58: stable sort, main first, then `order`, then the rest.
pub fn ordered<'a>(trees: &'a [WorktreeStatus], order: &[String]) -> Vec<&'a WorktreeStatus> {
    let at = |t: &WorktreeStatus| match order.iter().position(|p| *p == t.tree.path) {
        _ if t.tree.main => -1,
        Some(i) => i as isize,
        None => order.len() as isize,
    };
    let mut v: Vec<_> = trees.iter().collect();
    v.sort_by_key(|t| at(t));
    v
}

/// D1-R58: tree paths, then `#n` for PRs without a worktree.
pub fn tab_keys(tabs: &Tabs, trees: &[WorktreeStatus], prs: &[PrSummary]) -> Vec<String> {
    let open = ordered(trees, &tabs.order)
        .into_iter()
        .filter(|t| t.tree.main || !tabs.closed.contains(&t.tree.path))
        .map(|t| t.tree.path.clone());
    let preview = tabs.preview.filter(|n| !tabs.prs.contains(n));
    let read = tabs
        .prs
        .iter()
        .copied()
        .chain(preview)
        .filter(|&n| worktree_of_pr(n, trees, prs).is_none())
        .map(|n| format!("#{n}"));
    open.chain(read).collect()
}

/// D1-R58: quiet trees start closed.
pub fn first_tabs(trees: &[WorktreeStatus], prs: &[PrSummary]) -> Tabs {
    let quiet = |t: &&WorktreeStatus| {
        !t.tree.main && !t.tree.sessions.iter().any(|s| s.open) && linked_pr(&t.tree, prs).is_none()
    };
    Tabs {
        closed: trees.iter().filter(quiet).map(|t| t.tree.path.clone()).collect(),
        ..Tabs::default()
    }
}

/// D1-R58: browser-tab reorder of `keys`.
pub fn move_tab(keys: &[String], key: &str, over: &str) -> Vec<String> {
    let (Some(from), Some(to)) = (keys.iter().position(|k| k == key), keys.iter().position(|k| k == over)) else {
        return keys.to_vec();
    };
    if from == to || key.starts_with('#') != over.starts_with('#') {
        return keys.to_vec();
    }
    let mut next: Vec<String> = keys.iter().filter(|k| *k != key).cloned().collect();
    next.insert(to, key.to_string());
    next
}

/// D1-R58: `tabs` with order/prs/preview from the new `keys`.
pub fn reordered(tabs: &Tabs, keys: &[String]) -> Tabs {
    let trees: Vec<String> = keys.iter().filter(|k| !k.starts_with('#')).cloned().collect();
    let prs: Vec<u64> = keys.iter().filter_map(|k| k.strip_prefix('#')?.parse().ok()).collect();
    let rest = tabs.order.iter().filter(|p| !trees.contains(p)).cloned();
    Tabs {
        order: trees.iter().cloned().chain(rest).collect(),
        closed: tabs.closed.clone(),
        preview: tabs.preview.filter(|n| !prs.contains(n)),
        prs,
    }
}

/// None when missing, unparseable, or `closed` is not an array.
pub fn read_tabs(main: &str) -> Option<Tabs> {
    // kept by an earlier version of the strip: started again
    let v: serde_json::Value = prefs().get(&keys::worktree_tabs(main))?;
    if !v.get("closed").is_some_and(serde_json::Value::is_array) {
        return None;
    }
    serde_json::from_value(v).ok()
}

pub fn save_tabs(main: &str, tabs: &Tabs) {
    // the strip reads the pref on every view run, so no version counter is needed to rebuild it
    prefs().set(&keys::worktree_tabs(main), tabs);
}

/// After a PR checkout (D1-R58).
pub fn checked_out(main: &str, number: u64, path: &str) {
    let Some(tabs) = read_tabs(main) else { return };
    let order = tabs.order.into_iter().filter(|p| p != path).chain([path.to_string()]);
    save_tabs(
        main,
        &Tabs {
            order: order.collect(),
            closed: tabs.closed.into_iter().filter(|p| p != path).collect(),
            prs: tabs.prs.into_iter().filter(|&n| n != number).collect(),
            preview: tabs.preview.filter(|&n| n != number),
        },
    );
}

/// `ordered(trees, read_tabs(main).order or [])`.
pub fn in_tab_order<'a>(main: &str, trees: &'a [WorktreeStatus]) -> Vec<&'a WorktreeStatus> {
    ordered(trees, &read_tabs(main).map(|t| t.order).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> SessionSummary {
        SessionSummary {
            id: "s".into(),
            cwd: String::new(),
            title: String::new(),
            status: SessionStatus::Idle,
            waiting: false,
            updated_at: 0.0,
            claude: false,
            open: true,
            unread: true,
            failed: true,
        }
    }

    #[test]
    fn signals_loudest_first() {
        assert_eq!(signal(&session()).title, "Stopped or failed, not looked at yet");
        let starting = SessionSummary {
            status: SessionStatus::Starting,
            ..session()
        };
        assert_eq!(signal(&starting).class_token, "bg-accent animate-pulse");
        let seen = SessionSummary {
            unread: false,
            ..session()
        };
        assert_eq!((signal(&seen).glyph, signal(&seen).title), (Glyph::Dot, "Idle"));
    }

    #[test]
    fn made_by_check_out_needs_digits_at_the_end() {
        let t = |path: &str| Worktree {
            path: path.into(),
            branch: None,
            head: String::new(),
            main: false,
            sessions: vec![],
        };
        let prs = [PrSummary {
            number: 12,
            title: String::new(),
            author: String::new(),
            head_ref_name: "x".into(),
            base_ref_name: "main".into(),
            is_draft: false,
            updated_at: String::new(),
            review_decision: None,
            mine: false,
            requested: false,
            reviewed: None,
            stack: None,
        }];
        assert!(linked_pr(&t("/a/pr-12"), &prs).is_some());
        assert!(linked_pr(&t("/a/pr-012"), &prs).is_none());
        assert!(linked_pr(&t("/a/xpr-12"), &prs).is_none());
        assert!(linked_pr(&t("/a/pr-12/pr-"), &prs).is_none());
    }
}
