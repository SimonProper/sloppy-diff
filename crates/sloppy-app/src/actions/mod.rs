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
            when: None,
            run: Rc::new(run),
        }
    }

    /// Its shortcuts, Rune chords ("mod+k", "[", "escape"). One that doesn't parse is left out, with a warning.
    pub fn keys(mut self, keys: &[&str]) -> Self {
        for k in keys {
            match keys::validate(k) {
                Ok(c) => self.chords.push(c),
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

    /// Its first shortcut as the platform writes it ("⌘K", "Ctrl+K"), for a tooltip.
    pub fn hint(&self) -> Option<String> {
        self.chords.first().map(Chord::label)
    }

    /// Every shortcut, space-separated, for assistive technology.
    pub fn aria_keys(&self) -> Option<String> {
        (!self.chords.is_empty()).then(|| self.chords.iter().map(Chord::label).collect::<Vec<_>>().join(" "))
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

    /// Bound in every layer: ⌘K closes the finder it opened.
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
}

/// The window's key handler: runs the newest action bound to `ev` in the top layer (or a global one) that can
/// run. Keys a focused control took never get here (Rune gives them to it first).
pub fn dispatch(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let in_input = tx.focused().is_some_and(keys::is_input);
    dispatch_with(s, tx, |c, tx| c.matches_tx(ev, tx), in_input)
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
