//! owner: D5-WP6 — 50 §7.10: chat Composer
//! Element keys under the `key` prefix: `{key}/composer` (the column, when on) and `{key}/composer/card` (the old
//! `data-chat-field`). The field passed in keys itself `…#field` (02 §4.4).

use std::rc::Rc;

use rune::{El, KeyEvent, Tx, col, row, text};

use crate::AppState;
use crate::ui::chat::images::{Bag, drop_target};
use crate::ui::chat::editor::field::Frame;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::theme::Depth;
use crate::ui::visual::type_ as ty;
use crate::ui::visual::{space, t};

/// 36.png: a composer card's one inset, from its edge to the field, the send button and the pickers alike (a bare
/// `chat_field` brings no padding of its own).
pub const INSET: f32 = 3.0 * space::UNIT;
/// How much further in than `INSET` a bare `chat_field` puts its text, left and right.
pub const TEXT_INDENT: f32 = 4.0;
/// The lines a bare `chat_field` is tall with nothing typed: the card 122 tall, about 5:1 at the new session's 648
/// and 3:1 docked.
pub const ROWS: usize = 3;
/// Concentric with the 24 px pills `INSET` inside it.
pub const RADIUS: f32 = INSET + 12.0;

/// The card of the composer keyed `key`, for a bare `chat_field` in it: its menu opens over the card.
pub fn frame(key: &str) -> Frame {
    Frame {
        key: format!("{key}/composer/card"),
        radius: RADIUS,
    }
}

pub struct Composer {
    /// prefix of every element key (default `chat`); unique per mounted composer
    pub key: String,
    /// the field
    pub children: Vec<El>,
    pub above: Option<El>,
    pub error: Option<String>,
    pub notices: Vec<El>,
    /// the centred 768 column wrapper (default true)
    pub column: bool,
    /// true = consumed
    pub on_key: Option<Rc<dyn Fn(&mut AppState, &KeyEvent, &mut Tx) -> bool>>,
    /// image files dropped on the card go to this field's; true = a drag of them is over it
    pub drop: Option<(Bag, bool)>,
}

impl Default for Composer {
    fn default() -> Composer {
        Composer {
            key: "chat".into(),
            children: Vec::new(),
            above: None,
            error: None,
            notices: Vec::new(),
            column: true,
            on_key: None,
            drop: None,
        }
    }
}

pub fn composer(p: Composer) -> El {
    let t = t();
    let k = |name: &str| format!("{}/composer{name}", p.key);
    let mut card = depth(
        col()
            .key(k("/card"))
            .w_full()
            .radius(RADIUS)
            .border(1.0, t.line)
            .fill(t.surface)
            .padding(INSET),
        Depth::Float,
    );
    if let Some(above) = p.above {
        // clipped: lines added show as their room opens, not whole over the field while it does
        card = card.child(col().key(k("/above")).px(4.0).pt(2.0).clip_rounded(0.0).child(above));
    }
    // keyed: lines added above the field would otherwise renumber it, and it would cross-fade in at its new place
    card = card.children(
        p.children
            .into_iter()
            .enumerate()
            .map(|(n, c)| col().key(k(&format!("/field{n}"))).w_full().child(c)),
    );
    if let Some(on_key) = p.on_key {
        card = card.on_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx));
    }
    if let Some((bag, over)) = p.drop {
        card = drop_target(card, bag, over);
    }

    let mut out = col().w_full().children(p.notices).child(card);
    if let Some(error) = p.error {
        out = out.child(
            col()
                .px(10.0)
                .pt(6.0)
                .child(text(error).font(ty::UI).color(t.del).wrap()),
        );
    }
    if !p.column {
        return out;
    }
    // the centred column, as wide as the conversation's
    row()
        .key(k("/column"))
        .w_full()
        .justify_center()
        .child(out.key(k("")).max_w(768.0).px(12.0).pt(8.0).pb(8.0))
}
