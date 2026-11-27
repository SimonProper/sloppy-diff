//! Upstream actions/keybindings/layers .svelte.test.ts, ported. Runs are synchronous here (async work goes
//! through the bridge), so the in-flight cases become `busy`; detaching is the next view pass leaving it out.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::{Chord, Key, KeyEvent, KeyPlatform, Mods, Tx};

use super::events::{Event, Kind, SkipReason, Source, subscribe};
use super::keys::{conflict, fires_in_input, is_input, validate};
use super::*;
use crate::AppState;

fn key(k: Key) -> KeyEvent {
    KeyEvent {
        key: k,
        mods: Mods::default(),
    }
}

fn text(t: &str) -> KeyEvent {
    key(Key::Text(t.into()))
}

/// The platform's primary modifier with a character: ⌘S on macOS, Ctrl+S elsewhere.
fn primary(c: char, shift: bool) -> KeyEvent {
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ctrl: !mac,
            shift,
            ..Mods::default()
        },
    }
}

fn press(s: &mut AppState, ev: &KeyEvent) -> bool {
    dispatch_with(s, &mut Tx::default(), |c, _| c.matches(ev), false)
}

fn press_in_input(s: &mut AppState, ev: &KeyEvent) -> bool {
    dispatch_with(s, &mut Tx::default(), |c, _| c.matches(ev), true)
}

/// An action that counts its runs.
fn counted(id: &str, keys: &[&str]) -> (Action, Rc<Cell<u32>>) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (
        Action::new(id, id.to_uppercase(), move |_, _| m.set(m.get() + 1)).keys(keys),
        n,
    )
}

fn ids(list: &[Action]) -> Vec<(String, Option<String>)> {
    list.iter().map(|a| (a.id.clone(), a.arg.clone())).collect()
}

// ---- Action ----------------------------------------------------------------------------------------------

#[test]
fn runs_its_handler_with_no_registration() {
    let mut s = AppState::default();
    let (a, n) = counted("a", &[]);
    assert!(a.run(&mut s, &mut Tx::default()));
    assert_eq!(n.get(), 1);
}

#[test]
fn a_false_when_skips_the_run_and_is_read_without_registration() {
    let mut s = AppState::default();
    let (a, n) = counted("a", &[]);
    let a = a.when(|s| s.vim_keys);
    assert!(!a.available(&s));
    assert!(!a.run(&mut s, &mut Tx::default()));
    assert_eq!(n.get(), 0);
    s.vim_keys = true;
    assert!(a.available(&s));
    assert!(a.run(&mut s, &mut Tx::default()));
}

#[test]
fn a_busy_action_is_not_run_again() {
    let mut s = AppState::default();
    let (a, n) = counted("a", &["f8"]);
    let a = a.busy(true);
    assert!(!a.run(&mut s, &mut Tx::default()));
    s.actions.attach([a]);
    assert!(!press(&mut s, &key(Key::Function(8))));
    assert_eq!(n.get(), 0);
}

#[test]
fn hint_and_aria_keys_and_none_without_a_shortcut() {
    let (a, _) = counted("a", &["mod+k", "mod+shift+p"]);
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    assert_eq!(a.hint().as_deref(), Some(if mac { "⌘K" } else { "Ctrl+K" }));
    assert_eq!(
        a.aria_keys().as_deref(),
        Some(if mac { "⌘K ⇧⌘P" } else { "Ctrl+K Ctrl+Shift+P" })
    );
    let (b, _) = counted("b", &[]);
    assert_eq!((b.hint(), b.aria_keys()), (None, None));
}

#[test]
fn the_tooltip_is_the_description_or_label_then_the_shortcut_while_it_can_run() {
    let mut s = AppState::default();
    let (a, _) = counted("commit.older", &["["]);
    let a = a.when(|s| s.vim_keys);
    assert_eq!(a.tooltip(&s), "COMMIT.OLDER");
    s.vim_keys = true;
    assert_eq!(a.tooltip(&s), "COMMIT.OLDER  [");
    let a = a.description(Some("This is the first commit".into()));
    assert_eq!(a.tooltip(&s), "This is the first commit  [");
}

// ---- registry ---------------------------------------------------------------------------------------------

#[test]
fn attached_actions_list_newest_first_and_leave_with_the_next_pass() {
    let s = AppState::default();
    let (a, _) = counted("x", &[]);
    let (b, _) = counted("y", &[]);
    s.actions.attach([a, b]);
    assert_eq!(
        ids(&s.actions.list(Layer::Root)),
        [("y".into(), None), ("x".into(), None)]
    );
    assert!(s.actions.find("x").is_some());
    s.actions.begin_frame();
    assert!(s.actions.list(Layer::Root).is_empty());
}

#[test]
fn the_newest_of_an_id_wins_one_entry_per_id_and_arg() {
    let s = AppState::default();
    let bottom = Action::new("x", "bottom", |_, _| {});
    let top = Action::new("x", "top", |_, _| {});
    s.actions.attach([bottom]);
    s.actions.attach([top]);
    assert_eq!(s.actions.find("x").unwrap().label, "top");
    s.actions.begin_frame();
    let p = |arg: &str| Action::new("p", "P", |_, _| {}).arg(arg);
    s.actions.attach([p("a"), p("a"), p("b")]);
    assert_eq!(
        ids(&s.actions.list(Layer::Root)),
        [("p".into(), Some("b".into())), ("p".into(), Some("a".into()))]
    );
}

#[test]
fn building_an_action_does_not_attach_it() {
    let s = AppState::default();
    let _ = counted("r.unattached", &[]);
    assert!(s.actions.find("r.unattached").is_none());
}

// ---- dispatch -----------------------------------------------------------------------------------------------

#[test]
fn an_attached_action_fires_on_its_key_and_only_then() {
    let mut s = AppState::default();
    let (a, n) = counted("k.shortcut", &["f8"]);
    s.actions.attach([a]);
    assert!(press(&mut s, &key(Key::Function(8))));
    assert!(!press(&mut s, &key(Key::Function(9))));
    assert_eq!(n.get(), 1);
}

#[test]
fn the_newest_attach_wins_a_key_in_one_layer() {
    let mut s = AppState::default();
    let (a, na) = counted("a", &["mod+s"]);
    let (b, nb) = counted("b", &["mod+s"]);
    s.actions.attach([a]);
    s.actions.attach([b]);
    assert!(press(&mut s, &primary('s', false)));
    assert_eq!((na.get(), nb.get()), (0, 1));
}

#[test]
fn a_when_false_inner_binding_falls_through_to_the_outer_one() {
    let mut s = AppState::default();
    let (exit, ne) = counted("editor.exit", &["esc"]);
    let (close, nc) = counted("dialog.close", &["esc"]);
    s.actions.attach([exit]);
    s.actions.attach([close.when(|s| s.vim_keys)]);
    press(&mut s, &key(Key::Escape));
    assert_eq!((ne.get(), nc.get()), (1, 0));
    s.vim_keys = true;
    press(&mut s, &key(Key::Escape));
    assert_eq!((ne.get(), nc.get()), (1, 1));
}

#[test]
fn leaving_the_inner_binding_out_hands_the_key_back_to_the_outer() {
    let mut s = AppState::default();
    let (exit, ne) = counted("editor.exit", &["esc"]);
    let (close, nc) = counted("dialog.close", &["esc"]);
    s.actions.attach([exit.clone()]);
    s.actions.attach([close]);
    press(&mut s, &key(Key::Escape));
    assert_eq!((ne.get(), nc.get()), (0, 1));
    s.actions.begin_frame();
    s.actions.attach([exit]);
    press(&mut s, &key(Key::Escape));
    assert_eq!((ne.get(), nc.get()), (1, 1));
}

#[test]
fn a_binding_in_a_layer_below_the_top_is_skipped() {
    let mut s = AppState::default();
    let (below, n) = counted("x", &["mod+s"]);
    s.actions.attach([below]);
    let _dialog = s.actions.push_layer();
    drop(_dialog);
    assert!(!press(&mut s, &primary('s', false)));
    assert_eq!(n.get(), 0);
}

#[test]
fn a_global_binding_survives_a_layer_and_a_layer_binding_shadows_it() {
    let mut s = AppState::default();
    let (palette, np) = counted("palette", &["mod+k"]);
    s.actions.attach_global([palette]);
    {
        let _dialog = s.actions.push_layer();
    }
    assert!(press(&mut s, &primary('k', false)));
    assert_eq!(np.get(), 1);
    let (modal, nm) = counted("modal.k", &["mod+k"]);
    {
        let _dialog = s.actions.push_layer();
        s.actions.attach([modal]);
    }
    assert!(press(&mut s, &primary('k', false)));
    assert_eq!((np.get(), nm.get()), (1, 1));
}

#[test]
fn a_false_when_blocks_dispatch() {
    let mut s = AppState::default();
    let (a, n) = counted("x", &["mod+s"]);
    s.actions.attach([a.when(|_| false)]);
    assert!(!press(&mut s, &primary('s', false)));
    assert_eq!(n.get(), 0);
}

#[test]
fn a_bound_action_runs_with_its_own_argument() {
    let mut s = AppState::default();
    let got = Rc::new(RefCell::new(Vec::new()));
    let bound = |arg: &'static str| {
        let got = got.clone();
        Action::new("k.bound", "Key", move |_, _| got.borrow_mut().push(arg))
            .keys(&["f7"])
            .arg(arg)
    };
    s.actions.attach([bound("baked")]);
    assert!(press(&mut s, &key(Key::Function(7))));
    assert_eq!(*got.borrow(), ["baked"]);
}

#[test]
fn every_key_of_a_shortcut_binds_and_leaves_with_it() {
    let mut s = AppState::default();
    let (redo, n) = counted("doc.redo", &["mod+shift+z", "mod+y"]);
    s.actions.attach([redo]);
    assert!(press(&mut s, &primary('z', true)));
    assert!(press(&mut s, &primary('y', false)));
    assert_eq!(n.get(), 2);
    s.actions.begin_frame();
    assert!(!press(&mut s, &primary('z', true)));
    assert!(!press(&mut s, &primary('y', false)));
}

#[test]
fn a_shifted_symbol_matches_its_spec() {
    let mut s = AppState::default();
    let (open, n) = counted("commit.newer", &["]"]);
    s.actions.attach([open]);
    assert!(press(&mut s, &text("]")));
    assert_eq!(n.get(), 1);
}

#[test]
fn conflicts_are_two_unconditional_ids_on_one_key_in_one_layer() {
    let (a, _) = counted("a", &["mod+s"]);
    let (b, _) = counted("b", &["mod+s"]);
    let (a2, _) = counted("a", &["mod+s"]);
    let live = [(&a, Layer::Root)];
    let clash = conflict(&live, &b, Layer::Root).expect("different ids");
    assert_eq!(
        (clash.0.as_str(), clash.1.as_str(), clash.2.as_str()),
        ("a", "b", "mod+s")
    );
    assert!(conflict(&live, &a2, Layer::Root).is_none(), "same-id shadowing");
    assert!(conflict(&live, &b, Layer::Open(1)).is_none(), "another layer");
    assert!(
        conflict(&live, &b.clone().when(|_| true), Layer::Root).is_none(),
        "conditional"
    );
}

// ---- the input-focus rule --------------------------------------------------------------------------------------

#[test]
fn plain_keys_skip_in_inputs_and_chords_with_a_modifier_fire() {
    let mut s = AppState::default();
    let (j, nj) = counted("j", &["j"]);
    let (save, ns) = counted("save", &["mod+s"]);
    s.actions.attach([j, save]);
    assert!(!press_in_input(&mut s, &text("j")));
    assert!(press_in_input(&mut s, &primary('s', false)));
    assert_eq!((nj.get(), ns.get()), (0, 1));
}

#[test]
fn the_native_set_skips_in_inputs_even_with_a_modifier_unless_allowed() {
    let mut s = AppState::default();
    let (copy, n) = counted("copy", &["mod+c"]);
    s.actions.attach([copy.clone()]);
    assert!(!press_in_input(&mut s, &primary('c', false)));
    assert!(press(&mut s, &primary('c', false)), "on a control that isn't a field");
    s.actions.begin_frame();
    s.actions.attach([copy.allow_in_inputs(true)]);
    assert!(press_in_input(&mut s, &primary('c', false)));
    assert_eq!(n.get(), 2);
}

#[test]
fn fires_in_input_follows_the_override_then_the_native_set_then_the_modifier() {
    let c = |k: &str| k.parse::<Chord>().unwrap();
    assert!(fires_in_input(&c("j"), Some(true)));
    assert!(!fires_in_input(&c("mod+s"), Some(false)));
    assert!(!fires_in_input(&c("j"), None));
    assert!(!fires_in_input(&c("shift+j"), None));
    assert!(fires_in_input(&c("mod+s"), None));
    assert!(fires_in_input(&c("alt+s"), None));
    for k in ["mod+a", "mod+c", "mod+v", "mod+x", "mod+z", "mod+shift+z", "mod+y"] {
        assert!(!fires_in_input(&c(k), None), "{k}");
    }
}

#[test]
fn fields_and_regions_with_their_own_keys_count_as_inputs() {
    assert!(is_input("guide/note#field"));
    assert!(is_input("chat-dock/thread/3"));
    assert!(!is_input("files-viewport"));
    assert!(!is_input("page-agent"));
}

// ---- validation ------------------------------------------------------------------------------------------------

#[test]
fn validation_names_what_is_wrong() {
    assert!(validate("mod+s").is_ok());
    assert!(validate("mod+plus").is_ok(), "the plus key");
    assert_eq!(validate("  ").unwrap_err(), "shortcut is empty");
    assert!(validate("mod+").unwrap_err().contains("empty token"));
    assert!(validate("mod++s").unwrap_err().contains("empty token"));
    assert!(validate("mod+shift").unwrap_err().contains("no non-modifier key"));
    // a bad key is left out, the good ones stay
    let (a, _) = counted("a", &["mod+shift", "mod+k"]);
    assert_eq!(a.chords().len(), 1);
}

// ---- layers ------------------------------------------------------------------------------------------------------

#[test]
fn layers_stack_lifo_and_stay_open_for_the_pass() {
    let s = AppState::default();
    assert_eq!(
        (s.actions.current_layer(), s.actions.top_layer()),
        (Layer::Root, Layer::Root)
    );
    let outer = s.actions.push_layer();
    let a = s.actions.current_layer();
    assert_ne!(a, Layer::Root);
    {
        let _inner = s.actions.push_layer();
        let b = s.actions.current_layer();
        assert_ne!(b, a);
        assert_eq!(s.actions.top_layer(), b);
    }
    assert_eq!(
        s.actions.current_layer(),
        a,
        "the inner one done, attaching is the outer's again"
    );
    drop(outer);
    assert_eq!(s.actions.current_layer(), Layer::Root);
    assert!(
        s.actions.covered(),
        "both still open: they're on screen until the next pass"
    );
    s.actions.begin_frame();
    assert!(!s.actions.covered());
}

// ---- telemetry ---------------------------------------------------------------------------------------------------

fn recording() -> (Rc<RefCell<Vec<Event>>>, super::events::Subscription) {
    let seen: Rc<RefCell<Vec<Event>>> = Rc::default();
    let s = seen.clone();
    let sub = subscribe(move |e| s.borrow_mut().push(e.clone()));
    (seen, sub)
}

#[test]
fn a_control_run_emits_a_start_and_end_on_one_trace() {
    let (seen, _sub) = recording();
    let (a, _) = counted("t.control", &[]);
    a.run(&mut AppState::default(), &mut Tx::default());
    let seen = seen.borrow();
    assert_eq!(
        seen.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::RunStart, Kind::RunEnd]
    );
    assert!(
        seen.iter()
            .all(|e| e.source == Some(Source::Control) && e.trace == seen[0].trace)
    );
}

#[test]
fn a_key_emits_its_lookup_and_run_on_one_trace_tagged_keyboard() {
    let mut s = AppState::default();
    let (a, _) = counted("t.key", &["f8"]);
    s.actions.attach([a]);
    let (seen, _sub) = recording();
    press(&mut s, &key(Key::Function(8)));
    let seen = seen.borrow();
    assert_eq!(
        seen.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [Kind::Lookup, Kind::RunStart, Kind::RunEnd]
    );
    assert!(seen.iter().all(|e| e.trace == seen[0].trace && e.action == "t.key"));
    assert_eq!(seen[0].shortcut.as_deref(), Some("f8"));
    assert_eq!(seen[1].source, Some(Source::Keyboard));
}

#[test]
fn an_unmatched_key_emits_one_empty_lookup() {
    let (seen, _sub) = recording();
    press(&mut AppState::default(), &key(Key::Function(12)));
    let seen = seen.borrow();
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].kind, seen[0].action.as_str()), (Kind::Lookup, ""));
}

#[test]
fn a_false_when_emits_one_skip_and_no_run() {
    let mut s = AppState::default();
    let (a, _) = counted("t.off", &["f8"]);
    s.actions.attach([a.when(|_| false)]);
    let (seen, _sub) = recording();
    press(&mut s, &key(Key::Function(8)));
    let kinds: Vec<Kind> = seen.borrow().iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [Kind::Lookup, Kind::Skip(SkipReason::WhenFalse)]);
}

// ---- sequences ("g t", as vim's)

/// A key as `dispatch` takes it: a sequence's next first, else a key of its own.
fn key_of(s: &mut AppState, ev: &KeyEvent, in_input: bool) -> bool {
    let mut tx = Tx::default();
    let escape = ev.key == Key::Escape;
    if let Some(took) = sequence(s, &mut tx, |c, _| c.matches(ev), escape, in_input) {
        return took;
    }
    dispatch_with(s, &mut tx, |c, _| c.matches(ev), in_input)
}

fn shifted(t: &str) -> KeyEvent {
    KeyEvent {
        key: Key::Text(t.into()),
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    }
}

#[test]
fn a_sequence_runs_on_its_last_key_and_shows_the_keys_before() {
    let mut s = AppState::default();
    let (next, n) = counted("tab.next", &["g t"]);
    let (prev, p) = counted("tab.previous", &["g shift+t"]);
    s.actions.attach([next, prev]);
    assert!(key_of(&mut s, &text("g"), false), "the first key waits");
    assert_eq!(s.actions.pending().as_deref(), Some("g"));
    assert!(key_of(&mut s, &text("t"), false));
    assert_eq!((n.get(), p.get()), (1, 0));
    assert_eq!(s.actions.pending(), None);
    key_of(&mut s, &text("g"), false);
    assert!(key_of(&mut s, &shifted("T"), false));
    assert_eq!((n.get(), p.get()), (1, 1));
    // `t` alone is nothing
    assert!(!key_of(&mut s, &text("t"), false));
    assert_eq!(n.get(), 1);
}

#[test]
fn a_broken_sequence_lets_its_key_go_on_and_escape_only_cancels() {
    let mut s = AppState::default();
    let (top, n) = counted("view.top", &["g g"]);
    let (x, xs) = counted("x", &["x"]);
    let (esc, e) = counted("close", &["escape"]);
    s.actions.attach([top, x, esc]);
    key_of(&mut s, &text("g"), false);
    assert!(key_of(&mut s, &text("x"), false), "x is its own key");
    assert_eq!((n.get(), xs.get(), s.actions.pending()), (0, 1, None));
    key_of(&mut s, &text("g"), false);
    assert!(key_of(&mut s, &key(Key::Escape), false));
    assert_eq!(
        (e.get(), s.actions.pending()),
        (0, None),
        "the first Escape drops the g"
    );
    assert!(key_of(&mut s, &key(Key::Escape), false));
    assert_eq!(e.get(), 1);
}

#[test]
fn a_key_bound_alone_never_waits_for_a_sequence() {
    let mut s = AppState::default();
    let (top, n) = counted("view.top", &["g g"]);
    let (g, gs) = counted("g", &["g"]);
    s.actions.attach([top, g]);
    assert!(key_of(&mut s, &text("g"), false));
    assert_eq!((gs.get(), n.get(), s.actions.pending()), (1, 0, None));
}

#[test]
fn a_plain_sequence_does_not_start_in_a_field() {
    let mut s = AppState::default();
    let (top, n) = counted("view.top", &["g g"]);
    s.actions.attach([top]);
    assert!(!key_of(&mut s, &text("g"), true));
    assert_eq!((n.get(), s.actions.pending()), (0, None));
}

#[test]
fn letters_are_written_as_vim_writes_them() {
    let a = Action::new("a", "A", |_, _| ()).keys(&["j", "shift+g", "g shift+t"]);
    assert_eq!(a.hint().as_deref(), Some("j"));
    assert_eq!(a.aria_keys().as_deref(), Some("j G g T"));
    // what Shift types, as typed
    let b = Action::new("b", "B", |_, _| ()).keys(&["shift+;", "shift+/"]);
    assert_eq!(b.aria_keys().as_deref(), Some(": ?"));
}
