//! owner: D5-WP6 — 50 §7.10: UserMessage
//! The bubble is keyed `user-message/bubble`.

use std::rc::Rc;

use rune::{El, Tx, col, el, row};
use sloppy_core::types::Anchor;

use crate::AppState;
use crate::ui::chat::lines_chip::lines_chip;
use crate::ui::chat::{MarkdownOpts, markdown, model_markdown};
use crate::ui::visual::t;

#[derive(Default)]
pub struct UserMessage {
    /// markdown (via `chat::markdown`); no bubble when blank
    pub text: String,
    /// the picked lines, as chips
    pub context: Vec<Anchor>,
    pub on_jump: Option<Rc<dyn Fn(&mut AppState, &mut Tx, &Anchor)>>,
    /// no top margin
    pub first: bool,
    /// over the bubble: what was sent with it (an agent's images)
    pub images: Option<El>,
}

pub fn user_message(p: UserMessage) -> El {
    let t = t();
    // A list's items and a quote's text grow from no width (rune-kit lays them `grow(1)`), so in a bubble only as
    // wide as what's in it they get the width of the widest plain line, a word a line. Such a message fills the 85%.
    // ponytail: read off the source's line starts, not the parse; a paragraph line starting `1.` or `-` fills it too
    let blocks = p.text.lines().any(|l| {
        let l = l.trim_start();
        let numbered = l.trim_start_matches(|c: char| c.is_ascii_digit());
        ["- ", "* ", "+ ", ">"].iter().any(|m| l.starts_with(m))
            || (numbered.len() < l.len() && (numbered.starts_with(". ") || numbered.starts_with(") ")))
    });
    let mut out = col().items_end().gap(6.0);
    if !p.first {
        out = out.mt(26.0);
    }
    for (i, a) in p.context.iter().enumerate() {
        out = out.child(lines_chip(format!("user-message/chip{i}"), a, p.on_jump.clone(), None));
    }
    out = out.children(p.images);
    if !p.text.trim().is_empty() {
        let bubble = if blocks { col().w_full() } else { col() };
        out = out.child(
            bubble
                .key("user-message/bubble")
                .fill(t.subtle)
                .radius(t.radius * 1.25)
                .px(12.0)
                .py(8.0)
                .min_w(0.0)
                .child(markdown(
                    // raw HTML stays text (D5-R100)
                    &model_markdown(&p.text),
                    MarkdownOpts {
                        selectable: true,
                        base_size: Some(13.0),
                        ..Default::default()
                    },
                )),
        );
    }
    // right-aligned, at most 85% wide: a 15% spacer that never gives way, then the rest
    let lead = row().w_full().child(el().w_frac(0.15));
    if blocks {
        return lead.child(out.min_w(0.0).grow(1.0));
    }
    lead.child(el().grow(1.0)).child(out.min_w(0.0).shrink())
}
