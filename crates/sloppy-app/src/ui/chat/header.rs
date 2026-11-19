//! owner: D5-WP6 — 50 §7.10: ChatHeader
//! Element keys under the `key` prefix: `{key}/header`, and `{key}/header/{back,reveal,expand,close}`
//! for its buttons (02 §4.4: the chat dock passes `chat-dock/<thread>`).

use std::rc::Rc;

use rune::{El, TextStyle, Tx, col, el, row, text};

use crate::AppState;
use crate::ui::visual::icons::{Icon, icon_sw};
use crate::ui::visual::primitives::depth;
use crate::ui::visual::theme::{Depth, Radius};
use crate::ui::visual::type_ as ty;
use crate::ui::visual::{Look, Variant, button, button_look, t};

/// The expand button: a link when `href` is Some, else a button running `on`.
#[derive(Default)]
pub struct Expand {
    pub title: String,
    pub on: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    pub href: Option<String>,
}

pub struct ChatHeader {
    /// prefix of every element key (default `chat`); unique per mounted header
    pub key: String,
    pub title: String,
    pub detail: String,
    /// Some = the title is a reveal button titled `reveal_title`
    pub on_reveal: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    pub reveal_title: String,
    pub on_back: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    pub on_close: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    pub expand: Option<Expand>,
    /// in place of the title
    pub children: Vec<El>,
    pub actions: Vec<El>,
}

impl Default for ChatHeader {
    fn default() -> ChatHeader {
        ChatHeader {
            key: "chat".into(),
            title: String::new(),
            detail: String::new(),
            on_reveal: None,
            reveal_title: String::new(),
            on_back: None,
            on_close: None,
            expand: None,
            children: Vec::new(),
            actions: Vec::new(),
        }
    }
}

type On = Rc<dyn Fn(&mut AppState, &mut Tx)>;

const GHOST: Look = Look {
    variant: Variant::Ghost,
    size: crate::ui::visual::Size::Md,
    icon: true,
    pressed: false,
};

/// A ghost icon button keyed `key`, with its tooltip and accessible label, running `on`.
pub(crate) fn icon_button(key: String, glyph: Icon, sw: f32, title: &str, label: &str, on: Option<On>) -> El {
    let b = button(GHOST)
        .key(key)
        .label(label)
        .help(title)
        .child(icon_sw(glyph, 14.0, GHOST.fg(), sw).group_color(t().fg));
    match on {
        Some(on) => b.on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx)),
        None => b,
    }
}

pub fn chat_header(p: ChatHeader) -> El {
    let t = t();
    let k = |name: &str| format!("{}/header{name}", p.key);
    let heading = |title: &str, detail: &str| {
        let c = col().min_w(0.0).shrink().items_start().child(
            text(title)
                .font(
                    TextStyle {
                        weight: 500.0,
                        ..ty::UI
                    }
                    .lh(16.0),
                )
                .color(t.fg)
                .truncate()
                .help(title),
        );
        if detail.is_empty() {
            return c;
        }
        c.child(
            text(detail)
                .font(ty::META.lh(16.0).features(ty::TNUM))
                .color(t.muted)
                .truncate(),
        )
    };

    let mut bar = row().h(43.0).w_full().items_center().gap(8.0).px(12.0);
    if p.on_back.is_some() {
        let back = icon_button(
            k("/back"),
            Icon::ChevronLeft,
            1.75,
            "All conversations",
            "Back to all conversations",
            p.on_back,
        );
        bar = bar.child(back.ml(-6.0));
    }
    bar = if !p.children.is_empty() {
        bar.child(row().items_center().gap(8.0).min_w(0.0).shrink().children(p.children))
    } else if let Some(on) = p.on_reveal {
        bar.child(
            row()
                .key(k("/reveal"))
                .role("button")
                .focusable(true)
                .ml(-6.0)
                .min_w(0.0)
                .shrink()
                .radius(t.radius(Radius::Md))
                .px(6.0)
                .py(2.0)
                .hover(t.subtle)
                .help(p.reveal_title)
                .child(heading(&p.title, &p.detail))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx)),
        )
    } else {
        bar.child(heading(&p.title, &p.detail))
    };
    bar = bar.child(el().grow(1.0)).children(p.actions);
    if let Some(x) = p.expand {
        let b = match x.href {
            // El::href opens URLs with a scheme; in-app routes pass `on` (gaps/D5-WP6.md)
            Some(href) => button_look(GHOST, row()).key(k("/expand")).href(href),
            None => button(GHOST).key(k("/expand")),
        };
        let b = b
            .label(x.title.clone())
            .help(x.title)
            .child(GHOST.icon(Icon::Expand, 14.0));
        bar = bar.child(match x.on {
            Some(on) if b.link_url().is_none() => b.on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx)),
            _ => b,
        });
    }
    if p.on_close.is_some() {
        bar = bar.child(icon_button(
            k("/close"),
            Icon::Close,
            1.5,
            "Close  esc",
            "Close the agent panel",
            p.on_close,
        ));
    }

    depth(col().key(k("")).h(44.0).w_full(), Depth::Strip)
        .child(bar)
        .child(el().h(1.0).w_full().fill(t.line).a11y_hidden())
}
