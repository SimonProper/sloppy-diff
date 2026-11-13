//! owner: P0 (frozen wiring; INT after W1) — 04 §4 UI stubs
//! What every view fn returns until its owner lands.

use rune::{El, el, text, tok};

/// A bordered box showing `name`, keyed `stub/<name>` so `--tree` and Headless tests can find it.
pub fn placeholder(name: &str) -> El {
    let t = tok::theme(true);
    el().key(format!("stub/{name}"))
        .role("group")
        .label(name)
        .fill(t.card)
        .border(1.0, t.card_border)
        .radius(6.0)
        .padding(12.0)
        .child(text(name).font(tok::type_::BODY).color(t.text))
}
