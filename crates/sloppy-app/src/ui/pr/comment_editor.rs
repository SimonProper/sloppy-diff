//! owner: D7-WP8 — 70 §7.8: CommentEditor

use std::rc::Rc;

use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, el, row, text, text_input};

use crate::AppState;
use crate::ui::chat::{EditorOpts, EditorState, editor, lossless};
use crate::ui::visual::primitives::auto_grow;
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::{Look, Radius, Size, Variant, button, t, ty};

/// What a CommentEditor edits: the rich field when D5's `lossless(body)` holds, else a plain one, so a body the
/// rich field can't round-trip is never rewritten by opening it.
#[derive(Clone)]
pub enum Text {
    Rich(EditorState),
    Plain(TextEdit),
}

impl Text {
    /// Holding `body`; `focus` takes the focus on the next frame.
    pub fn new(body: &str, focus: bool) -> Text {
        if lossless(body) {
            let mut st = EditorState::new(body);
            if focus {
                st.focus();
            }
            Text::Rich(st)
        } else {
            let mut edit = TextEdit::new(body);
            edit.focused = focus;
            Text::Plain(edit)
        }
    }

    pub fn value(&self) -> String {
        match self {
            Text::Rich(st) => st.value(),
            Text::Plain(edit) => edit.text.clone(),
        }
    }
}

pub type TextLens = Rc<dyn for<'a> Fn(&'a mut AppState) -> &'a mut Text>;
type Save = Rc<dyn Fn(&mut AppState, &mut Tx, String)>;
type Cancel = Rc<dyn Fn(&mut AppState, &mut Tx)>;

pub struct EditorProps {
    /// keys the field (`{key}#field`) and the buttons
    pub key: String,
    pub failure: Option<String>,
    /// "Save"
    pub action: String,
    /// "Cancel"
    pub cancel: String,
    /// with the trimmed text, only when something is typed
    pub on_save: Save,
    pub on_cancel: Cancel,
}

impl EditorProps {
    pub fn new(key: impl Into<String>, on_save: Save, on_cancel: Cancel) -> EditorProps {
        EditorProps {
            key: key.into(),
            failure: None,
            action: "Save".into(),
            cancel: "Cancel".into(),
            on_save,
            on_cancel,
        }
    }
}

const FONT: TextStyle = TextStyle::new(12.5, 400.0).lh(12.5 * ty::LEADING_RELAXED);

/// 70 §7.8.
pub fn comment_editor(st: &Text, lens: TextLens, p: EditorProps) -> El {
    let th = t();
    let typed = !st.value().trim().is_empty();
    let save = {
        let (lens, on_save) = (lens.clone(), p.on_save.clone());
        move |s: &mut AppState, tx: &mut Tx| {
            let v = lens(s).value().trim().to_string();
            if !v.is_empty() {
                on_save(s, tx, v);
            }
        }
    };
    let save = Rc::new(save);
    let field = match st {
        Text::Rich(rich) => {
            let l = lens.clone();
            let (send, cancel) = (save.clone(), p.on_cancel.clone());
            editor(
                rich,
                move |s| match l(s) {
                    Text::Rich(st) => st,
                    Text::Plain(_) => unreachable!("a field keeps its kind"),
                },
                EditorOpts {
                    key: p.key.clone(),
                    placeholder: "Comment".into(),
                    people: true,
                    autofocus: true,
                    on_send: Some(Rc::new(move |s: &mut AppState, tx: &mut Tx, _| send(s, tx))),
                    on_escape: Some(Rc::new(move |s: &mut AppState, tx: &mut Tx| cancel(s, tx))),
                    ..Default::default()
                },
            )
        }
        Text::Plain(edit) => {
            let l = lens.clone();
            let (send, cancel) = (save.clone(), p.on_cancel.clone());
            let border = if edit.focused { th.muted } else { th.line };
            let input = text_input(edit, FONT)
                .key(format!("{}#field", p.key))
                .w_full()
                .color(th.fg)
                .label("Comment")
                .caret(th.fg, th.selection)
                .on_edit(move |s: &mut AppState| match l(s) {
                    Text::Plain(edit) => edit,
                    Text::Rich(st) => &mut st.edit,
                })
                .on_input_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                    Key::Enter if ev.mods.cmd || ev.mods.ctrl => {
                        send(s, tx);
                        true
                    }
                    // consumed, so the card or lens doesn't close too
                    Key::Escape => {
                        cancel(s, tx);
                        true
                    }
                    _ => false,
                });
            // two rows at least, growing to 200 px, then scrolling
            el().w_full()
                .radius(th.radius(Radius::Md))
                .border(1.0, border)
                .fill(th.surface)
                .px(8.0)
                .py(6.0)
                .child(auto_grow(
                    &format!("{}#field", p.key),
                    input,
                    2.0 * FONT.line_px(),
                    200.0,
                ))
        }
    };
    let action = p.action.clone();
    let hint = match &p.failure {
        Some(f) => text(f.clone())
            .font(ty::SMALL)
            .color(th.del)
            .wrap()
            .grow(1.0)
            .min_w(0.0),
        None => text(format!(
            "⌘↵ to {}, esc to {}",
            action.to_lowercase(),
            p.cancel.to_lowercase()
        ))
        .font(ty::SMALL)
        .color(th.faint)
        .grow(1.0)
        .min_w(0.0),
    };
    let cancel = p.on_cancel.clone();
    let look = Look {
        variant: Variant::Solid,
        size: Size::Xs,
        ..Default::default()
    };
    let save_button = disabled(
        button(look)
            .key(format!("{}/save", p.key))
            .child(look.label(action))
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| save(s, tx)),
        !typed,
    );
    rune::col().w_full().gap(8.0).child(field).child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(hint)
            .child(
                text(p.cancel.clone())
                    .key(format!("{}/cancel", p.key))
                    .font(ty::SMALL)
                    .color(th.muted)
                    .role("button")
                    .focusable(true)
                    .on_press_tx(move |s: &mut AppState, tx: &mut Tx| cancel(s, tx)),
            )
            .child(save_button),
    )
}
