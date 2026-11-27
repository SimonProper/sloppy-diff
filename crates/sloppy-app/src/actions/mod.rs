//! owner: actions-framework — upstream 4413cdb + 2bd1db7 ($lib/actions): actions, layers and keybindings.
//! An action is something the user can do: a name, when it can run, what it does, the keys bound to it. A view
//! attaches the actions of what it shows to the window's registry ([`Actions`], in `AppState`) while it builds,
//! so a key works while its control is on screen and not after: the registry is the last view pass's. Layers
//! stack (the page, then each dialog over it); a key goes to the newest action bound to it in the top layer (or
//! a global one), and a dialog's layer turns the page's shortcuts off. Keys are Rune's [`Chord`]s.

pub mod events;
pub mod keys;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{Chord, KeyEvent, Tx};

use self::events::{Event, Kind, SkipReason, Source, emit, trace_id};
use crate::AppState;
use crate::ui::visual::icons::Icon;

pub type Run = Rc<dyn Fn(&mut AppState, &mut Tx)>;
pub type When = Rc<dyn Fn(&AppState) -> bool>;

/// Where an action is attached: the page (root), a layer opened over it, or every layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Root,
    Open(u32),
    Global,
}

/// What the user can do, named, bound to keys. Build it in the view, from the state it reads.
#[derive(Clone)]
pub struct Action {
    pub id: String,
    /// a bound argument's key (upstream `with(arg)`): one entry per (id, arg) in a list
    pub arg: Option<String>,
    pub label: String,
    pub description: Option<String>,
    pub icon: Option<Icon>,
    /// running already: its control spins and its keys are skipped
    pub busy: bool,
    pub allow_in_inputs: Option<bool>,
    chords: Vec<Chord>,
    /// keys pressed one after another ("g g", "g t"), as vim's
    sequences: Vec<Vec<Chord>>,
    when: Option<When>,
    run: Run,
}

impl Action {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        run: impl Fn(&mut AppState, &mut Tx) + 'static,
    ) -> Self {
        Action {
            id: id.into(),
            arg: None,
            label: label.into(),
            description: None,
            icon: None,
            busy: false,
            allow_in_inputs: None,
            chords: Vec::new(),
            sequences: Vec::new(),
            when: None,
            run: Rc::new(run),
        }
    }

    /// Its shortcuts, Rune chords ("mod+k", "[", "escape"), or a sequence of them pressed one after another
    /// ("g g", "g shift+t"). One that doesn't parse is left out, with a warning.
    pub fn keys(mut self, keys: &[&str]) -> Self {
        for k in keys.iter().filter(|k| !k.is_empty()) {
            let parsed: Result<Vec<Chord>, String> = k.split_whitespace().map(keys::validate).collect();
            match parsed {
                Ok(mut c) if c.len() == 1 => self.chords.push(c.remove(0)),
                Ok(c) => self.sequences.push(c),
                Err(issue) => sloppy_core::log("actions", &format!("\"{}\" {issue}", self.id)),
            }
        }
        self
    }

    /// Whether its keys fire while a field has the focus (default: only chords with a modifier past Shift).
    pub fn allow_in_inputs(mut self, allow: bool) -> Self {
        self.allow_in_inputs = Some(allow);
        self
    }

    /// When it can run, read at the key or the press; it's off otherwise.
    pub fn when(mut self, f: impl Fn(&AppState) -> bool + 'static) -> Self {
        self.when = Some(Rc::new(f));
        self
    }

    pub fn description(mut self, d: Option<String>) -> Self {
        self.description = d;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// This action for one thing (upstream `with(arg)`): `key` tells it apart from the others.
    pub fn arg(mut self, key: impl Into<String>) -> Self {
        self.arg = Some(key.into());
        self
    }

    pub fn chords(&self) -> &[Chord] {
        &self.chords
    }

    pub fn conditional(&self) -> bool {
        self.when.is_some()
    }

    pub fn available(&self, s: &AppState) -> bool {
        self.when.as_ref().is_none_or(|w| w(s))
    }

    /// Its first shortcut as the platform writes it ("⌘K", "Ctrl+K", "G G"), for a tooltip.
    pub fn hint(&self) -> Option<String> {
        self.chords
            .first()
            .map(label)
            .or_else(|| self.sequences.first().map(|q| sequence_label(q)))
    }

    /// Every shortcut, space-separated, for assistive technology.
    pub fn aria_keys(&self) -> Option<String> {
        let all: Vec<String> = self
            .chords
            .iter()
            .map(label)
            .chain(self.sequences.iter().map(|q| sequence_label(q)))
            .collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// A control's tooltip: what it does, then its shortcut while it can run.
    pub fn tooltip(&self, s: &AppState) -> String {
        let what = self.description.clone().unwrap_or_else(|| self.label.clone());
        match self.hint().filter(|_| self.available(s)) {
            Some(h) => format!("{what}  {h}"),
            None => what,
        }
    }

    /// Runs it if it can: false when `when` says no or it's running already.
    pub fn run(&self, s: &mut AppState, tx: &mut Tx) -> bool {
        self.run_from(s, tx, Source::Control, trace_id(), Layer::Root)
    }

    fn run_from(&self, s: &mut AppState, tx: &mut Tx, source: Source, trace: u32, layer: Layer) -> bool {
        let skip = if !self.available(s) {
            Some(SkipReason::WhenFalse)
        } else if self.busy {
            Some(SkipReason::AlreadyRunning)
        } else {
            None
        };
        if let Some(reason) = skip {
            emit(Event::new(Kind::Skip(reason), trace, &self.id, layer).source(source));
            return false;
        }
        emit(Event::new(Kind::RunStart, trace, &self.id, layer).source(source));
        (self.run)(s, tx);
        emit(Event::new(Kind::RunEnd, trace, &self.id, layer).source(source));
        true
    }
}

#[derive(Clone)]
struct Reg {
    action: Action,
    layer: Layer,
}

#[derive(Default)]
struct Frame {
    regs: Vec<Reg>,
    /// the layers open this frame, bottom to top
    open: Vec<Layer>,
    /// the layers being built (`push_layer` guards alive): what's attached now goes in the last
    building: Vec<Layer>,
    next: u32,
}

/// The window's actions and layers, as the last view pass attached them.
#[derive(Default)]
pub struct Actions {
    frame: RefCell<Frame>,
    /// the first keys of a sequence typed so far, and when the last came: kept across view passes
    pending: RefCell<Option<(Vec<Chord>, Instant)>>,
}

/// How long a sequence waits for its next key, as vim's `timeoutlen`.
pub const SEQUENCE_WAIT: Duration = Duration::from_secs(1);

/// A chord as the platform writes it ("⌘K", "Ctrl+K"), but a letter alone as vim writes it: "g" lowercase and
/// ⇧G as "G", where a menu would write "G" and "⇧G".
pub fn label(c: &Chord) -> String {
    let plain = c.mods_on(rune::KeyPlatform::current());
    match c.key() {
        rune::ChordKey::Char(k) if k.is_ascii_alphabetic() && plain.is_empty() => k.to_string(),
        rune::ChordKey::Char(k) if k.is_ascii_alphabetic() && plain == [rune::ChordMod::Shift] => {
            k.to_ascii_uppercase().to_string()
        }
        // what Shift types on a US layout, as it's pressed: ":" and "?", not "⇧;" and "⇧/"
        rune::ChordKey::Char(k) if plain == [rune::ChordMod::Shift] && SHIFTED.iter().any(|p| p.0 == k) => SHIFTED
            .iter()
            .find(|p| p.0 == k)
            .map_or_else(String::new, |p| p.1.to_string()),
        _ => c.label(),
    }
}

const SHIFTED: [(char, char); 4] = [(';', ':'), ('/', '?'), (',', '<'), ('.', '>')];

/// "g t", "g T": a sequence's chords, space-separated.
fn sequence_label(q: &[Chord]) -> String {
    q.iter().map(label).collect::<Vec<_>>().join(" ")
}

/// A layer open while it lives: what's attached meanwhile is in it (dropping it doesn't close the layer, the
/// next view pass does by not opening it).
pub struct LayerGuard<'a> {
    actions: &'a Actions,
    layer: Layer,
}

impl Drop for LayerGuard<'_> {
    fn drop(&mut self) {
        let mut f = self.actions.frame.borrow_mut();
        if let Some(i) = f.building.iter().rposition(|l| *l == self.layer) {
            f.building.remove(i);
        }
    }
}

impl Actions {
    /// A view pass starts: nothing attached, no layer open. The root view calls it first.
    pub fn begin_frame(&self) {
        let mut f = self.frame.borrow_mut();
        f.regs.clear();
        f.open.clear();
        f.building.clear();
    }

    /// Opens a layer over what's open (a dialog's), for the rest of this view pass.
    pub fn push_layer(&self) -> LayerGuard<'_> {
        let mut f = self.frame.borrow_mut();
        f.next += 1;
        let layer = Layer::Open(f.next);
        f.open.push(layer);
        f.building.push(layer);
        LayerGuard { actions: self, layer }
    }

    /// The layer what's attached now goes in.
    pub fn current_layer(&self) -> Layer {
        self.frame.borrow().building.last().copied().unwrap_or(Layer::Root)
    }

    /// The layer on top: the one keys go to.
    pub fn top_layer(&self) -> Layer {
        self.frame.borrow().open.last().copied().unwrap_or(Layer::Root)
    }

    /// Whether a layer is open over the page (a dialog): the page's shortcuts are off.
    pub fn covered(&self) -> bool {
        self.top_layer() != Layer::Root
    }

    pub fn attach(&self, actions: impl IntoIterator<Item = Action>) {
        let layer = self.current_layer();
        self.attach_at(actions, layer);
    }

    /// Bound in every layer: ⌘O closes the finder it opened.
    pub fn attach_global(&self, actions: impl IntoIterator<Item = Action>) {
        self.attach_at(actions, Layer::Global);
    }

    fn attach_at(&self, actions: impl IntoIterator<Item = Action>, layer: Layer) {
        let mut f = self.frame.borrow_mut();
        for action in actions {
            let reg = Reg { action, layer };
            keys::warn_on_conflict(
                &f.regs.iter().map(|r| (&r.action, r.layer)).collect::<Vec<_>>(),
                &reg.action,
                layer,
            );
            // attached again (a view without a root that starts passes): it moves up, it isn't doubled
            f.regs
                .retain(|r| !(r.layer == layer && r.action.id == reg.action.id && r.action.arg == reg.action.arg));
            f.regs.push(reg);
        }
    }

    /// The actions in `layer` (and global ones), newest first, one per (id, arg).
    pub fn list(&self, layer: Layer) -> Vec<Action> {
        let f = self.frame.borrow();
        let mut out: Vec<Action> = Vec::new();
        for reg in f.regs.iter().rev() {
            if reg.layer != layer && reg.layer != Layer::Global {
                continue;
            }
            if out.iter().any(|a| a.id == reg.action.id && a.arg == reg.action.arg) {
                continue;
            }
            out.push(reg.action.clone());
        }
        out
    }

    /// The newest action with this id in the top layer (or global), for a control that shows it.
    pub fn find(&self, id: &str) -> Option<Action> {
        self.list(self.top_layer()).into_iter().find(|a| a.id == id)
    }

    /// The first keys of a sequence typed so far ("G"), while it waits for the next.
    pub fn pending(&self) -> Option<String> {
        let p = self.pending.borrow();
        p.as_ref()
            .filter(|(_, at)| at.elapsed() < SEQUENCE_WAIT)
            .map(|(q, _)| sequence_label(q))
    }

    /// Drops a sequence that waited too long; whether one went (the hint showing it goes too).
    pub fn expire(&self) -> bool {
        let mut p = self.pending.borrow_mut();
        let stale = p.as_ref().is_some_and(|(_, at)| at.elapsed() >= SEQUENCE_WAIT);
        if stale {
            *p = None;
        }
        stale
    }
}

/// Runs the action `id` as the page last attached it, if it's there and can run: a menu item's key equivalent,
/// which reaches the app before a focused field can take the key.
pub fn run_id(s: &mut AppState, tx: &mut Tx, id: &str) -> bool {
    let action = s.actions.find(id);
    action.is_some_and(|a| a.run(s, tx))
}

/// The index `by` steps from `at` in a list of `n`, wrapping; from nowhere, the first (forward) or the last.
/// None for an empty list or a step that lands where it started.
pub fn step(n: usize, at: Option<usize>, by: isize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let to = match at {
        Some(i) => (i as isize + by).rem_euclid(n as isize) as usize,
        None if by > 0 => 0,
        None => n - 1,
    };
    (at != Some(to)).then_some(to)
}

/// The navigation every page shares, one action id per verb: a page attaches the ones its places have, and
/// the Go menu runs them by id (`run_id`).
pub mod go {
    pub const TAB_NEXT: &str = "tab.next";
    pub const TAB_PREVIOUS: &str = "tab.previous";
    pub const PLACE_NEXT: &str = "place.next";
    pub const PLACE_PREVIOUS: &str = "place.previous";
    pub const ITEM_NEXT: &str = "item.next";
    pub const ITEM_PREVIOUS: &str = "item.previous";

    /// (id, menu title, chord) in the Go menu's order.
    pub const MENU: [(&str, &str, &str); 6] = [
        (TAB_NEXT, "Next Tab", "mod+shift+]"),
        (TAB_PREVIOUS, "Previous Tab", "mod+shift+["),
        (PLACE_NEXT, "Next Place", "mod+ctrl+l"),
        (PLACE_PREVIOUS, "Previous Place", "mod+ctrl+h"),
        (ITEM_NEXT, "Next Item", "mod+ctrl+j"),
        (ITEM_PREVIOUS, "Previous Item", "mod+ctrl+k"),
    ];

    /// The chord the Go menu gives `id`.
    pub fn chord(id: &str) -> &'static str {
        MENU.iter().find(|m| m.0 == id).map_or("", |m| m.2)
    }

    /// Vim's keys for the same, outside a field: `gt` / `gT` as vim's tabs, `H` / `L` as LazyVim's buffers.
    pub const VIM: [(&str, &str); 4] = [
        (TAB_NEXT, "g t"),
        (TAB_PREVIOUS, "g shift+t"),
        (PLACE_NEXT, "shift+l"),
        (PLACE_PREVIOUS, "shift+h"),
    ];

    /// The vim keys of `id`, or "".
    pub fn vim(id: &str) -> &'static str {
        VIM.iter().find(|m| m.0 == id).map_or("", |m| m.1)
    }

    /// `gg` / `G` the top and the end of the view's scroll viewport `key`, `⌃d` / `⌃u` half a viewport down and
    /// up, as vim's. `at`: the viewport's scroll offset and `[max offset, height]`, as its `on_scroll_offset`
    /// keeps them; without them `⌃d` / `⌃u` go a page.
    pub fn scroll(key: &str, at: Option<(rune::Live<[f32; 2]>, rune::Live<[f32; 2]>)>) -> [super::Action; 4] {
        use super::Action;
        let k = key.to_owned();
        let half = |by: f32| {
            let (k, at) = (k.clone(), at.clone());
            move |_: &mut crate::AppState, tx: &mut rune::Tx| match &at {
                Some((offset, extent)) => {
                    let [max, height] = extent.get();
                    tx.scroll_to_y(k.clone(), (offset.get()[1] + by * height / 2.0).clamp(0.0, max));
                }
                None => tx.scroll_page(k.clone(), by as i32),
            }
        };
        let (top, end, ends) = (k.clone(), k.clone(), at.clone());
        [
            Action::new("view.top", "Go to the top", move |_, tx| {
                tx.scroll_to_y(top.clone(), 0.0)
            })
            .keys(&["g g"]),
            // its max offset where it's kept (scroll_to_bottom leaves a growth list where it is)
            Action::new("view.end", "Go to the end", move |_, tx| match &ends {
                Some((_, extent)) => tx.scroll_to_y(end.clone(), extent.get()[0]),
                None => tx.scroll_to_bottom(end.clone()),
            })
            .keys(&["shift+g"]),
            // ⌃D and ⌃U delete in a field (macOS's Emacs keys): there they stay the field's
            Action::new("view.half-down", "Half a page down", half(1.0))
                .keys(&["ctrl+d"])
                .allow_in_inputs(false),
            Action::new("view.half-up", "Half a page up", half(-1.0))
                .keys(&["ctrl+u"])
                .allow_in_inputs(false),
        ]
    }

    /// The pair of actions stepping through `n` things from `at` (wrapping), `go(i)` going to the i-th:
    /// `next`/`previous` are ids from this module.
    pub fn pair(
        (next, previous): (&str, &str),
        what: &str,
        n: usize,
        at: Option<usize>,
        go: impl Fn(usize) -> super::Run,
    ) -> [super::Action; 2] {
        // a tab or a place is a new page: the keyboard goes back to it (items keep the sidebar's)
        let to_page = next == TAB_NEXT || next == PLACE_NEXT;
        let one = |id: &str, label: String, by: isize| {
            let to = super::step(n, at, by);
            let run = to.map(&go);
            super::Action::new(id, label, move |s, tx| {
                if let Some(r) = &run {
                    if to_page {
                        s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
                    }
                    r(s, tx)
                }
            })
            .keys(&[chord(id), vim(id)])
            .when(move |_| to.is_some())
        };
        [
            one(next, format!("Next {what}"), 1),
            one(previous, format!("Previous {what}"), -1),
        ]
    }
}

/// The window's key handler: runs the newest action bound to `ev` in the top layer (or a global one) that can
/// run. Keys a focused control took never get here (Rune gives them to it first).
pub fn dispatch(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let in_input = tx.focused().is_some_and(keys::is_input);
    if let Some(took) = sequence(
        s,
        tx,
        |c, tx| c.matches_tx(ev, tx),
        ev.key == rune::Key::Escape,
        in_input,
    ) {
        return took;
    }
    dispatch_with(s, tx, |c, tx| c.matches_tx(ev, tx), in_input)
}

/// A key as part of a sequence: the next of the keys typed so far, or the first of a new one. None when it's
/// neither and goes on as a key of its own. A key bound alone never starts a sequence (vim would wait to see
/// which is meant; here the single binding wins at once), and Escape drops the keys typed so far.
fn sequence(
    s: &mut AppState,
    tx: &mut Tx,
    hit: impl Fn(&Chord, &Tx) -> bool,
    escape: bool,
    in_input: bool,
) -> Option<bool> {
    let typed: Vec<Chord> = s
        .actions
        .pending
        .take()
        .filter(|(_, at)| at.elapsed() < SEQUENCE_WAIT)
        .map(|(q, _)| q)
        .unwrap_or_default();
    let (top, regs) = {
        let f = s.actions.frame.borrow();
        (f.open.last().copied().unwrap_or(Layer::Root), f.regs.clone())
    };
    let live = |r: &&Reg| r.layer == top || r.layer == Layer::Global;
    if typed.is_empty()
        && regs
            .iter()
            .filter(live)
            .any(|r| r.action.chords.iter().any(|c| hit(c, tx)))
    {
        return None;
    }
    let n = typed.len();
    // newest first, as single keys go
    let next = regs.iter().rev().filter(live).find_map(|r| {
        let q = r.action.sequences.iter().find(|q| {
            q.len() > n
                && q[..n] == typed[..]
                && hit(&q[n], tx)
                && (!in_input || keys::fires_in_input(&q[0], r.action.allow_in_inputs))
                && r.action.available(s)
        })?;
        Some((r.clone(), q.clone()))
    });
    let Some((Reg { action, layer }, q)) = next else {
        // a sequence broken off: Escape only cancels it, another key is its own
        return (n > 0 && escape).then_some(true);
    };
    if q.len() == n + 1 {
        return Some(action.run_from(s, tx, Source::Keyboard, trace_id(), layer));
    }
    *s.actions.pending.borrow_mut() = Some((q[..=n].to_vec(), Instant::now()));
    Some(true)
}

pub(crate) fn dispatch_with(s: &mut AppState, tx: &mut Tx, hit: impl Fn(&Chord, &Tx) -> bool, in_input: bool) -> bool {
    let trace = trace_id();
    let (top, matches) = {
        let f = s.actions.frame.borrow();
        let top = f.open.last().copied().unwrap_or(Layer::Root);
        let matches: Vec<(Reg, Chord)> = f
            .regs
            .iter()
            .filter_map(|r| r.action.chords.iter().find(|c| hit(c, tx)).map(|c| (r.clone(), *c)))
            .collect();
        (top, matches)
    };
    if matches.is_empty() {
        emit(Event::new(Kind::Lookup, trace, "", top));
        return false;
    }
    for (Reg { action, layer }, chord) in matches.into_iter().rev() {
        let shortcut = chord.to_string();
        emit(Event::new(Kind::Lookup, trace, &action.id, layer).shortcut(&shortcut));
        let skip = if layer != top && layer != Layer::Global {
            Some(SkipReason::WrongLayer)
        } else if in_input && !keys::fires_in_input(&chord, action.allow_in_inputs) {
            Some(SkipReason::InInput)
        } else if !action.available(s) {
            Some(SkipReason::WhenFalse)
        } else {
            None
        };
        if let Some(reason) = skip {
            emit(Event::new(Kind::Skip(reason), trace, &action.id, layer).shortcut(&shortcut));
            continue;
        }
        return action.run_from(s, tx, Source::Keyboard, trace, layer);
    }
    false
}
