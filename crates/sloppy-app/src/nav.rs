//! owner: C-WP8 — 02 §5, C-R10–R12: Route, Location (URLSearchParams semantics), DiffRequest, PageLoadEvent

use sloppy_core::prefs::{Prefs, keys};
use sloppy_core::types::{ChangeMode, DiffMode, DiffPayload, Inputs, PageData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Route {
    /// "/"
    #[default]
    Diff,
    /// "/agents"
    Agents,
    /// "/theme"
    Theme,
}

/// Replaces `page.url`; params behave exactly like `URLSearchParams`. No history.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Location {
    pub route: Route,
    params: Vec<(String, String)>,
}

impl Location {
    /// `route` with no params.
    pub fn new(route: Route) -> Location {
        Location {
            route,
            params: Vec::new(),
        }
    }
    /// First value; Some("") when present but empty.
    pub fn get(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }
    /// `get().unwrap_or("")` (TS `param`).
    pub fn param(&self, k: &str) -> &str {
        self.get(k).unwrap_or("")
    }
    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    /// Replaces the first in place, removes the rest; else appends.
    pub fn set(&mut self, k: &str, v: &str) {
        let Some(i) = self.params.iter().position(|(key, _)| key == k) else {
            self.params.push((k.to_string(), v.to_string()));
            return;
        };
        self.params[i].1 = v.to_string();
        let rest = self.params.split_off(i + 1);
        self.params.extend(rest.into_iter().filter(|(key, _)| key != k));
    }
    /// Removes all.
    pub fn delete(&mut self, k: &str) {
        self.params.retain(|(key, _)| key != k);
    }
    /// "/?a=1&b=2", "/agents?…", "/theme"; "/" when no params.
    pub fn to_href(&self) -> String {
        let path = match self.route {
            Route::Diff => "/",
            Route::Agents => "/agents",
            Route::Theme => "/theme",
        };
        if self.params.is_empty() {
            return path.to_string();
        }
        // application/x-www-form-urlencoded, exactly as URLSearchParams writes it (02 §5 "Encoding")
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&self.params)
            .finish();
        format!("{path}?{query}")
    }
    /// Inverse of `to_href`; an unknown path is None.
    pub fn parse_href(href: &str) -> Option<Location> {
        let (path, query) = href.split_once('?').unwrap_or((href, ""));
        let route = match path {
            "/" => Route::Diff,
            "/agents" => Route::Agents,
            "/theme" => Route::Theme,
            _ => return None,
        };
        Some(Location {
            route,
            params: form_urlencoded::parse(query.as_bytes()).into_owned().collect(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct DiffRequest {
    pub repo: String,
    pub inputs: Inputs,
    pub mode: DiffMode,
    pub change_mode: ChangeMode,
    pub force: bool,
}

impl DiffRequest {
    /// `force` is the caller's (02 §4.3): true only for a window's first load and View ▸ Reload.
    /// Every in-app navigation passes false, a repo pick included (I16).
    pub fn from_location(loc: &Location, prefs: &Prefs, force: bool) -> DiffRequest {
        let p = |k: &str| loc.param(k).to_string();
        let inputs = Inputs {
            from: p("from"),
            to: p("to"),
            branch: p("branch"),
            commits: p("commits"),
            commit: p("commit"),
            on: p("on"),
            pr: p("pr"),
        };
        // JS `||` throughout: an empty param, env var or pref falls through to the next
        let repo = Some(p("repo"))
            .filter(|r| !r.is_empty())
            .or_else(|| sloppy_core::env::var("REPO"))
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let mode = if loc.has("pr") {
            DiffMode::Pr
        } else if !inputs.branch.is_empty() {
            DiffMode::Branch
        } else if !inputs.commit.is_empty() {
            DiffMode::Commit
        } else if !inputs.to.is_empty() {
            DiffMode::Range
        } else {
            DiffMode::Worktree
        };
        let requested = Some(p("changes"))
            .filter(|c| !c.is_empty())
            .or_else(|| prefs.get_str(keys::CHANGES).filter(|c| !c.is_empty()));
        let change_mode = match requested.as_deref() {
            Some("lines") => ChangeMode::Lines,
            _ => ChangeMode::Tokens,
        };
        DiffRequest {
            repo,
            inputs,
            mode,
            change_mode,
            force,
        }
    }
}

/// Ignores `force`.
impl PartialEq for DiffRequest {
    fn eq(&self, other: &Self) -> bool {
        self.repo == other.repo
            && self.inputs == other.inputs
            && self.mode == other.mode
            && self.change_mode == other.change_mode
    }
}

/// C-R10: at most one Redirect, or else Page, Diff, then at most one Fresh.
#[derive(Debug, Clone)]
pub enum PageLoadEvent {
    /// only ever the first and only event: replace the location and load that instead
    Redirect(Location),
    Page(PageData),
    Diff(DiffPayload),
    /// second pass: the PR / PR list as GitHub has it now, only when it differs (C-R11)
    Fresh(DiffPayload),
}
