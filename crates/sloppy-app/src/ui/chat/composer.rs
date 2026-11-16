//! owner: D5-WP6 — 50 §7.10: chat Composer
//! Element keys under the `key` prefix: `{key}/composer` (the column, when on), `{key}/composer/card` (the old
//! `data-chat-field`) and `{key}/composer/spent`. The field passed in keys itself `…#field` (02 §4.4).

use std::rc::Rc;

use rune::{El, KeyEvent, Tx, col, el, row, text};

use crate::AppState;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::theme::Depth;
use crate::ui::visual::type_ as ty;
use crate::ui::visual::{space, t};

/// 36.png: a composer card's one inset, from its edge to the text, the send button and the pickers alike (a bare
/// `chat_field` brings no padding of its own).
pub const INSET: f32 = 3.0 * space::UNIT;
/// Concentric with the 24 px pills `INSET` inside it.
pub const RADIUS: f32 = INSET + 12.0;

pub struct Composer {
    /// prefix of every element key (default `chat`); unique per mounted composer
    pub key: String,
    /// the field
    pub children: Vec<El>,
    pub above: Option<El>,
    pub below: Option<El>,
    /// 11 px `faint`: what the conversation holds and has cost
    pub spent: Option<String>,
    pub error: Option<String>,
    pub notices: Vec<El>,
    /// the centred 768 column wrapper (default true)
    pub column: bool,
    /// true = consumed
    pub on_key: Option<Rc<dyn Fn(&mut AppState, &KeyEvent, &mut Tx) -> bool>>,
}

impl Default for Composer {
    fn default() -> Composer {
        Composer {
            key: "chat".into(),
            children: Vec::new(),
            above: None,
            below: None,
            spent: None,
            error: None,
            notices: Vec::new(),
            column: true,
            on_key: None,
        }
    }
}

pub fn composer(p: Composer) -> El {
    let t = t();
    let k = |name: &str| format!("{}/composer{name}", p.key);
    // there with nothing in it too, so every field is as tall. The card's parts are keyed: lines added above
    // the field would otherwise renumber the field and this row, which then cross-fade in at their new place
    let mut bottom = row()
        .key(k("/below"))
        .mt(8.0)
        .min_h(24.0)
        .gap(6.0)
        .items_center()
        .children(p.below)
        .child(el().grow(1.0));
    if let Some(spent) = p.spent {
        bottom = bottom.child(
            text(spent)
                .key(k("/spent"))
                .font(ty::META.features(ty::TNUM))
                .color(t.faint)
                .help("What this conversation holds and has cost so far"),
        );
    }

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
    card = card
        .children(
            p.children
                .into_iter()
                .enumerate()
                .map(|(n, c)| col().key(k(&format!("/field{n}"))).w_full().child(c)),
        )
        .child(bottom);
    if let Some(on_key) = p.on_key {
        card = card.on_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx));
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
