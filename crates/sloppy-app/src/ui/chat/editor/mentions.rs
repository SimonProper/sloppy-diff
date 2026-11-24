//! owner: D5-WP8 — 50 §6.10: mentions (doc half, D5-R119/R120)
//! `mentions_for` and `Mention` are sloppy-chat's (D5-WP1); here: where an `@` is typed, putting one in, and
//! the per-field menu state.

use sloppy_chat::{Mention, MentionKind};
use sloppy_core::js::is_js_space;
use sloppy_core::types::SlashCommand;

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

/// `@` and what's typed after it, at the cursor; or a `/` and the command name after it.
#[derive(Debug, Clone, PartialEq)]
pub struct MentionAt {
    /// the position of the `@` or `/`
    pub from: usize,
    pub query: String,
    /// it's a `/`: commands are offered, not files and people
    pub slash: bool,
    /// the `/` starts the message. Claude Code runs a command only from there; further in, a `/name` is read
    /// by the model, which loads skills only.
    pub first: bool,
}

fn query_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_./-".contains(c)
}

/// `(?:^|\s)@([\w./-]*)$` before an empty cursor, outside code; or `(?:^|\s)/([\w:.-]*)$`, so a path
/// (`/usr/bin`, `src/a`) is text.
pub fn mention_at(doc: &Doc) -> Option<MentionAt> {
    let (b, o) = doc.cursor();
    if !doc.sel.empty() || doc.blocks[b].is_code() || doc.marks_at(b, o).contains(&Mark::Code) {
        return None;
    }
    let before: Vec<char> = doc.blocks[b].content[..o].iter().map(Inl::text_char).collect();
    let name = |c: &&char| c.is_ascii_alphanumeric() || "_:.-".contains(**c);
    let q = before.iter().rev().take_while(name).count();
    if let Some(at) = before.len().checked_sub(q + 1)
        && before[at] == '/'
        && (at == 0 || is_js_space(before[at - 1]))
    {
        return Some(MentionAt {
            from: doc.sel.head - q - 1,
            query: before[at + 1..].iter().collect(),
            slash: true,
            first: b == 0 && at == 0,
        });
    }
    let q = before.iter().rev().take_while(|&&c| query_char(c)).count();
    let at = before.len().checked_sub(q + 1)?;
    if before[at] != '@' || (at > 0 && !is_js_space(before[at - 1])) {
        return None;
    }
    Some(MentionAt {
        from: doc.sel.head - q - 1,
        query: before[at + 1..].iter().collect(),
        slash: false,
        first: false,
    })
}

/// The commands `/query` offers, at most `limit`: names starting with it, then names holding it (a plugin's
/// `plugin:name` is found by either half), in the agent's order.
pub fn commands_for(query: &str, all: &[SlashCommand], limit: usize) -> Vec<Mention> {
    let q = query.to_lowercase();
    let rank = |c: &SlashCommand| {
        let name = c.name.to_lowercase();
        if name.starts_with(&q) {
            Some(0)
        } else {
            name.contains(&q).then_some(1)
        }
    };
    let mut found: Vec<(u8, &SlashCommand)> = all.iter().filter_map(|c| Some((rank(c)?, c))).collect();
    found.sort_by_key(|(r, _)| *r);
    let of = |(_, c): (u8, &SlashCommand)| Mention {
        kind: MentionKind::Command,
        label: format!("/{}", c.name),
        detail: Some(c.description.clone()).filter(|d| !d.is_empty()),
        text: format!("/{}", c.name),
    };
    found.into_iter().take(limit).map(of).collect()
}

/// The pill id of a mention (D5-R105): `m:f:<path>` or `m:p:<login>`.
pub fn mention_id(m: &Mention) -> String {
    match m.kind {
        MentionKind::File => format!("m:f:{}", m.text),
        MentionKind::Person => format!("m:p:{}", m.text.trim_start_matches('@')),
        // never a pill
        MentionKind::Command => m.text.clone(),
    }
}

/// Replace `from..cursor` with the mention's pill and a space; a command's `/name` as text, which is what
/// the agent reads it from.
pub fn insert_mention(doc: &mut Doc, from: usize, m: &Mention) {
    let to = doc.sel.from();
    doc.sel = Sel { anchor: from, head: to };
    let mut put = match m.kind {
        MentionKind::Command => m.text.chars().map(|c| Inl::ch(c, vec![])).collect(),
        _ => vec![Inl {
            atom: Atom::Mention(mention_id(m)),
            marks: vec![],
        }],
    };
    put.push(Inl::ch(' ', vec![]));
    doc.replace_sel(put);
    doc.rule = None;
    doc.fix();
}
