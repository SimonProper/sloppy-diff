//! owner: D3b-WP1 — 31 §5, R3: Folds (file-folds pref)

use std::sync::OnceLock;

use sloppy_core::prefs::{Prefs, keys, prefs};

const LIMIT: usize = 1000;

/// The `file-folds` pref store (R3): files opened or closed by hand, by scope and path, oldest first.
/// Only choices that differ from how the file starts are kept. Loaded on first use (one per window,
/// as the old app had one per renderer).
#[derive(Default)]
pub struct Folds {
    /// None = the app's `prefs()`
    prefs: Option<&'static Prefs>,
    folds: OnceLock<Vec<(String, bool)>>,
}

fn id(scope: &str, path: &str) -> String {
    format!("{scope}\n{path}")
}

impl Folds {
    /// A store over another `Prefs` (tests).
    pub fn with_prefs(prefs: &'static Prefs) -> Self {
        Self {
            prefs: Some(prefs),
            folds: OnceLock::new(),
        }
    }

    fn prefs(&self) -> &'static Prefs {
        self.prefs.unwrap_or_else(prefs)
    }

    fn load(&self) -> &Vec<(String, bool)> {
        self.folds
            .get_or_init(|| self.prefs().get(keys::FILE_FOLDS).unwrap_or_default())
    }

    /// Whether the reader left the file open, None when they never toggled it.
    pub fn stored_open(&self, scope: &str, path: &str) -> Option<bool> {
        let key = id(scope, path);
        // last wins, as `new Map(pairs)` does with a repeated key
        self.load().iter().rev().find(|(k, _)| *k == key).map(|&(_, open)| open)
    }

    pub fn store_open(&mut self, scope: &str, path: &str, open: bool, starts_open: bool) {
        let prefs = self.prefs();
        self.load();
        let all = self.folds.get_mut().expect("loaded");
        let key = id(scope, path);
        // re-added so it's the newest
        all.retain(|(k, _)| *k != key);
        if open != starts_open {
            all.push((key, open));
        }
        if all.len() > LIMIT {
            all.drain(..all.len() - LIMIT);
        }
        prefs.set(keys::FILE_FOLDS, all);
    }
}
