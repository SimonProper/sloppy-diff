//! owner: D5-WP9 — 50 §3.2, §7.6: Editor, ChatField
//! The frozen field API that D7 and D8 consume: the state, the rich `editor` and the framed `chat_field`.
//!
//! The state lives in the owner's state; the views get it twice: `st` to read it while building, and `lens` for
//! handlers to reach it again (a closure, so a field can sit in a map: `move |s| s.pr.fields.get_mut(&k).unwrap()`).

use std::rc::Rc;

use rune::{El, Key, KeyEvent, RichStyle, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use sloppy_chat::{Mention, MentionKind};

use super::adapter::{KeyOut, LineMap};
use super::doc::Doc;
use super::markdown::serialize;
use super::mentions::MentionMenu;
use super::vim::{Mode, Vim};
use crate::AppState;
use crate::ui::chat::composer;
use crate::ui::visual::primitives::popover::{PopoverProps, PopoverSide, popover};
use crate::ui::visual::primitives::{auto_grow, depth};
use crate::ui::visual::{Depth, Icon, Radius, Spinner, alpha, icon, mix_oklab, spinner, t, ty};

/// One rich field: the `Doc` (source of truth), its `TextEdit` projection and what TextEdit can't hold.
#[derive(Clone, Default)]
pub struct EditorState {
    pub doc: Doc,
    pub edit: TextEdit,
    pub map: LineMap,
    pub vim: Vim,
    pub mention: MentionMenu,
    /// `focus()` was called, or autofocus applied: the field takes the focus on the next frame (D5-R122)
    pub focus_requested: bool,
}

impl EditorState {
    /// A field holding `md`, cursor at the end.
    pub fn new(md: &str) -> EditorState {
        let mut s = EditorState::default();
        s.set_value(md);
        s
    }

    /// The field's markdown (`serialize(doc)`).
    pub fn value(&self) -> String {
        serialize(&self.doc)
    }

    /// D5-R121: replace the whole doc with `parse(md)`, cursor at the end, vim back to insert mode.
    pub fn set_value(&mut self, md: &str) {
        self.load(md);
        self.set_vim(self.vim.on);
    }

    /// `{on, mode: Insert}`.
    pub fn set_vim(&mut self, on: bool) {
        self.vim = Vim {
            on,
            mode: Mode::Insert,
            anchor: 0,
        };
    }

    /// Focus the field on the next frame (the runtime focuses a field whose model asks for it).
    pub fn focus(&mut self) {
        self.focus_requested = true;
        self.edit.focused = true;
    }
}

/// Props of the old `Editor.svelte`.
#[derive(Default)]
pub struct EditorOpts {
    /// the field is keyed `{key}#field` (empty = `editor`); the chat panel passes `chat-dock/<thread>`
    pub key: String,
    /// also the accessible label (D5-R122)
    pub placeholder: String,
    /// lines tall with nothing typed (0 = 1)
    pub rows: usize,
    /// the fence language for ```` ``` ```` rules and `suggestion` blocks (D5-R113, R114, R117)
    pub language: Option<String>,
    /// `@` offers people too, not only files (D5-R119)
    pub people: bool,
    /// what a `/` offers of `s.agents.commands`
    pub commands: Commands,
    /// the box the field sits in, which its `@` and `/` menu opens over; none, it hangs under the field
    pub frame: Option<Frame>,
    pub autofocus: bool,
    /// ⌘↵, with `value()`
    pub on_send: Option<Rc<dyn Fn(&mut AppState, &mut Tx, String)>>,
    /// an unhandled ⇥ (D5-R114); true = consumed
    pub on_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    /// an unhandled ⇧⇥; the key is consumed either way
    pub on_shift_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    /// Esc after the mention menu and vim (D5-R120 step 3)
    pub on_escape: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    /// after each typed change, with `value()` (D5-R121: the old bound `value`); never for `set_value`
    pub on_change: Option<Rc<dyn Fn(&mut AppState, &mut Tx, String)>>,
    /// a paste, before it's text; true = taken (an image)
    pub on_paste: Option<Paste>,
}

/// A field's `on_paste`.
pub type Paste = Rc<dyn Fn(&mut AppState, &rune::ClipboardContent, &mut Tx) -> bool>;

/// The box around a field (a composer's card, a comment's box): its `@` and `/` menu opens over it, as wide and as
/// round.
#[derive(Clone, Debug)]
pub struct Frame {
    /// the box's, an ancestor of the field
    pub key: String,
    pub radius: f32,
}

/// What a field's `/` offers.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Commands {
    #[default]
    None,
    /// an agent's: Claude Code's own commands at a message's start, skills anywhere
    All,
    /// a chat's: its first message goes after the diff's context, where a command never runs
    Skills,
}

type Lens = Rc<dyn for<'a> Fn(&'a mut AppState) -> &'a mut EditorState>;
type Notify = Option<Rc<dyn Fn(&mut AppState, &mut Tx, String)>>;

/// The field's key: `{key}#field` (`editor#field` by default), so `ui::shell::keys::typing` keeps the app's
/// keys away while it is focused (02 §4.4).
fn field_key(key: &str) -> String {
    format!("{}#field", if key.is_empty() { "editor" } else { key })
}

fn edit_lens(l: Lens) -> impl for<'a> Fn(&'a mut AppState) -> &'a mut TextEdit + 'static {
    move |s| &mut l(s).edit
}

fn notify(f: &Notify, s: &mut AppState, tx: &mut Tx, l: &Lens) {
    if let Some(f) = f {
        let v = l(s).value();
        f(s, tx, v);
    }
}

/// The field's handlers.
struct Keys {
    lens: Lens,
    language: Option<String>,
    people: bool,
    commands: Commands,
    on_send: Notify,
    on_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    on_shift_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    on_escape: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    on_change: Notify,
    on_paste: Option<Paste>,
}

impl Keys {
    /// D5-R120's order: the mention menu, vim, Esc, then the keymap (D5-R114) before TextEdit's own.
    fn key(&self, s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
        self.refresh(s);
        let l = &self.lens;
        let st = l(s);
        if st.edit.preedit.is_none()
            && let Some(at) = st.open_mention()
        {
            let m = ev.mods;
            let bare = !m.cmd && !m.alt && !m.ctrl && !m.shift;
            let n = st.mention.items.len();
            match ev.key {
                Key::Up | Key::Down if bare => {
                    st.mention.step(n, ev.key == Key::Down);
                    // the commands' list is longer than the menu: keep the picked row in it
                    tx.scroll_into_view(format!("mention/{}", st.mention.picked));
                    return true;
                }
                Key::Escape => {
                    st.mention.dismiss(&at);
                    return true;
                }
                Key::Enter if !m.cmd && !m.ctrl => {}
                Key::Tab if bare => {}
                _ => return self.keymap(s, ev, tx),
            }
            let item = st.mention.items[st.mention.picked.min(n - 1)].clone();
            self.pick(s, tx, at.from, &item);
            return true;
        }
        // HOOK(D5-WP10): vim (50 §6.11, D5-R120 step 2) runs here, before Esc and the keymap.
        if ev.key == Key::Escape && st.edit.preedit.is_none() {
            let Some(f) = &self.on_escape else { return false };
            f(s, tx);
            return true;
        }
        self.keymap(s, ev, tx)
    }

    /// The menu's items for the caret's `@`, from the page's candidates.
    fn refresh(&self, s: &mut AppState) {
        let all = s.threads.mentionable.clone();
        let mut commands = match self.commands {
            Commands::None => vec![],
            _ => s.agents.commands.current.clone().unwrap_or_default(),
        };
        if self.commands == Commands::Skills {
            commands.retain(|c| !c.builtin);
        }
        (self.lens)(s).refresh_mention(&all, self.people, &commands);
    }

    /// A mention picked by key or click: its pill in, the field focused.
    fn pick(&self, s: &mut AppState, tx: &mut Tx, from: usize, item: &Mention) {
        let st = (self.lens)(s);
        st.insert_mention(from, item);
        st.edit.focused = true;
        self.refresh(s);
        notify(&self.on_change, s, tx, &self.lens);
    }

    fn keymap(&self, s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let l = &self.lens;
        match l(s).key(ev, self.language.as_deref()) {
            KeyOut::Pass => false,
            KeyOut::Consumed => true,
            KeyOut::Changed => {
                self.refresh(s);
                notify(&self.on_change, s, tx, l);
                true
            }
            KeyOut::Send => {
                notify(&self.on_send, s, tx, l);
                true
            }
            KeyOut::Tab => {
                // unhandled, ⇥ still never reaches TextEdit (its own list indent)
                if let Some(f) = &self.on_tab {
                    f(s, tx);
                }
                true
            }
            KeyOut::ShiftTab => {
                if let Some(f) = &self.on_shift_tab {
                    f(s, tx);
                }
                true
            }
            KeyOut::Copy(text, cut) => {
                tx.copy(text);
                s.diff.clear_last_copy();
                if cut {
                    self.refresh(s);
                    notify(&self.on_change, s, tx, l);
                }
                true
            }
        }
    }

    /// The field changed its own text (D5-R106).
    fn changed(&self, s: &mut AppState, tx: &mut Tx) {
        (self.lens)(s).changed(self.language.as_deref());
        self.refresh(s);
        notify(&self.on_change, s, tx, &self.lens);
    }

    /// D5-R116; ⇧ makes it a plain paste.
    fn paste(&self, s: &mut AppState, content: &rune::ClipboardContent, tx: &mut Tx) -> bool {
        if self.on_paste.as_ref().is_some_and(|f| f(s, content, tx)) {
            return true;
        }
        let copy = s.diff.last_copy().map(|c| (c.text.clone(), c.path.clone()));
        let st = (self.lens)(s);
        let before = st.edit.text.clone();
        let last = copy.as_ref().map(|(t, p)| (t.as_str(), p.as_str()));
        st.paste_text(content.text(), tx.mods().shift, last);
        let same = st.edit.text == before;
        self.refresh(s);
        // a changed text reports through on_input_change; a link over a selection changes marks only
        if same {
            notify(&self.on_change, s, tx, &self.lens);
        }
        true
    }
}

/// The rich markdown field (50 §6.10, §7.6).
pub fn editor(
    st: &EditorState,
    lens: impl for<'a> Fn(&'a mut AppState) -> &'a mut EditorState + 'static,
    o: EditorOpts,
) -> El {
    let lens: Lens = Rc::new(lens);
    let th = t();
    let key = field_key(&o.key);
    let people = o.people;
    let frame = o.frame;
    let spans = st.decorations(o.language.as_deref());
    let keys = Rc::new(Keys {
        lens: lens.clone(),
        language: o.language,
        people,
        commands: o.commands,
        on_send: o.on_send,
        on_tab: o.on_tab,
        on_shift_tab: o.on_shift_tab,
        on_escape: o.on_escape,
        on_change: o.on_change,
        on_paste: o.on_paste,
    });
    let (k1, k2, k3) = (keys.clone(), keys.clone(), keys.clone());
    let mut input = text_input(&st.edit, TextStyle::new(13.5, 400.0).lh(22.0))
        .key(key.clone())
        .w_full()
        .color(th.fg)
        .label(o.placeholder.clone())
        .placeholder(o.placeholder, alpha(th.fg, 50.0))
        .caret(th.fg, th.selection)
        .rich_style(RichStyle {
            link: th.accent,
            code_fg: None,
            code_bg: th.subtle,
            code_block_bg: th.subtle,
            quote_bar: th.line,
            marker: Some(th.muted),
        })
        .pill_colors(th.subtle, Some(th.fg))
        .spans(spans)
        .on_edit(edit_lens(lens.clone()))
        .on_input_change(move |s: &mut AppState, tx: &mut Tx| k1.changed(s, tx))
        .on_input_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| k2.key(s, ev, tx))
        .on_input_paste(move |s: &mut AppState, c: &rune::ClipboardContent, tx: &mut Tx| k3.paste(s, c, tx));
    if o.autofocus && !st.focus_requested {
        // D5-R122: once per field, on its first layout
        let l = lens.clone();
        input = input.on_layout(move |s: &mut AppState, _| {
            let st = l(s);
            if !st.focus_requested {
                st.focus();
            }
        });
    }
    // `rows` lines of 22 tall, growing to 480 (the old min(50vh, 480): Rune has no viewport units here), then
    // scrolling
    let out = col()
        .w_full()
        .min_w(0.0)
        .child(auto_grow(&key, input, o.rows.max(1) as f32 * 22.0, 480.0));
    // built closed too: a popover forgets itself when it's built closed, and would stay in the overlay layer
    let open = st.open_mention().filter(|_| st.edit.focused).map(|at| {
        let items = st.mention.items.clone();
        (st.mention.picked.min(items.len() - 1), at.from, items)
    });
    out.child(mention_menu(&key, frame, open, keys))
}

/// The `@` and `/` popup (50 §7.6), a `popover`: in the window's overlay layer, so nothing after the field draws
/// over it and no panel around it clips it. Rune can't give the `@`'s rect: it opens over the field's `frame`, as
/// wide and as round, flipping under it when there's no room; without one it hangs under the field.
fn mention_menu(
    field: &str,
    frame: Option<Frame>,
    open: Option<(usize, usize, Vec<Mention>)>,
    keys: Rc<Keys>,
) -> El {
    let th = t();
    let is_open = open.is_some();
    let (picked, from, items) = open.unwrap_or_default();
    // Shaped as the box it opens over: its radius, and rows as pills concentric with its corners (24 pt ones
    // `INSET` in, as a composer card's pickers)
    let (radius, inset, row_radius, row_px) = match &frame {
        Some(f) => {
            let inset = (f.radius - 12.0).max(4.0);
            (f.radius, inset, f.radius - inset, 10.0)
        }
        None => (8.0, 4.0, 6.0, 8.0),
    };
    let rows = items.into_iter().enumerate().map(|(i, m)| {
        let on = i == picked;
        let label = text(m.label.clone())
            .key(format!("mention/{i}/name"))
            .font(if m.kind == MentionKind::Person {
                ty::ROW
            } else {
                TextStyle::new(12.5, 400.0).mono()
            })
            .color(if on { th.fg } else { th.muted });
        // A command's name can be a plugin's and long: cut at 260, so its description keeps some room. The
        // cut is the box's, which doesn't shrink: a truncated text does, and next to a long description it
        // gave up its whole width.
        let label = match m.kind {
            MentionKind::Command => row().max_w(260.0).child(label.truncate()),
            _ => label,
        };
        let detail = m
            .detail
            .clone()
            .map(|d| match m.kind {
                MentionKind::Command => text(d).font(ty::META),
                _ => text(d).font(ty::META.mono()),
            })
            .map(|d| d.color(th.faint).truncate().shrink());
        let (hover, press) = (keys.lens.clone(), keys.clone());
        let insert = m.clone();
        row()
            .key(format!("mention/{i}"))
            .label(m.text.clone())
            .gap(6.0)
            .center_y()
            .radius(row_radius)
            .px(row_px)
            .py(4.0)
            .fill(if on { th.subtle } else { rune::Color::TRANSPARENT })
            .child(label)
            .children(detail)
            .on_hover(move |s: &mut AppState| hover(s).mention.picked = i)
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| press.pick(s, tx, from, &insert))
    });
    let lens = keys.lens.clone();
    // a press outside it, or Esc through the popover stack: as Esc in the field
    let set_open = Rc::new(move |s: &mut AppState, _: &mut Tx, open: bool| {
        let st = lens(s);
        if !open && let Some(at) = st.open_mention() {
            st.mention.dismiss(&at);
        }
    });
    let mut p = PopoverProps::new(format!("{}/mention", field.trim_end_matches("#field")), is_open, set_open);
    // typed into: the field keeps the focus with the pointer on the menu
    p.keeps_focus = true;
    p.panel = depth(
        el().radius(radius).border(1.0, th.line).fill(th.surface).padding(inset),
        Depth::Float,
    );
    match frame {
        Some(f) => {
            p.anchor = Some(f.key);
            p.side = PopoverSide::Top;
            p.match_width = true;
        }
        None => {
            p.anchor = Some(field.to_string());
            p.panel = p.panel.w(288.0);
            p.offset = 4.0;
        }
    }
    popover(p, |_| el(), || {
        // about 9 rows, then it scrolls
        col()
            .key("mention/list")
            .w_full()
            .max_h(240.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .children(rows)
    })
}

/// Props of the old `ChatField.svelte` (50 §7.6).
#[derive(Default)]
pub struct ChatFieldOpts {
    /// as `EditorOpts::key`
    pub key: String,
    pub placeholder: String,
    /// `[empty, typed]`: the hint shown with nothing typed, and with something typed
    pub hints: [String; 2],
    /// the context chip
    pub context: Option<String>,
    pub language: Option<String>,
    pub busy: bool,
    /// the send button's name; None = `Ask`
    pub action: Option<String>,
    pub people: bool,
    /// as `EditorOpts::commands`
    pub commands: Commands,
    pub autofocus: bool,
    /// no frame (transparent border)
    pub bare: bool,
    /// bare, the box it sits in (a composer's card, `composer::frame`), for its menu to open over
    pub frame: Option<Frame>,
    /// in the row, after the context chip
    pub trailing: Option<El>,
    /// at the row's start: the pickers of how it's answered
    pub below: Option<El>,
    /// 11 px `faint`, before the hint: what the conversation holds and has cost
    pub spent: Option<String>,
    /// ⌘↵ or the button, with `value().trim()`
    pub on_send: Option<Rc<dyn Fn(&mut AppState, &mut Tx, String)>>,
    pub on_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    /// an unhandled ⇧⇥; the key is consumed either way
    pub on_shift_tab: Option<Rc<dyn Fn(&mut AppState, &mut Tx) -> bool>>,
    pub on_escape: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    /// Some = the button stops (`Stop  ⌘.`)
    pub on_stop: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    /// as `EditorOpts::on_change`
    pub on_change: Option<Rc<dyn Fn(&mut AppState, &mut Tx, String)>>,
    /// as `EditorOpts::on_paste`
    pub on_paste: Option<Paste>,
    /// images wait in it: it sends with nothing typed too
    pub attached: bool,
}

/// The framed field with its hint row and send button (50 §7.6).
pub fn chat_field(
    st: &EditorState,
    lens: impl for<'a> Fn(&'a mut AppState) -> &'a mut EditorState + 'static,
    o: ChatFieldOpts,
) -> El {
    let th = t();
    let lens: Lens = Rc::new(lens);
    let attached = o.attached;
    let typed = attached || !st.value().trim().is_empty();
    let busy = o.busy;
    // ⌘↵ and the button send only something typed (or images), trimmed, and not while a question is on its way
    let send = o.on_send.map(|f| -> Rc<dyn Fn(&mut AppState, &mut Tx, String)> {
        Rc::new(move |s, tx, v: String| {
            if (attached || !v.trim().is_empty()) && !busy {
                f(s, tx, v.trim().to_string());
            }
        })
    });
    let l = lens.clone();
    // framed, the field's own box
    let own = format!("{}/box", field_key(&o.key));
    let radius = (th.radius(Radius::Xxl) - 8.0).max(0.0);
    let frame = match o.bare {
        true => o.frame,
        false => Some(Frame {
            key: own.clone(),
            radius,
        }),
    };
    let field = editor(
        st,
        move |s| l(s),
        EditorOpts {
            key: o.key,
            placeholder: o.placeholder,
            // a composer's card: room to write in before anything's typed, and still much wider than tall
            rows: if o.bare { composer::ROWS } else { 1 },
            language: o.language,
            people: o.people,
            commands: o.commands,
            frame,
            autofocus: o.autofocus,
            on_send: send.clone(),
            on_tab: o.on_tab,
            on_shift_tab: o.on_shift_tab,
            on_escape: o.on_escape,
            on_change: o.on_change,
            on_paste: o.on_paste,
        },
    );
    let stop = o.on_stop;
    let hint = match &stop {
        Some(_) => "⌘. to stop".to_string(),
        None => o.hints[usize::from(typed)].clone(),
    };
    let action = o.action.unwrap_or_else(|| "Ask".into());
    let active = typed || stop.is_some();
    let glyph = if stop.is_some() {
        icon(Icon::Stop, 10.0, th.surface)
    } else if busy {
        spinner(Spinner::OnSolid, 12.0)
    } else {
        icon(Icon::ArrowUp, 12.0, if active { th.surface } else { th.muted })
    };
    let (label, title) = match &stop {
        Some(_) => ("Stop".to_string(), "Stop  ⌘.".to_string()),
        None => (action.clone(), format!("{action}  ⌘↵")),
    };
    let disabled = stop.is_none() && (!typed || busy);
    let mut button = el()
        .key("chat-field/send")
        .role("button")
        .label(label)
        .description(title)
        .size(24.0, 24.0)
        .radius(12.0)
        .center()
        .fill(if active { th.ink } else { th.subtle })
        .child(glyph)
        .disabled(disabled);
    if disabled {
        button = button.inert();
    } else if let Some(stop) = stop {
        button = button.on_press_tx(move |s: &mut AppState, tx: &mut Tx| stop(s, tx));
    } else if let Some(send) = send {
        button = button.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            let v = lens(s).value();
            send(s, tx, v);
        });
    }
    let context = o.context.map(|c| {
        text(c)
            .font(ty::META.mono().lh(20.0))
            .color(th.muted)
            .truncate()
            .shrink()
            .min_w(0.0)
            .fill(th.subtle)
            .radius(6.0)
            .px(6.0)
    });
    let spent = o.spent.map(|spent| {
        text(spent)
            .key("chat-field/spent")
            .font(ty::META.features(ty::TNUM))
            .color(th.faint)
            .help("What this conversation holds and has cost so far")
    });
    // one row under the text, so the send button is in the card's corner whatever else the row holds. What's
    // left of the hint takes the room the button leaves and wraps in it: in a narrow card (an agent docked beside
    // a diff) the pickers and the token count ran on past its edge, the button with them.
    let lead = row()
        .key("chat-field/lead")
        .grow(1.0)
        .min_w(0.0)
        .flex_wrap()
        .gap(8.0)
        .center_y()
        .children(o.below.map(El::shrink))
        .children(context)
        .children(o.trailing)
        .child(el().grow(1.0))
        .children(spent);
    let bar = row()
        .min_h(24.0)
        .gap(8.0)
        // wrapped, the hint and the button stay on the last line, in the corner
        .items_end()
        .child(lead)
        // keyed: a trailing button coming or going would renumber it, and it would fade out and in
        .child(
            row()
                .h(24.0)
                .center_y()
                .child(text(hint).key("chat-field/hint").font(ty::META).color(th.muted)),
        )
        .child(button);
    let border = if o.bare {
        rune::Color::TRANSPARENT
    } else if st.edit.focused {
        mix_oklab(th.fg, 26.0, th.line)
    } else {
        mix_oklab(th.fg, 12.0, th.line)
    };
    // bare, the card around it sets the inset (`composer::INSET`). The text sits `TEXT_INDENT` further in: its
    // line box has ~6 px of air over the capitals and none beside them, so flush it looks lower than it is far in
    if o.bare {
        return col()
            .w_full()
            .gap(8.0)
            .child(col().w_full().px(composer::TEXT_INDENT).child(field))
            .child(bar);
    }
    col()
        .key(own)
        .w_full()
        .gap(8.0)
        .child(field)
        .child(bar)
        .radius(radius)
        .pt(10.0)
        .pr(8.0)
        .pb(8.0)
        .pl(12.0)
        .border(1.0, border)
        .fill(mix_oklab(th.fg, 3.0, th.surface))
}
