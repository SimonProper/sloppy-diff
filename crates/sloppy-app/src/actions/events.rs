//! owner: actions-framework — upstream interactionEvents.ts: what the dispatcher did, for whoever listens (tests).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::Layer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Keyboard,
    Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    WhenFalse,
    WrongLayer,
    InInput,
    AlreadyRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lookup,
    Skip(SkipReason),
    RunStart,
    RunEnd,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: Kind,
    /// one per key or press: a lookup and the run it led to share it
    pub trace: u32,
    pub action: String,
    pub layer: Layer,
    pub source: Option<Source>,
    pub shortcut: Option<String>,
}

impl Event {
    pub(super) fn new(kind: Kind, trace: u32, action: &str, layer: Layer) -> Self {
        Event {
            kind,
            trace,
            action: action.into(),
            layer,
            source: None,
            shortcut: None,
        }
    }

    pub(super) fn source(mut self, source: Source) -> Self {
        self.source = Some(source);
        self
    }

    pub(super) fn shortcut(mut self, shortcut: &str) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

type Listener = Rc<dyn Fn(&Event)>;

thread_local! {
    static LISTENERS: RefCell<Vec<(u64, Listener)>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static TRACE: Cell<u32> = const { Cell::new(0) };
}

/// Listening while it lives.
pub struct Subscription(u64);

impl Drop for Subscription {
    fn drop(&mut self) {
        LISTENERS.with_borrow_mut(|l| l.retain(|(id, _)| *id != self.0));
    }
}

pub fn subscribe(f: impl Fn(&Event) + 'static) -> Subscription {
    let id = NEXT.get();
    NEXT.set(id + 1);
    LISTENERS.with_borrow_mut(|l| l.push((id, Rc::new(f))));
    Subscription(id)
}

pub(super) fn emit(ev: Event) {
    let listeners: Vec<Listener> = LISTENERS.with_borrow(|l| l.iter().map(|(_, f)| f.clone()).collect());
    for f in listeners {
        f(&ev);
    }
}

pub(super) fn trace_id() -> u32 {
    let t = (TRACE.get() + 1) % 0xff_ffff;
    TRACE.set(t);
    t
}
