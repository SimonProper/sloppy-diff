//! owner: C-WP6 — 02 §6 C-R13, C-R14, §8.3; 20 N4
//! Every old cookie and localStorage key, in one JSON object at `prefs_path()`.
//! No migration (C-R14): a missing file starts empty.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::log;

const FLUSH_DELAY: Duration = Duration::from_millis(500);

/// Thread-safe; writes land in memory at once and are flushed (coalesced, ≤ every 500 ms) in the background.
pub struct Prefs {
    inner: Arc<Inner>,
}

struct Inner {
    path: PathBuf,
    state: Mutex<State>,
    /// Serialises disk writes, so an older snapshot never lands over a newer one.
    io: Mutex<()>,
}

struct State {
    values: Map<String, Value>,
    /// Changes not yet on disk.
    dirty: bool,
    /// A background flush is pending.
    scheduled: bool,
}

/// The global store, loaded from `prefs_path()` on first use.
pub fn prefs() -> &'static Prefs {
    static PREFS: OnceLock<Prefs> = OnceLock::new();
    PREFS.get_or_init(|| Prefs::open(crate::paths::prefs_path()))
}

impl Prefs {
    /// Reads `path` once; a missing file starts empty, a corrupt one is renamed to `prefs.json.corrupt`.
    pub fn open(path: PathBuf) -> Prefs {
        let values = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(Value::Object(map)) => map,
                Ok(_) => corrupt(&path, "not a JSON object"),
                Err(e) => corrupt(&path, &e.to_string()),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
            Err(e) => corrupt(&path, &e.to_string()),
        };
        let state = State {
            values,
            dirty: false,
            scheduled: false,
        };
        Prefs {
            inner: Arc::new(Inner {
                path,
                state: Mutex::new(state),
                io: Mutex::new(()),
            }),
        }
    }
    /// None when missing or when the value doesn't deserialize as `T`.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let value = self.inner.state().values.get(key)?.clone();
        serde_json::from_value(value).ok()
    }
    pub fn get_or<T: DeserializeOwned>(&self, key: &str, default: T) -> T {
        self.get(key).unwrap_or(default)
    }
    pub fn get_str(&self, key: &str) -> Option<String> {
        self.get(key)
    }
    pub fn set<T: Serialize + ?Sized>(&self, key: &str, value: &T) {
        match serde_json::to_value(value) {
            Ok(value) => {
                self.inner.state().values.insert(key.to_owned(), value);
                self.changed();
            }
            // Writes never fail (C-R13); a value JSON can't hold is dropped.
            Err(e) => log("prefs", &format!("{key} not stored: {e}")),
        }
    }
    pub fn set_str(&self, key: &str, value: &str) {
        self.set(key, value);
    }
    /// The old `writeText(key, null)`.
    pub fn remove(&self, key: &str) {
        if self.inner.state().values.remove(key).is_some() {
            self.changed();
        }
    }
    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        let state = self.inner.state();
        state.values.keys().filter(|k| k.starts_with(prefix)).cloned().collect()
    }
    /// Synchronous write of pending changes (on quit).
    pub fn flush(&self) {
        self.inner.flush();
    }

    /// Marks the store dirty and starts one delayed flush unless one is already pending.
    fn changed(&self) {
        let mut state = self.inner.state();
        state.dirty = true;
        if std::mem::replace(&mut state.scheduled, true) {
            return;
        }
        drop(state);
        let inner = Arc::clone(&self.inner);
        // ponytail: a short-lived thread per 500 ms window, not a resident one; fine at UI write rates
        std::thread::spawn(move || {
            std::thread::sleep(FLUSH_DELAY);
            inner.state().scheduled = false;
            inner.flush();
        });
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes sorted, tab-indented JSON to `<path>.tmp` and renames it over `path`.
    /// A failure is logged and the store stays dirty, so the next change (or `flush`) retries.
    fn flush(&self) {
        let _io = self.io.lock().unwrap_or_else(|e| e.into_inner());
        let text = {
            let mut state = self.state();
            if !state.dirty {
                return;
            }
            state.dirty = false;
            let sorted: BTreeMap<&String, &Value> = state.values.iter().collect();
            crate::json::to_json_tabs(&sorted).expect("JSON values serialize")
        };
        let mut temp = self.path.clone().into_os_string();
        temp.push(".tmp");
        let written = (|| {
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&temp, text)?;
            std::fs::rename(&temp, &self.path)
        })();
        if let Err(e) = written {
            log("prefs", &format!("write {} failed: {e}", self.path.display()));
            self.state().dirty = true;
        }
    }
}

/// Moves an unreadable prefs file aside as `<name>.corrupt`; the store starts empty.
fn corrupt(path: &Path, why: &str) -> Map<String, Value> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(".corrupt");
    log(
        "prefs",
        &format!(
            "{} is unreadable ({why}); moved to {}",
            path.display(),
            aside.to_string_lossy()
        ),
    );
    if let Err(e) = std::fs::rename(path, &aside) {
        log("prefs", &format!("rename to .corrupt failed: {e}"));
    }
    Map::new()
}

/// The old cookie and localStorage names, unchanged (02 §8.3).
pub mod keys {
    pub const CHANGES: &str = "changes";
    pub const LAYOUT: &str = "layout";
    pub const WIDTH: &str = "width";
    pub const WRAP: &str = "wrap";
    pub const PRS: &str = "prs";
    pub const AI_PROVIDER: &str = "ai-provider";
    pub const VIM: &str = "vim";
    pub const THEME: &str = "sloppy-code:theme";
    pub const THEME_LIGHT: &str = "sloppy-code:theme-light";
    pub const THEME_DARK: &str = "sloppy-code:theme-dark";
    pub const THEMES: &str = "sloppy-code:themes";
    pub const THEME_CSS_PREFIX: &str = "sloppy-code:theme-css:";
    pub const THEME_RULES_PREFIX: &str = "sloppy-code:theme-rules:";
    pub const CHAT_MODEL: &str = "sloppy-code:chat-model";
    pub const CHAT_EFFORT: &str = "sloppy-code:chat-effort";
    pub const CHAT_TRAIL: &str = "sloppy-code:chat-trail";
    pub const COMPOSE_INTENT: &str = "sloppy-code:compose-intent";
    pub const FILE_FOLDS: &str = "file-folds";
    pub const FILE_LIST_VIEW: &str = "file-list-view";
    pub const SIDEBAR_DOCKED: &str = "sidebar-docked";
    pub const SIDEBAR_FOLDED: &str = "sidebar-folded";
    pub const SIDEBAR_WIDTH: &str = "sidebar-width";
    pub const PR_SIDEBAR_WIDTH: &str = "pr-sidebar-width";
    pub const AGENTS_SIDEBAR_WIDTH: &str = "agents-sidebar-width";
    pub const CHAT_PANEL_WIDTH: &str = "chat-panel-width";
    pub const AGENTS_TERMINAL_WIDTH: &str = "agents-terminal-width";
    pub const SIDEBAR_COMMITS_HEIGHT: &str = "sidebar-commits-height";
    pub const AGENTS_LAST_SESSION: &str = "agents-last-session";
    pub const AGENTS_TERMINAL: &str = "agents-terminal";
    /// where the app was, as an href, for the next open
    pub const LAST_LOCATION: &str = "last-location";

    pub fn theme_css(id: &str) -> String {
        format!("{THEME_CSS_PREFIX}{id}")
    }
    pub fn theme_rules(id: &str) -> String {
        format!("{THEME_RULES_PREFIX}{id}")
    }
    pub fn chat_seen(repo: &str, scope: &str) -> String {
        format!("sloppy-code:chat-seen:{repo}:{scope}")
    }
    pub fn chat_typed(repo: &str, scope: &str) -> String {
        format!("sloppy-code:chat-typed:{repo}:{scope}")
    }
    /// `{repo}:{start}..{stop}:{created_at}`
    pub fn reviewed(guide_key: &str) -> String {
        format!("sloppy-code:reviewed:{guide_key}")
    }
    pub fn step_files(guide_key: &str) -> String {
        format!("sloppy-code:step-files:{guide_key}")
    }
    pub fn reply(k: &str) -> String {
        format!("sloppy-code:reply:{k}")
    }
    pub fn reply_failed(k: &str) -> String {
        format!("sloppy-code:reply-failed:{k}")
    }
    pub fn worktree_tabs(main: &str) -> String {
        format!("worktree-tabs:{main}")
    }
    pub fn worktree_tabs_last(main: &str) -> String {
        format!("worktree-tabs-last:{main}")
    }
}
