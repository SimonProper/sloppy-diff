//! owner: D5-WP7 — 50 §7.9: AddedLines
//! Keys: the list `added/{id}`, each chip `added/{id}/{n}` (see lines_chip).

use std::rc::Rc;

use rune::{El, Tx, el, row};
use sloppy_core::types::Anchor;

use super::threads::sync;
use crate::AppState;
use crate::ui::chat::lines_chip::lines_chip;
use crate::ui::chats::Threads;

/// LinesChips of `attached[id]`; × removes one (D5-R71 fingerprint).
pub fn added_lines(threads: &Threads, id: &str, on_jump: Rc<dyn Fn(&mut AppState, &mut Tx, &Anchor)>) -> El {
    let items = threads.attached.get(id).map_or(&[][..], Vec::as_slice);
    if items.is_empty() {
        return el();
    }
    let key = format!("added/{id}");
    row()
        .key(key.clone())
        .flex_wrap()
        .gap(6.0)
        .pb(8.0)
        .children(items.iter().enumerate().map(|(n, item)| {
            let id = id.to_string();
            let remove = Rc::new(move |s: &mut AppState, tx: &mut Tx| {
                if let Some(list) = s.threads.attached.get_mut(&id)
                    && n < list.len()
                {
                    list.remove(n);
                }
                let b = s.shell.bridge().clone();
                sync(s, &b, tx);
            });
            lines_chip(format!("{key}/{n}"), &item.anchor, Some(on_jump.clone()), Some(remove))
        }))
}
