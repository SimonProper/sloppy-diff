//! owner: D2-WP2 — 20 §6.7 R7–R22: ThemeStore (mode, picks, custom CRUD, tweaks, rules, preview, broadcast)
//! The state is one `Arc<RwLock<Shared>>` per `Prefs` (D2-R20): every window's `ThemeStore` over the same
//! Prefs shares it, and a mutation from any window bumps the shared version and wakes the others.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sloppy_core::prefs::{Prefs, keys};
use sloppy_core::types::chats::new_thread_id;
pub use sloppy_core::types::theme::{CustomTheme, ThemeMode};

use super::editor::ThemeEditorState;
use super::theme::{self, Theme, built_in, built_ins, copied, theme_def, theme_vars};
use super::toggle::ToggleState;

/// A side of the theme list. Not the shared chat `Side`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeSide {
    Light,
    Dark,
}

impl ThemeSide {
    /// `"light"` / `"dark"`: the side's default theme id.
    pub fn name(self) -> &'static str {
        match self {
            ThemeSide::Light => "light",
            ThemeSide::Dark => "dark",
        }
    }
    fn pick_key(self) -> &'static str {
        match self {
            ThemeSide::Light => keys::THEME_LIGHT,
            ThemeSide::Dark => keys::THEME_DARK,
        }
    }
}

/// themes.ts joinVars: drops None and whitespace-only parts, joins the rest with `"; "` (D2-R16).
pub fn join_vars(parts: &[Option<&str>]) -> String {
    parts
        .iter()
        .flatten()
        .filter(|p| !p.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("; ")
}

type Watcher = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Shared {
    /// None: a store of its own, its keys kept in `own`
    prefs: Option<&'static Prefs>,
    own: BTreeMap<String, Value>,
    mode: ThemeMode,
    /// [light, dark]
    picked: [Option<String>; 2],
    custom: Vec<CustomTheme>,
    preview: Option<String>,
    version: u64,
    watchers: Vec<Watcher>,
}

impl Shared {
    fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        match self.prefs {
            Some(p) => p.get(key),
            None => serde_json::from_value(self.own.get(key)?.clone()).ok(),
        }
    }
    /// `None` removes the key (the old `writeText(key, null)`).
    fn put<T: Serialize + ?Sized>(&mut self, key: &str, value: Option<&T>) {
        match (self.prefs, value) {
            (Some(p), Some(v)) => p.set(key, v),
            (Some(p), None) => p.remove(key),
            (None, Some(v)) => {
                self.own
                    .insert(key.into(), serde_json::to_value(v).unwrap_or(Value::Null));
            }
            (None, None) => {
                self.own.remove(key);
            }
        }
    }

    /// D2-R7
    fn load(&mut self) {
        self.mode = match self.get::<String>(keys::THEME).as_deref() {
            None => ThemeMode::System,
            Some("dark") => ThemeMode::Dark,
            // "light", and anything else app.html drew as light
            Some(_) => ThemeMode::Light,
        };
        self.picked = [ThemeSide::Light, ThemeSide::Dark].map(|s| self.get(s.pick_key()));
        self.custom = self.get(keys::THEMES).unwrap_or_default();
    }

    fn all(&self) -> Vec<CustomTheme> {
        let built = built_ins().iter().map(|b| CustomTheme {
            id: b.id.into(),
            label: b.label.into(),
            from: b.id.into(),
            vars: None,
        });
        built.chain(self.custom.iter().cloned()).collect()
    }
    fn find(&self, id: &str) -> Option<CustomTheme> {
        match built_ins().iter().find(|b| b.id == id) {
            Some(b) => Some(CustomTheme {
                id: b.id.into(),
                label: b.label.into(),
                from: b.id.into(),
                vars: None,
            }),
            None => self.custom.iter().find(|t| t.id == id).cloned(),
        }
    }
    fn side_of(&self, id: &str) -> ThemeSide {
        let from = self.find(id).map(|t| t.from);
        if built_in(from.as_deref().unwrap_or("light")).dark {
            ThemeSide::Dark
        } else {
            ThemeSide::Light
        }
    }
    fn is_dark(&self, system_dark: bool) -> bool {
        match self.mode {
            ThemeMode::System => system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }
    fn picked_for(&self, side: ThemeSide) -> String {
        match &self.picked[side as usize] {
            Some(p) if self.find(p).is_some() && self.side_of(p) == side => p.clone(),
            _ => side.name().into(),
        }
    }
    fn shown(&self, system_dark: bool) -> String {
        self.picked_for(if self.is_dark(system_dark) {
            ThemeSide::Dark
        } else {
            ThemeSide::Light
        })
    }
    fn tweaks(&self, id: &str) -> Option<String> {
        self.get(&keys::theme_css(id))
    }
    fn rules(&self, id: &str) -> Option<String> {
        self.get(&keys::theme_rules(id))
    }
    fn write_custom(&mut self) {
        let custom = std::mem::take(&mut self.custom);
        self.put(keys::THEMES, Some(&custom));
        self.custom = custom;
    }
    /// The watchers to wake once the lock is dropped.
    fn bump(&mut self) -> Vec<Watcher> {
        self.version += 1;
        self.watchers.clone()
    }
    fn set_mode(&mut self, mode: ThemeMode) -> Vec<Watcher> {
        self.mode = mode;
        let value = match mode {
            ThemeMode::System => None,
            ThemeMode::Light => Some("light"),
            ThemeMode::Dark => Some("dark"),
        };
        self.put(keys::THEME, value);
        self.bump()
    }
}

fn wake(watchers: Vec<Watcher>) {
    for w in watchers {
        w();
    }
}

/// `AppState.theme`.
#[derive(Default)]
pub struct ThemeStore {
    shared: Arc<RwLock<Shared>>,
    /// (version, system_dark) → the resolved theme, per window
    cache: RefCell<Option<(u64, bool, Rc<Theme>)>>,
    /// the /theme page's own state (D2-WP5)
    pub editor: ThemeEditorState,
    /// the ThemeToggle's popovers (D2-WP4)
    pub toggle: ToggleState,
}

impl ThemeStore {
    /// A store of its own over a snapshot of `prefs`: changes stay in memory. The app's persistent,
    /// shared store is `with_prefs(prefs())` (GAP(D2-WP2-1): `&Prefs` can't be kept past the call).
    pub fn load(prefs: &Prefs) -> Self {
        let mut own = BTreeMap::new();
        let names = [keys::THEME, keys::THEME_LIGHT, keys::THEME_DARK, keys::THEMES].map(String::from);
        let dynamic = [keys::THEME_CSS_PREFIX, keys::THEME_RULES_PREFIX].map(|p| prefs.keys_with_prefix(p));
        for key in names.into_iter().chain(dynamic.into_iter().flatten()) {
            if let Some(v) = prefs.get::<Value>(&key) {
                own.insert(key, v);
            }
        }
        let mut shared = Shared {
            own,
            ..Shared::default()
        };
        shared.load();
        Self::over(Arc::new(RwLock::new(shared)))
    }

    /// The process's store over `prefs` (D2-R20): every call with the same Prefs shares one state,
    /// loaded from it on the first call and written through to it.
    pub fn with_prefs(prefs: &'static Prefs) -> Self {
        // ponytail: a linear scan; there is one Prefs in the app (a few more in tests)
        static STORES: Mutex<Vec<(usize, Arc<RwLock<Shared>>)>> = Mutex::new(Vec::new());
        let addr = prefs as *const Prefs as usize;
        let mut stores = STORES.lock().unwrap_or_else(|e| e.into_inner());
        let shared = match stores.iter().find(|(a, _)| *a == addr) {
            Some((_, s)) => s.clone(),
            None => {
                let mut shared = Shared {
                    prefs: Some(prefs),
                    ..Shared::default()
                };
                shared.load();
                let shared = Arc::new(RwLock::new(shared));
                stores.push((addr, shared.clone()));
                shared
            }
        };
        Self::over(shared)
    }

    fn over(shared: Arc<RwLock<Shared>>) -> Self {
        ThemeStore {
            shared,
            cache: RefCell::default(),
            editor: ThemeEditorState::default(),
            toggle: ToggleState::default(),
        }
    }
    fn r(&self) -> RwLockReadGuard<'_, Shared> {
        self.shared.read().unwrap_or_else(|e| e.into_inner())
    }
    fn w(&self) -> RwLockWriteGuard<'_, Shared> {
        self.shared.write().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `f` after every change from any window sharing this store (D2-R20). The app passes
    /// `move || handle.update(|_, tx| tx.instant())` for each window, so each re-runs its view at once.
    pub fn on_change(&self, f: impl Fn() + Send + Sync + 'static) {
        self.w().watchers.push(Arc::new(f));
    }

    pub fn mode(&self) -> ThemeMode {
        self.r().mode
    }
    pub fn is_dark(&self, system_dark: bool) -> bool {
        self.r().is_dark(system_dark)
    }
    /// id on screen
    pub fn shown(&self, system_dark: bool) -> String {
        self.r().shown(system_dark)
    }
    /// built-ins (as {id,label,from:id}) then custom
    pub fn all(&self) -> Vec<CustomTheme> {
        self.r().all()
    }
    pub fn sides(&self) -> [(ThemeSide, &'static str, Vec<CustomTheme>); 2] {
        let sh = self.r();
        let all = sh.all();
        [(ThemeSide::Light, "Light"), (ThemeSide::Dark, "Dark")].map(|(side, label)| {
            (
                side,
                label,
                all.iter().filter(|t| sh.side_of(&t.id) == side).cloned().collect(),
            )
        })
    }
    pub fn find(&self, id: &str) -> Option<CustomTheme> {
        self.r().find(id)
    }
    pub fn side_of(&self, id: &str) -> ThemeSide {
        self.r().side_of(id)
    }
    pub fn is_built_in(&self, id: &str) -> bool {
        built_ins().iter().any(|b| b.id == id)
    }
    pub fn picked_for(&self, side: ThemeSide) -> String {
        self.r().picked_for(side)
    }

    /// D2-R13
    pub fn set_mode(&mut self, mode: ThemeMode) {
        let woken = self.w().set_mode(mode);
        wake(woken);
    }

    /// D2-R14: a theme only shows on its own side, so picking a dark one in the light switches over.
    pub fn pick(&mut self, id: &str, system_dark: bool) {
        let woken = {
            let mut sh = self.w();
            let side = sh.side_of(id);
            sh.picked[side as usize] = Some(id.into());
            sh.put(side.pick_key(), (id != side.name()).then_some(id));
            if (side == ThemeSide::Dark) == sh.is_dark(system_dark) {
                sh.bump()
            } else {
                sh.set_mode(if side == ThemeSide::Dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                })
            }
        };
        wake(woken);
    }

    /// D2-R15: a frozen copy of `of` (its own values, its tweaks, its rules); returns the new id.
    /// `system_dark` is unused: a copy of light/dark freezes what the editor draws for `of`.
    pub fn create(&mut self, of: &str, _system_dark: bool) -> String {
        let woken = {
            let mut sh = self.w();
            let source = sh.find(of).unwrap_or_else(|| sh.all().swap_remove(0));
            let tweaks = sh.tweaks(&source.id);
            let own = match (theme_def(&source.id), &source.vars) {
                (Some(def), _) => theme_vars(def),
                (None, Some(vars)) => vars.clone(),
                (None, None) => {
                    let shown = theme::cascade(&source.from, None, tweaks.as_deref());
                    let parts: Vec<String> = copied()
                        .iter()
                        .map(|n| format!("{n}: {}", shown.computed_text(n).unwrap_or_default().trim()))
                        .collect();
                    join_vars(&parts.iter().map(|p| Some(p.as_str())).collect::<Vec<_>>())
                }
            };
            let id = format!("custom-{}", &new_thread_id()[..8]);
            let vars = join_vars(&[Some(&own), tweaks.as_deref()]);
            sh.custom.push(CustomTheme {
                id: id.clone(),
                label: format!("{} copy", source.label),
                from: source.from,
                vars: Some(vars),
            });
            sh.write_custom();
            let rules = sh.rules(&source.id);
            sh.put(&keys::theme_rules(&id), rules.as_deref());
            (id, sh.bump())
        };
        wake(woken.1);
        woken.0
    }

    /// D2-R17: custom themes only; the label may be empty. No re-resolution, but windows redraw.
    pub fn rename(&mut self, id: &str, label: &str) {
        let woken = {
            let mut sh = self.w();
            let Some(t) = sh.custom.iter_mut().find(|t| t.id == id) else {
                return;
            };
            t.label = label.into();
            sh.write_custom();
            sh.watchers.clone()
        };
        wake(woken);
    }

    /// D2-R18
    pub fn remove(&mut self, id: &str) {
        let woken = {
            let mut sh = self.w();
            sh.custom.retain(|t| t.id != id);
            sh.write_custom();
            sh.put::<str>(&keys::theme_css(id), None);
            sh.put::<str>(&keys::theme_rules(id), None);
            for side in [ThemeSide::Light, ThemeSide::Dark] {
                if sh.picked[side as usize].as_deref() == Some(id) {
                    sh.picked[side as usize] = None;
                    sh.put::<str>(side.pick_key(), None);
                }
            }
            sh.bump()
        };
        wake(woken);
    }

    pub fn tweaks(&self, id: &str) -> Option<String> {
        self.r().tweaks(id)
    }
    pub fn set_tweaks(&mut self, id: &str, css: Option<String>) {
        let woken = {
            let mut sh = self.w();
            sh.put(&keys::theme_css(id), css.as_deref());
            sh.bump()
        };
        wake(woken);
    }
    pub fn rules(&self, id: &str) -> Option<String> {
        self.r().rules(id)
    }
    pub fn set_rules(&mut self, id: &str, css: Option<String>) {
        let woken = {
            let mut sh = self.w();
            sh.put(&keys::theme_rules(id), css.as_deref());
            sh.bump()
        };
        wake(woken);
    }

    /// D2-R22: the /theme editor's on-screen theme, drawn everywhere whatever the mode, pick or OS.
    pub fn set_preview(&mut self, id: Option<String>) {
        let woken = {
            let mut sh = self.w();
            sh.preview = id;
            sh.bump()
        };
        wake(woken);
    }

    /// D2-R19: preview ?? shown, with its frozen vars, tweaks and rules; cached on (version, system_dark).
    pub fn resolve(&self, system_dark: bool) -> Rc<Theme> {
        let sh = self.r();
        if let Some((v, d, t)) = &*self.cache.borrow()
            && (*v, *d) == (sh.version, system_dark)
        {
            return t.clone();
        }
        let id = sh.preview.clone().unwrap_or_else(|| sh.shown(system_dark));
        let found = sh.find(&id);
        let from = found.as_ref().map_or("light", |t| t.from.as_str());
        let vars = found.as_ref().and_then(|t| t.vars.as_deref());
        let theme = Rc::new(theme::resolve(
            &id,
            from,
            vars,
            sh.tweaks(&id).as_deref(),
            sh.rules(&id).as_deref(),
        ));
        *self.cache.borrow_mut() = Some((sh.version, system_dark, theme.clone()));
        theme
    }

    /// bumped on every change
    pub fn version(&self) -> u64 {
        self.r().version
    }
}
