//! owner: P0 (frozen wiring; INT after W1) — 04 §2.7 `Headless`, §10 G8
//! Drives a view headlessly: `rune::Runtime` on a virtual clock, injected input, the element tree as JSON.
//!
//! A bare `Runtime` has no `AppHandle` (it lives on `rune::App`), so backend results reach it through
//! `Updates`, a cloneable `Send` sink with `AppHandle::update`'s shape that `frame()` drains (spikes/p0).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx};
use serde_json::{Value, json};

type Update<S> = Box<dyn FnOnce(&mut S, &mut Tx) + Send>;

/// Stands in for `AppHandle::update` in tests: queued here, applied on the next `Headless::frame`.
pub struct Updates<S>(Arc<Mutex<Vec<Update<S>>>>);

impl<S> Clone for Updates<S> {
    fn clone(&self) -> Self {
        Updates(self.0.clone())
    }
}

impl<S: 'static> Updates<S> {
    pub fn update(&self, f: impl FnOnce(&mut S, &mut Tx) + Send + 'static) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(f));
    }

    fn take(&self) -> Vec<Update<S>> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// One virtual frame.
const DT: f64 = 1.0 / 60.0;

pub struct Headless<S: 'static> {
    pub rt: Runtime<S>,
    updates: Updates<S>,
    pending: Box<dyn Fn() -> usize>,
}

impl<S: 'static> Headless<S> {
    /// Dark system appearance, scale 1; the first frame is built.
    pub fn new(state: S, view: fn(&S, &mut Cx<S>) -> El, size: (f32, f32)) -> Headless<S> {
        let mut h = Headless {
            rt: Runtime::new(state, view, size, Env::new(true, 1.0)),
            updates: Updates(Arc::default()),
            pending: Box::new(|| 0),
        };
        h.rt.frame(0.0);
        h
    }

    /// What `settle()` waits on besides queued updates: C-WP9 passes `Bridge::pending`.
    pub fn with_pending(mut self, pending: impl Fn() -> usize + 'static) -> Headless<S> {
        self.pending = Box::new(pending);
        self
    }

    pub fn state(&self) -> &S {
        &self.rt.state
    }

    pub fn state_mut(&mut self) -> &mut S {
        &mut self.rt.state
    }

    /// The sink backend work delivers into (see the module doc).
    pub fn updates(&self) -> Updates<S> {
        self.updates.clone()
    }

    /// Applies queued updates, then advances the virtual clock one frame.
    pub fn frame(&mut self) {
        for f in self.updates.take() {
            self.rt.update(f);
        }
        self.rt.frame(DT);
    }

    /// Frames (with real-time pauses, so backend tasks run) until nothing is queued or pending.
    /// Panics after 10 s.
    pub fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // pending first: producers queue before they stop counting, so a 0 here means
            // anything they sent is already visible in the queue read below (gap C-WP9).
            let idle = (self.pending)() == 0;
            let queued = !self.updates.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
            self.frame();
            if idle && !queued {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "settle: still {} pending after 10 s",
                (self.pending)()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A chord like `"cmd+f"`, `"shift+enter"`, `"escape"` or `"j"`; `cmd`/`mod` is ⌘ on macOS.
    pub fn key(&mut self, chord: &str) {
        self.rt.key(key_event(chord));
        self.frame();
    }

    /// Types each char as its own key, as `--script`'s `type` does.
    pub fn type_text(&mut self, s: &str) {
        for c in s.chars() {
            self.rt.key(KeyEvent {
                key: Key::Text(c.to_string()),
                mods: Mods::default(),
            });
        }
        self.frame();
    }

    /// Presses and releases the centre of the element keyed `key`.
    pub fn click(&mut self, key: &str) {
        let (x, y) = self
            .rt
            .find(key)
            .unwrap_or_else(|| panic!("click: no element keyed {key:?}"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frame();
    }

    /// A wheel of `dy` points over the element keyed `key` (positive moves content down).
    pub fn scroll(&mut self, key: &str, dy: f32) {
        let (x, y) = self
            .rt
            .find(key)
            .unwrap_or_else(|| panic!("scroll: no element keyed {key:?}"));
        self.rt.wheel(x, y, dy);
        self.frame();
    }

    /// `{viewport, elements: [{path, role, rect, key?, label?, text?, focusable, focused}]}`, the
    /// fields `--tree` writes for each element.
    pub fn tree(&self) -> Value {
        let elements: Vec<Value> = self
            .rt
            .elements()
            .into_iter()
            .map(|e| {
                let mut v = json!({
                    "path": e.path, "role": e.role, "rect": e.rect,
                    "focusable": e.focusable, "focused": e.focused,
                });
                for (k, s) in [("key", e.key), ("label", e.label), ("text", e.text)] {
                    if let Some(s) = s {
                        v[k] = s.into();
                    }
                }
                v
            })
            .collect();
        json!({ "viewport": [self.rt.viewport.0, self.rt.viewport.1], "elements": elements })
    }

    /// The first element whose text contains `text`.
    pub fn find_text(&self, text: &str) -> Option<Value> {
        self.find(|e| e["text"].as_str().is_some_and(|t| t.contains(text)))
    }

    /// The element keyed exactly `key`.
    pub fn find_key(&self, key: &str) -> Option<Value> {
        self.find(|e| e["key"] == key)
    }

    fn find(&self, pick: impl Fn(&Value) -> bool) -> Option<Value> {
        let tree = self.tree();
        tree["elements"].as_array()?.iter().find(|e| pick(e)).cloned()
    }
}

fn key_event(chord: &str) -> KeyEvent {
    let mut mods = Mods::default();
    let parts: Vec<&str> = chord.split('+').collect();
    let (name, held) = parts.split_last().expect("an empty chord");
    for m in held {
        match m.to_ascii_lowercase().as_str() {
            "cmd" | "mod" | "super" | "command" => {
                mods.cmd = true;
                if cfg!(target_os = "macos") {
                    mods.logo = true;
                } else {
                    mods.ctrl = true; // POST-V1: the primary modifier off macOS
                }
            }
            "shift" => mods.shift = true,
            "alt" | "option" | "opt" => mods.alt = true,
            "ctrl" | "control" => mods.ctrl = true,
            other => panic!("unknown modifier {other:?} in {chord:?}"),
        }
    }
    let key = match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Key::Enter,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "space" if mods.cmd => Key::Command(' '),
        "space" => Key::Text(" ".into()),
        _ => {
            let mut chars = name.chars();
            let c = chars
                .next()
                .filter(|_| chars.next().is_none())
                .unwrap_or_else(|| panic!("unknown key {name:?}"));
            if mods.cmd {
                Key::Command(c.to_ascii_lowercase())
            } else if mods.shift {
                Key::Text(c.to_uppercase().to_string())
            } else {
                Key::Text(c.to_string())
            }
        }
    };
    KeyEvent { key, mods }
}

#[cfg(test)]
mod tests {
    use rune::{col, el, text};

    use super::*;

    #[derive(Default)]
    struct S {
        clicks: u32,
        keys: Vec<String>,
        note: String,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        col()
            .key("root")
            .w_full()
            .h_full()
            .focusable(true)
            .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.keys.push(format!("{:?}", ev.key));
                true
            })
            .child(el().key("button").size(80.0, 30.0).on_press(|s: &mut S| s.clicks += 1))
            .child(text(format!("clicks {}", s.clicks)).key("count"))
            .child(text(s.note.clone()).key("note"))
    }

    #[test]
    fn injected_clicks_and_keys_reach_the_state() {
        let mut h = Headless::new(S::default(), view, (400.0, 300.0));
        h.click("button");
        h.click("button");
        assert_eq!(h.state().clicks, 2);
        assert_eq!(h.find_key("count").unwrap()["text"], "clicks 2");
        assert!(h.find_text("clicks 2").is_some());
        h.click("root");
        h.key("j");
        h.key("cmd+f");
        h.type_text("hi");
        assert_eq!(
            h.state().keys,
            ["Text(\"j\")", "Command('f')", "Text(\"h\")", "Text(\"i\")"]
        );
    }

    #[test]
    fn settle_applies_updates_from_other_threads() {
        let pending = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let seen = pending.clone();
        let mut h = Headless::new(S::default(), view, (400.0, 300.0))
            .with_pending(move || seen.load(std::sync::atomic::Ordering::SeqCst));
        let updates = h.updates();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            updates.update(|s: &mut S, _| s.note = "late".into());
            pending.store(0, std::sync::atomic::Ordering::SeqCst);
        });
        h.settle();
        assert_eq!(h.state().note, "late");
        assert_eq!(h.find_key("note").unwrap()["text"], "late");
    }

    #[test]
    fn chords() {
        let ev = key_event("shift+enter");
        assert_eq!((ev.key.clone(), ev.mods.shift), (Key::Enter, true));
        assert_eq!(key_event("cmd+K").key, Key::Command('k'));
        assert_eq!(key_event("escape").key, Key::Escape);
    }
}
