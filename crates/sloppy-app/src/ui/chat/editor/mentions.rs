//! owner: D5-WP8 — 50 §6.10: mentions (doc half, D5-R119/R120)
//! `mentions_for` and `Mention` are sloppy-chat's (D5-WP1); here: where an `@` is typed, putting one in, and
//! the per-field menu state.

use sloppy_chat::{Mention, MentionKind};
use sloppy_core::js::is_js_space;

use super::doc::{Atom, Doc, Inl, Mark, Sel};

/// The per-field mention menu (D5-R119/R120).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MentionMenu {
    /// the `from` of the `@` Esc dismissed; the menu stays hidden for it
    pub dismissed: Option<usize>,
    /// the highlighted item
    pub picked: usize,
    /// the query last shown, to reset `picked` when it changes
    pub query: Option<String>,
    /// what `query` offers, filled by the adapter (D5-WP9) for the view
    pub items: Vec<Mention>,
}

impl MentionMenu {
    /// Follow the cursor's mention: `picked` back to 0 on a new query, a dismissal kept until no `@` is at
    /// the cursor. Whether the menu shows (the caller also needs focus, vim insert mode and items).
    pub fn sync(&mut self, at: Option<&MentionAt>) -> bool {
        let Some(at) = at else {
            *self = MentionMenu::default();
            return false;
        };
        if self.query.as_deref() != Some(at.query.as_str()) {
            self.picked = 0;
            self.query = Some(at.query.clone());
        }
        self.dismissed != Some(at.from)
    }

    /// Esc on the open menu.
    pub fn dismiss(&mut self, at: &MentionAt) {
        self.dismissed = Some(at.from);
    }

    /// ↑/↓ over `n` items, wrapping.
    pub fn step(&mut self, n: usize, down: bool) {
        if n > 0 {
            self.picked = if down {
                (self.picked + 1) % n
            } else {
                (self.picked + n - 1) % n
            };
        }
    }
}

/// `@` and what's typed after it, at the cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct MentionAt {
    /// the position of the `@`
    pub from: usize,
    pub query: String,
}

fn query_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_./-".contains(c)
}

/// `(?:^|\s)@([\w./-]*)$` before an empty cursor, outside code.
pub fn mention_at(doc: &Doc) -> Option<MentionAt> {
    let (b, o) = doc.cursor();
    if !doc.sel.empty() || doc.blocks[b].is_code() || doc.marks_at(b, o).contains(&Mark::Code) {
        return None;
    }
    let before: Vec<char> = doc.blocks[b].content[..o].iter().map(Inl::text_char).collect();
    let q = before.iter().rev().take_while(|&&c| query_char(c)).count();
    let at = before.len().checked_sub(q + 1)?;
    if before[at] != '@' || (at > 0 && !is_js_space(before[at - 1])) {
        return None;
    }
    Some(MentionAt {
        from: doc.sel.head - q - 1,
        query: before[at + 1..].iter().collect(),
    })
}

/// The pill id of a mention (D5-R105): `m:f:<path>` or `m:p:<login>`.
pub fn mention_id(m: &Mention) -> String {
    match m.kind {
        MentionKind::File => format!("m:f:{}", m.text),
        MentionKind::Person => format!("m:p:{}", m.text.trim_start_matches('@')),
    }
}

/// Replace `from..cursor` with the mention's pill and a space.
pub fn insert_mention(doc: &mut Doc, from: usize, m: &Mention) {
    let to = doc.sel.from();
    doc.sel = Sel { anchor: from, head: to };
    doc.replace_sel(vec![
        Inl {
            atom: Atom::Mention(mention_id(m)),
            marks: vec![],
        },
        Inl::ch(' ', vec![]),
    ]);
    doc.rule = None;
    doc.fix();
}
