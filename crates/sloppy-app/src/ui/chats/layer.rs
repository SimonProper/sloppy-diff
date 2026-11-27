//! owner: D5-WP4 — 50 §7.1: ChatsLayer

use std::cell::Cell;
use std::sync::Arc;

use rune::{Cx, El, Key, KeyEvent, TextStyle, Tx, el, row, text};
use sloppy_core::types::Guide;

use super::lens::{ChatsLensOpts, chats_lens};
use super::rows::{self, move_cursor, span, start_cursor, switch_side};
use super::threads::{Intent, Threads, sync};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::diff::{DiffViewState, RowIndex};
use crate::ui::shell::{PageState, Shell};
use crate::ui::visual::primitives::shadows;
use crate::ui::visual::{Depth, t, ty};

// ponytail: per UI thread, not per window (Rune handlers can't read layout, and the old `fresh`
// was component-local); move both into window state if two windows ever pick lines at once.
thread_local! {
    /// The keyboard pick goes to a new chat: it was started with ⇧A.
    static FRESH: Cell<bool> = const { Cell::new(false) };
    /// The window height at the last layer build (D5-R81's "in view").
    static WIN_H: Cell<f32> = const { Cell::new(f32::INFINITY) };
}

/// The hint bar, CommentComposer, ChatsPeek and the lens (not docked).
pub fn chats_layer(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>) -> El {
    if let Some([_, h]) = rune::memo::layout_size("root") {
        WIN_H.set(h);
    }
    let th = &s.threads;
    let mut layer = el().key("chat-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    if let Some(c) = &th.cursor {
        layer = layer.child(hints(c.side.is_some(), commenting(th)));
    }
    layer = layer
        .child(super::comment_composer::comment_composer(s, b))
        .child(super::peek::chats_peek(s));
    if th.expanded && th.get(th.open.as_deref()).is_some() {
        let guide = guide(&s.shell, &s.page).cloned().map(Arc::new);
        layer = layer.child(chats_lens(
            s,
            b,
            cx,
            ChatsLensOpts {
                guide,
                ..Default::default()
            },
        ));
    }
    s.actions
        .attach(layer_actions(b, crate::ui::shell::page::shows_diffs(s)));
    layer
}

/// §7.1's page keys (upstream ChatsLayer's actions): a / ⇧A / c (on a pull request) ask about the selected lines or
/// start picking them, q shows or hides the questions, Escape puts away one thing at a time; while picking, the
/// arrows move and stretch the pick, ↵ / ⇧↵ ask, Escape stops. Each runs `layer_key` with the key it stands for.
fn layer_actions(b: &Bridge<AppState>, diffs: bool) -> Vec<crate::actions::Action> {
    use crate::actions::Action;
    let action = |id: &str, label: &str, keys: &[&str], key: Key, shift: bool, picking: bool| {
        let (b, ev) = (
            b.clone(),
            KeyEvent {
                key,
                mods: rune::Mods {
                    shift,
                    ..rune::Mods::default()
                },
            },
        );
        Action::new(id, label, move |s, tx| {
            layer_key(s, &b, &ev, tx, None);
        })
        .keys(keys)
        .when(move |s| s.threads.cursor.is_some() == picking)
    };
    let text = |c: &str| Key::Text(c.into());
    fn th(s: &AppState) -> &Threads {
        &s.threads
    }
    vec![
        // asking and commenting pick lines of a diff: not where none is shown (a pull request's Overview)
        action("chats.ask", "Ask about these lines", &["a"], text("a"), false, false)
            .when(move |s| diffs && th(s).cursor.is_none()),
        action(
            "chats.chat-new",
            "Ask about these lines in a new chat",
            &["shift+a"],
            text("A"),
            true,
            false,
        )
        .when(move |s| diffs && th(s).cursor.is_none()),
        action(
            "chats.comment",
            "Comment on these lines",
            &["c"],
            text("c"),
            false,
            false,
        )
        .when(move |s| diffs && th(s).cursor.is_none() && th(s).review().is_some()),
        action(
            "chats.toggle",
            "Show or hide the questions",
            &["q"],
            text("q"),
            false,
            false,
        ),
        action(
            "chats.dismiss",
            "Put the question away",
            &["escape"],
            Key::Escape,
            false,
            false,
        )
        .when(move |s| {
            let t = th(s);
            t.cursor.is_none() && (t.composing || t.draft.is_some() || t.panel)
        }),
        action("chats.pick-down", "Next line", &["down"], Key::Down, false, true),
        action("chats.pick-up", "Previous line", &["up"], Key::Up, false, true),
        action(
            "chats.pick-stretch-down",
            "Take in the next line",
            &["shift+down"],
            Key::Down,
            true,
            true,
        ),
        action(
            "chats.pick-stretch-up",
            "Take in the previous line",
            &["shift+up"],
            Key::Up,
            true,
            true,
        ),
        action(
            "chats.pick-side",
            "The other side",
            &["left", "right"],
            Key::Left,
            false,
            true,
        ),
        action(
            "chats.pick-chat",
            "Ask about the lines picked",
            &["enter"],
            Key::Enter,
            false,
            true,
        ),
        action(
            "chats.pick-chat-new",
            "Ask about the lines picked in a new chat",
            &["shift+enter"],
            Key::Enter,
            true,
            true,
        ),
        action(
            "chats.pick-stop",
            "Stop picking lines",
            &["escape"],
            Key::Escape,
            false,
            true,
        ),
    ]
}

/// D5-R80; D1 runs it after `DiffViewState::offer_key`. True when consumed.
pub fn chats_layer_key(s: &mut AppState, b: &Bridge<AppState>, ev: &KeyEvent, tx: &mut Tx) -> bool {
    layer_key(s, b, ev, tx, None)
}

/// `chats_layer_key` over a given `RowIndex` (tests; D1 once a page exposes its host).
pub fn chats_layer_key_in(
    s: &mut AppState,
    b: &Bridge<AppState>,
    ev: &KeyEvent,
    tx: &mut Tx,
    ix: &dyn RowIndex,
) -> bool {
    layer_key(s, b, ev, tx, Some(ix))
}

fn layer_key(s: &mut AppState, b: &Bridge<AppState>, ev: &KeyEvent, tx: &mut Tx, ix: Option<&dyn RowIndex>) -> bool {
    let m = ev.mods;
    // as the actions skip it: a field (or the dock) has the focus (layers are the dispatcher's)
    let typing = tx.focused().is_some_and(crate::actions::keys::is_input);
    if m.cmd || m.ctrl || m.alt || m.logo || typing {
        return false;
    }
    let done = match ix {
        Some(ix) => keys(&mut s.threads, &s.diff, ix, guide(&s.shell, &s.page), ev, tx),
        None => {
            // the page's index borrows all of `s` (`page::diff_host`)
            let mut th = std::mem::take(&mut s.threads);
            let done = keys(&mut th, &s.diff, &*rows::index(s), guide(&s.shell, &s.page), ev, tx);
            s.threads = th;
            done
        }
    };
    if done {
        sync(s, b, tx);
    }
    done
}

/// a, c, q, and picking lines from the keyboard. ⇧A and ⇧↵ take the lines to a new chat.
fn keys(
    th: &mut Threads,
    dv: &DiffViewState,
    ix: &dyn RowIndex,
    guide: Option<&Guide>,
    ev: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    // the guide section a hunk is read in, sent along as context for the question
    let section_of = |hunk: &str| {
        let s = guide?.sections.iter().find(|s| s.hunks.iter().any(|h| h == hunk))?;
        Some(s.id.clone())
    };
    let shift = ev.mods.shift;

    if let Some(c) = th.cursor.clone() {
        match &ev.key {
            Key::Down | Key::Up => th.cursor = Some(move_cursor(dv, ix, tx, &c, ev.key == Key::Down, shift)),
            Key::Left | Key::Right => th.cursor = Some(switch_side(ix, &c)),
            Key::Enter => th.select(
                span(&c.hunk, c.anchor, c.head, c.side),
                section_of(&c.hunk),
                FRESH.get() || shift,
            ),
            Key::Escape => th.cursor = None,
            _ => return false,
        }
        return true;
    }

    match &ev.key {
        Key::Text(k) if k == "a" || k == "A" || (k == "c" && th.review().is_some()) => {
            // on a pull request, a asks the agent and c comments
            if th.review().is_some() {
                th.set_intent(if k == "c" { Intent::Comment } else { Intent::Ask });
            }
            FRESH.set(k == "A");
            if let Some((picked, _)) = ix.selected_span(None) {
                let section = section_of(&picked.hunk);
                th.select(picked, section, FRESH.get());
                tx.clear_text_selection();
            } else {
                th.cursor = start_cursor(ix, WIN_H.get());
            }
        }
        Key::Text(k) if k == "q" => {
            if th.panel {
                th.close();
            } else {
                th.show();
            }
        }
        Key::Escape if th.composing => th.composing = false,
        Key::Escape if th.draft.is_some() => th.put_away(),
        Key::Escape if th.panel => th.close(),
        _ => return false,
    }
    true
}

fn commenting(th: &Threads) -> bool {
    th.review().is_some() && th.intent == Intent::Comment
}

/// The guide being read, when the guide view is open.
fn guide<'a>(shell: &Shell, page: &'a PageState) -> Option<&'a Guide> {
    (shell.location().param("view") == "guide").then_some(page.diff.payload.guide.as_ref())?
}

/// §7.1: picking lines from the keyboard, what the keys do meanwhile.
fn hints(split: bool, comment: bool) -> El {
    let t = t();
    let mut items: Vec<(&[&str], &str)> = vec![(&["↑", "↓"], " line"), (&["⇧", "↑", "↓"], " more lines")];
    if split {
        items.push((&["←", "→"], " other side"));
    }
    items.push((&["↵"], if comment { " comment" } else { " ask" }));
    if !comment {
        items.push((&["⇧", "↵"], " new chat"));
    }
    items.push((&["esc"], " cancel"));
    let kbd = TextStyle::new(10.5, 400.0).mono();
    let bar = row()
        .key("chat-hints")
        .role("status")
        .items_center()
        .gap(12.0)
        .radius(t.radius * 1.25)
        .border(1.0, t.line)
        .fill(t.surface)
        .px(12.0)
        .py(8.0)
        .children(items.into_iter().enumerate().map(|(i, (keys, label))| {
            row()
                .key(format!("chat-hints/{i}"))
                .label(format!("{}{label}", keys.concat()))
                .items_center()
                .children(keys.iter().map(|k| text(*k).font(kbd).color(t.fg).mr(2.0)))
                .child(text(label).font(ty::UI).color(t.muted))
        }));
    row()
        .pin(Some(0.0), None, Some(0.0), Some(16.0))
        .justify_center()
        .inert()
        .child(shadows(bar, t.shadow(Depth::Float)))
}
