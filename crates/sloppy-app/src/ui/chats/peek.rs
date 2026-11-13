//! owner: D5-WP7 — 50 §7.8: ChatsPeek
//! A thread's gist beside its marker dot, keyed `chat-peek`; D3b sets `peek` 300 ms into a hover.

use rune::{El, TextStyle, col, el, text};
use sloppy_chat::straight_answer;
use sloppy_core::types::Role;

use crate::AppState;
use crate::ui::visual::primitives::shadows;
use crate::ui::visual::{Depth, t, ty};

/// The straight answer as plain text, markdown's marks left out.
pub fn gist(answer: &str) -> String {
    let mut s = straight_answer(answer);
    // ```…``` blocks become a space
    while let Some(a) = s.find("```") {
        let Some(b) = s[a + 3..].find("```") else { break };
        s.replace_range(a..a + 3 + b + 3, " ");
    }
    let s: String = s.chars().filter(|c| !"*_`#>|".contains(*c)).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Shown while `peek` is set, except in the lens and for the thread the panel has open.
pub fn chats_peek(s: &AppState) -> El {
    let th = &s.threads;
    let Some(peek) = th
        .peek
        .as_ref()
        .filter(|p| !th.expanded && !(th.panel && th.open.as_ref() == Some(&p.id)))
    else {
        return el();
    };
    let Some(thread) = th.get(Some(&peek.id)) else {
        return el();
    };
    let t = t();
    let last = |role| thread.messages.iter().rev().find(|m| m.role == role);
    let question = last(Role::User).map_or("", |m| m.text.as_str());
    let answer = last(Role::Assistant);
    let (what, color) = match (th.live.get(&thread.id), answer.and_then(|a| a.error.as_deref())) {
        (Some(live), _) => (format!("{}…", live.answer.status), t.muted),
        (None, Some("Cancelled")) => ("Stopped".into(), t.muted),
        (None, Some(e)) => (format!("Couldn't answer: {e}"), t.del),
        (None, None) => {
            let g = gist(answer.map_or("", |a| a.text.as_str()));
            (if g.is_empty() { "No answer yet".into() } else { g }, t.muted)
        }
    };
    let win_w = rune::memo::layout_size("root").map_or(0.0, |[w, _]| w);
    let font = TextStyle::new(12.0, 400.0).lh(12.0 * ty::LEADING_NORMAL);
    let card = col()
        .key("chat-peek")
        .role("tooltip")
        .w(340.0)
        .radius(16.0)
        .border(1.0, t.line)
        .fill(t.surface)
        .px(12.0)
        .py(10.0)
        .child(
            text(question)
                .font(TextStyle { weight: 500.0, ..font })
                .color(t.fg)
                .truncate(),
        )
        .child(text(what).font(font).color(color).wrap().max_lines(4).mt(4.0))
        .child(
            text(format!("{} · click to open", thread.anchor.label))
                .font(ty::META)
                .color(t.faint)
                .mt(8.0),
        );
    // opens to the left of the dot, which sits at the diff's right edge
    shadows(card, t.shadow(Depth::Float))
        .pin(None, Some(peek.y - 6.0), Some(win_w - peek.x + 10.0), None)
        .inert()
}

#[cfg(test)]
mod tests {
    use super::gist;

    #[test]
    fn gists() {
        assert_eq!(
            gist("**Yes.** It `works`\n```ts\nx\n```\n> quoted | t"),
            "Yes. It works quoted t"
        );
        assert_eq!(
            gist("Only this.\n\nNot this."),
            "Only this.",
            "the straight answer only"
        );
        assert_eq!(gist(""), "");
    }
}
