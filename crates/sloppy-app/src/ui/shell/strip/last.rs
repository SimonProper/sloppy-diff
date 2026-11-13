//! owner: D1-WP5 — D1-R97: where each tab was last, and the tabs a page opens or keeps

use super::*;

/// D1-R96: remembers where you are in the tab on screen and opens it, once per href. The view
/// runs it, as the old `$effect` did; true when it saved new tabs.
pub(super) fn remember(s: &AppState, v: &Strip) -> bool {
    let href = s.shell.location().to_href();
    let key = pref_keys::worktree_tabs_last(v.main);
    let mut last: BTreeMap<String, String> = prefs().get(&key).unwrap_or_default();
    if last.get(&v.here) != Some(&href) {
        last.insert(v.here.clone(), href.clone());
        prefs().set(&key, &last);
    }
    // once per page: a tab closed while on it isn't opened again before moving on
    let (Some(tabs), Some(_), Some(_)) = (&v.tabs, v.trees, v.prs) else {
        return false;
    };
    let mut opened = s.shell.strip.opened_for.borrow_mut();
    if *opened == href {
        return false;
    }
    *opened = href;
    let next = match number_of(&v.here) {
        Some(n) if !tabs.prs.contains(&n) && tabs.preview != Some(n) => Tabs {
            preview: Some(n),
            ..tabs.clone()
        },
        _ if tabs.closed.contains(&v.here) => Tabs {
            closed: tabs.closed.iter().filter(|p| **p != v.here).cloned().collect(),
            ..tabs.clone()
        },
        _ if v.saved.is_none() => tabs.clone(),
        _ => return false,
    };
    save_tabs(v.main, &next);
    true
}

impl Strip<'_> {
    /// Whether a saved last place belongs to tab `key`: the list or PR `#n` on the diff route of this repo; a worktree's
    /// agents or diff, a PR there only when it's checked out in that worktree. One saved by an older build under the
    /// wrong tab (a70fc2a) is passed over.
    pub(super) fn owns(&self, key: &str, to: &Location) -> bool {
        let pr = match key {
            "prs" => Some(""),
            _ => key.strip_prefix('#'),
        };
        match (pr, to.route) {
            (Some(n), Route::Diff) => to.get("repo") == Some(self.main) && to.get("pr") == Some(n),
            (None, Route::Agents) => to.get("cwd") == Some(key),
            (None, Route::Diff) => {
                to.get("repo") == Some(key)
                    && to.get("pr").is_none_or(|n| {
                        let checkout = n.parse().ok().and_then(|n| worktree_of_pr(n, self.trees?, self.list()));
                        checkout.is_some_and(|t| t.tree.path == key)
                    })
            }
            _ => false,
        }
    }
}
