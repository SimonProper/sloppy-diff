//! owner: actions-framework — upstream keybindings.svelte.ts, past what Rune's `Chord` does (parsing, matching
//! and drawing a shortcut per platform): which keys fire while a field has the focus, and shortcut checks.

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{Chord, ChordMod};

use super::{Action, Layer};

/// A chord from a shortcut, or why it isn't one: empty, an empty token, or only modifiers.
pub fn validate(keys: &str) -> Result<Chord, String> {
    let trimmed = keys.trim();
    if trimmed.is_empty() {
        return Err("shortcut is empty".into());
    }
    let tokens: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    // the plus key is "plus" ("mod+plus")
    if tokens.iter().any(|t| t.is_empty()) {
        return Err(format!("shortcut \"{keys}\" has an empty token"));
    }
    trimmed.parse::<Chord>().map_err(|_| {
        let last = tokens.last().copied().unwrap_or_default().to_lowercase();
        let modifier = [
            "mod", "primary", "ctrl", "control", "alt", "option", "opt", "shift", "super", "cmd", "command", "meta",
        ];
        if modifier.contains(&last.as_str()) {
            format!("shortcut \"{keys}\" has no non-modifier key")
        } else {
            format!("shortcut \"{keys}\" doesn't parse")
        }
    })
}

/// The platform's own shortcuts in a text field (select all, copy, paste, cut, undo, redo): never an action's
/// there unless it says so.
fn native_in_input(chord: &Chord) -> bool {
    ["mod+a", "mod+c", "mod+v", "mod+x", "mod+z", "mod+shift+z", "mod+y"]
        .iter()
        .any(|k| k.parse::<Chord>().is_ok_and(|n| n == *chord))
}

/// Whether a chord fires while a field has the focus: as `allow` says, else not the native set, else only with a
/// modifier past Shift (a plain key types).
pub fn fires_in_input(chord: &Chord, allow: Option<bool>) -> bool {
    if let Some(allow) = allow {
        return allow;
    }
    if native_in_input(chord) {
        return false;
    }
    [ChordMod::Primary, ChordMod::Ctrl, ChordMod::Alt, ChordMod::Super]
        .into_iter()
        .any(|m| chord.has(m))
}

/// The focused key is a text field (`…#field`, 02 §4.4) or in a region that handles its own plain keys, as a
/// field does (upstream `data-own-keys`): the chat dock (`chat-dock/…`).
pub fn is_input(focused: &str) -> bool {
    focused.ends_with("#field") || focused.starts_with("chat-dock/")
}

thread_local! {
    static WARNED: RefCell<HashSet<(String, String, String)>> = RefCell::default();
}

/// Two unconditional actions with different ids on one key in one layer: the newest wins, which is likely a
/// mistake. The (old id, new id, key) of the first such clash.
pub(super) fn conflict(live: &[(&Action, Layer)], new: &Action, layer: Layer) -> Option<(String, String, String)> {
    if new.conditional() {
        return None;
    }
    new.chords().iter().find_map(|chord| {
        live.iter()
            .find(|(a, l)| *l == layer && a.id != new.id && !a.conditional() && a.chords().contains(chord))
            .map(|(old, _)| (old.id.clone(), new.id.clone(), chord.to_string()))
    })
}

/// [`conflict`], logged once per clash (views attach every pass).
pub(super) fn warn_on_conflict(live: &[(&Action, Layer)], new: &Action, layer: Layer) {
    let Some(clash) = conflict(live, new, layer) else {
        return;
    };
    if WARNED.with_borrow_mut(|w| w.insert(clash.clone())) {
        let (old, new, key) = clash;
        sloppy_core::log(
            "actions",
            &format!("key \"{key}\" bound by both \"{old}\" and \"{new}\" in one layer; the newest wins"),
        );
    }
}
