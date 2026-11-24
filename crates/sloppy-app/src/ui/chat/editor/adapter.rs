//! owner: D5-WP9 — 50 §3.2, R105–R108: Doc ↔ TextEdit adapter
//!
//! The `Doc` is the source of truth and the field's `TextEdit` its projection (D5-R105). What the field
//! changes by itself is diffed back into the Doc (D5-R106), which runs the input rules, and whatever the Doc
//! makes of it goes back into the field as one undo step (`undo_group`; `replace_text` only loads, since it
//! wipes the history: spikes/d5-wp9a R1b). Headings stay `Block::Paragraph` with a weight-600 decoration.
//! What TextEdit can't hold is in the `LineMap`; TextEdit's undo doesn't know it, so the map of each state the
//! field passes through is kept by that state's snapshot and found again on ⌘Z / ⇧⌘Z (surprise 6).
//!
//! Units: Doc positions count chars (gaps/D5-WP8.md "Position unit"), TextEdit offsets are UTF-8 bytes. A
//! `Projection` keeps, per TextEdit line, its block, the content offset it starts at and each atom's width.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{Key, KeyEvent, MarkRange, Span, TextEdit};
use sloppy_chat::{Mention, Mentionable, mentions_for};
use sloppy_core::types::SlashCommand;
use sloppy_core::types::highlight::LineToken;

use super::doc::{Atom, Block, Doc, Frame, Inl, Kind, Line, Mark, Sel, mention_text};
use super::field::EditorState;
use super::keys::{self, Press};
use super::mentions::{self, MentionAt};
use super::vim::Mode;
use super::{clipboard, rules};
use crate::ui::visual::t;

/// What a rule line shows: the hr is one pill (D5-R105).
const HR: &str = "⸻";
/// Maps kept for undo. TextEdit keeps 128 steps, and a typing run is one step but many states.
const RING: usize = 512;
/// Ids for the lines a map lost (a TextEdit-made block): far above any doc's own counter.
const LOST: u32 = 1 << 30;

/// Per TextEdit line, what TextEdit can't hold: the Doc path (lists, order, tight, checked, quotes,
/// heading level, code block id + params, hr) (D5-R105).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineMap {
    /// one per TextEdit line; a hard break's second line repeats its block's entry
    pub lines: Vec<Line>,
    /// the `Atom::Image`s, by their `img:<n>` pill id
    pub images: Vec<Atom>,
    /// `(href, title)`: link titles, which TextEdit's `Link(href)` drops
    pub titles: Vec<(String, String)>,
    /// `(snapshot, map)` of each state the field went through, newest last: what undo and redo restore
    ring: Vec<(u64, LineMap)>,
}

/// One TextEdit line: its block, the content offset it starts at, its first byte, each atom's byte width.
struct Row {
    block: usize,
    off: usize,
    start: usize,
    widths: Vec<usize>,
}

impl Row {
    fn end(&self) -> usize {
        self.start + self.widths.iter().sum::<usize>()
    }
}

/// A Doc as TextEdit holds it.
struct Projection {
    /// text, marks, blocks and soft breaks, canonical (`from_parts`)
    edit: TextEdit,
    map: LineMap,
    rows: Vec<Row>,
    /// `doc.layout().0`: each block's content start (a rule's node position)
    starts: Vec<usize>,
}

fn project(doc: &Doc) -> Projection {
    let (starts, _) = doc.layout();
    let (mut text, mut marks, mut blocks, mut soft) = (String::new(), vec![], vec![], vec![]);
    let (mut map, mut rows) = (LineMap::default(), Vec::<Row>::new());
    for (bi, b) in doc.blocks.iter().enumerate() {
        let line = Line {
            block: b.id,
            path: b.path.clone(),
            kind: b.kind.clone(),
        };
        let block = rune_block(&b.path, &b.kind);
        let mut new_row = |text: &mut String, rows: &mut Vec<Row>, off: usize| {
            if !rows.is_empty() {
                text.push('\n');
            }
            rows.push(Row {
                block: bi,
                off,
                start: text.len(),
                widths: vec![],
            });
            map.lines.push(line.clone());
            blocks.push(block);
        };
        new_row(&mut text, &mut rows, 0);
        if b.kind == Kind::Rule {
            let s = text.len();
            text.push_str(HR);
            marks.push(MarkRange::new(s..text.len(), rune::Mark::Pill("hr".into())));
            rows.last_mut().expect("a row").widths.push(HR.len());
            continue;
        }
        for (k, inl) in b.content.iter().enumerate() {
            let s = text.len();
            match &inl.atom {
                Atom::Char('\n') if b.is_code() => {
                    new_row(&mut text, &mut rows, k + 1);
                    continue;
                }
                Atom::Break => {
                    new_row(&mut text, &mut rows, k + 1);
                    soft.push(rows.len() as u32 - 1);
                    continue;
                }
                Atom::Char(c) => text.push(*c),
                Atom::Mention(id) => {
                    text.push_str(&mention_text(id));
                    marks.push(MarkRange::new(s..text.len(), rune::Mark::Pill(id.clone())));
                }
                Atom::Image { alt, .. } => {
                    text.push_str(if alt.is_empty() { "image" } else { alt });
                    let id = format!("img:{}", map.images.len());
                    map.images.push(inl.atom.clone());
                    marks.push(MarkRange::new(s..text.len(), rune::Mark::Pill(id)));
                }
            }
            rows.last_mut().expect("a row").widths.push(text.len() - s);
            for m in &inl.marks {
                marks.push(MarkRange::new(s..text.len(), rune_mark(m, &mut map.titles)));
            }
        }
    }
    Projection {
        edit: TextEdit::from_parts(text, marks, blocks).with_soft_breaks(soft),
        map,
        rows,
        starts,
    }
}

/// A line's TextEdit block: code; the nearest list's kind at its depth − 1 (clamped to 3); a quote; else a
/// paragraph (headings and rules too).
fn rune_block(path: &[Frame], kind: &Kind) -> rune::Block {
    if matches!(kind, Kind::Code(_)) {
        return rune::Block::Code;
    }
    let items = path.iter().filter(|f| f.is_item()).count();
    match path.iter().rev().find(|f| f.is_item()) {
        Some(Frame::Item { order, .. }) => {
            let level = (items - 1).min(3) as u8;
            if order.is_some() {
                rune::Block::Numbered(level)
            } else {
                rune::Block::Bullet(level)
            }
        }
        _ if !path.is_empty() => rune::Block::Quote,
        _ => rune::Block::Paragraph,
    }
}

fn rune_mark(m: &Mark, titles: &mut Vec<(String, String)>) -> rune::Mark {
    match m {
        Mark::Em => rune::Mark::Italic,
        Mark::Strong => rune::Mark::Bold,
        Mark::Code => rune::Mark::Code,
        Mark::Strike => rune::Mark::Strike,
        Mark::Link { href, title } => {
            if let Some(title) = title
                && !titles.iter().any(|(h, _)| h == href)
            {
                titles.push((href.clone(), title.clone()));
            }
            rune::Mark::Link(href.clone())
        }
    }
}

fn doc_mark(m: &rune::Mark, titles: &[(String, String)]) -> Option<Mark> {
    Some(match m {
        rune::Mark::Italic => Mark::Em,
        rune::Mark::Bold => Mark::Strong,
        rune::Mark::Code => Mark::Code,
        rune::Mark::Strike => Mark::Strike,
        rune::Mark::Link(href) => Mark::Link {
            href: href.clone(),
            title: titles.iter().find(|(h, _)| h == href).map(|(_, t)| t.clone()),
        },
        _ => return None,
    })
}

impl Projection {
    /// The byte `byte` moved out of any atom it falls inside (down, or `up`), and its Doc position.
    fn pos(&self, byte: usize, up: bool) -> (usize, usize) {
        let r = self.rows.partition_point(|r| r.start <= byte).saturating_sub(1);
        let row = &self.rows[r];
        let (mut at, mut k) = (row.start, 0);
        for &w in &row.widths {
            if byte < at + w {
                if byte > at && up {
                    at += w;
                    k += 1;
                }
                break;
            }
            at += w;
            k += 1;
        }
        (at, self.starts[row.block] + row.off + k)
    }

    fn sel(&self, e: &TextEdit) -> Sel {
        Sel {
            anchor: self.pos(e.anchor, false).1,
            head: self.pos(e.focus, false).1,
        }
    }

    /// The byte of Doc position `pos`.
    fn byte(&self, doc: &Doc, pos: usize) -> usize {
        let (b, off) = doc.at(pos);
        let Some(row) = self.rows.iter().rfind(|r| r.block == b && r.off <= off) else {
            return 0;
        };
        row.start
            + row.widths[..(off - row.off).min(row.widths.len())]
                .iter()
                .sum::<usize>()
    }

    fn bytes(&self, doc: &Doc) -> (usize, usize) {
        (self.byte(doc, doc.sel.anchor), self.byte(doc, doc.sel.head))
    }

    fn same(&self, e: &TextEdit) -> bool {
        e.text == self.edit.text
            && e.marks() == self.edit.marks()
            && e.blocks() == self.edit.blocks()
            && e.soft_breaks() == self.edit.soft_breaks()
    }
}

/// TextEdit back into a Doc, its structure from `map` line by line (a line whose block TextEdit changed
/// itself gets a path for that block: D5-R106).
fn from_edit(e: &TextEdit, map: &LineMap) -> Doc {
    let pills: Vec<(std::ops::Range<usize>, String)> = e.pills().map(|(r, id)| (r, id.to_string())).collect();
    let mut blocks: Vec<Block> = vec![];
    for p in e.paragraphs() {
        let line = map
            .lines
            .get(p.index)
            .filter(|l| rune_block(&l.path, &l.kind) == p.block)
            .cloned()
            .unwrap_or_else(|| lost_line(p.block, p.index as u32));
        let content = if line.kind == Kind::Rule {
            vec![]
        } else {
            inline(e, p.range.clone(), &pills, map)
        };
        match blocks.last_mut() {
            Some(prev) if p.soft_break && !prev.is_code() && prev.kind != Kind::Rule => {
                prev.content.push(Inl {
                    atom: Atom::Break,
                    marks: vec![],
                });
                prev.content.extend(content);
            }
            Some(prev) if prev.is_code() && prev.id == line.block && prev.kind == line.kind => {
                prev.content.push(Inl::ch('\n', vec![]));
                prev.content.extend(content);
            }
            _ => blocks.push(Block {
                id: line.block,
                path: line.path,
                kind: line.kind,
                content,
            }),
        }
    }
    let mut d = Doc::from_blocks(blocks);
    d.fix();
    d
}

/// A line for a block the map doesn't know. Neighbours share their container (`fix` splits what isn't
/// contiguous). ponytail: a list line is a top-level item whatever its level; the map has the real nesting.
fn lost_line(b: rune::Block, n: u32) -> Line {
    let item = |order| Frame::Item {
        list: LOST,
        item: LOST + 10 + n,
        order,
        tight: true,
        checked: None,
    };
    let (path, kind) = match b {
        rune::Block::Code => (vec![], Kind::Code(String::new())),
        rune::Block::Quote => (vec![Frame::Quote { id: LOST + 1 }], Kind::Paragraph),
        rune::Block::Bullet(_) => (vec![item(None)], Kind::Paragraph),
        rune::Block::Numbered(_) => (vec![item(Some(1))], Kind::Paragraph),
        rune::Block::Paragraph => (vec![], Kind::Paragraph),
    };
    let block = if b == rune::Block::Code {
        LOST + 2
    } else {
        LOST + 10 + n
    };
    Line { block, path, kind }
}

type Pills = [(std::ops::Range<usize>, String)];

fn inline(e: &TextEdit, range: std::ops::Range<usize>, pills: &Pills, map: &LineMap) -> Vec<Inl> {
    let marks_at = |i: usize| {
        let mut out: Vec<Mark> = e
            .marks()
            .iter()
            .filter(|m| m.start <= i && i < m.end)
            .filter_map(|m| doc_mark(&m.mark, &map.titles))
            .collect();
        out.sort();
        out.dedup_by(|a, b| a.same_type(b));
        out
    };
    let mut out = vec![];
    let mut i = range.start;
    while i < range.end {
        if let Some((r, id)) = pills.iter().find(|(r, _)| r.start == i) {
            let image = id
                .strip_prefix("img:")
                .and_then(|n| map.images.get(n.parse::<usize>().ok()?));
            out.push(Inl {
                atom: image.cloned().unwrap_or_else(|| Atom::Mention(id.clone())),
                marks: marks_at(i),
            });
            i = r.end;
            continue;
        }
        let c = e.text[i..].chars().next().expect("inside the text");
        out.push(Inl::ch(c, marks_at(i)));
        i += c.len_utf8();
    }
    out
}

/// `old[a..old_end]` became `new[a..new_end]`: the one replaced range, on char boundaries.
fn diff(old: &str, new: &str) -> (usize, usize, usize) {
    let mut p = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(p) {
        p -= 1;
    }
    let room = old.len().min(new.len()) - p;
    let mut s = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - s) {
        s -= 1;
    }
    (p, old.len() - s, new.len() - s)
}

/// What TextEdit's undo restores, hashed: text, marks, blocks, soft breaks.
fn snap(e: &TextEdit) -> u64 {
    let mut h = DefaultHasher::new();
    e.text.hash(&mut h);
    e.marks().hash(&mut h);
    e.blocks().hash(&mut h);
    e.soft_breaks().hash(&mut h);
    h.finish()
}

/// Make the field hold `p`, selection `sel`: one undo step, the history kept (spikes/d5-wp9a).
fn write(e: &mut TextEdit, p: &Projection, sel: (usize, usize)) {
    e.undo_group(|e| {
        if e.text != p.edit.text {
            let (mut a, mut old_end, mut new_end) = diff(&e.text, &p.edit.text);
            // TextEdit takes a pill whole: cover any the range cuts into
            let pills: Vec<std::ops::Range<usize>> = e.pills().map(|(r, _)| r).collect();
            for r in pills {
                if r.start < a && a < r.end {
                    a = r.start;
                }
                if r.start < old_end && old_end < r.end {
                    new_end += r.end - old_end;
                    old_end = r.end;
                }
            }
            e.set_selection(a, old_end);
            e.insert(&p.edit.text[a..new_end]);
        }
        e.set_marks(p.edit.marks().to_vec());
        e.set_blocks(p.edit.blocks().to_vec());
        e.set_soft_breaks(p.edit.soft_breaks().to_vec());
        e.set_selection(sel.0, sel.1);
    });
}

/// Replace `from..to` with `ins` as typed: `\n` splits the block (a newline in code), and with `rules` each
/// char goes through the input rules (D5-R113) in that field language.
fn splice(doc: &mut Doc, from: usize, to: usize, ins: &str, rules: Option<Option<&str>>) {
    if (doc.sel.from(), doc.sel.to()) != (from, to) {
        doc.select(from, to);
    }
    if ins.is_empty() {
        doc.delete(from, to);
        let (b, o) = doc.at(from);
        let p = doc.pos(b, o);
        doc.select(p, p);
        doc.fix();
        return;
    }
    for (i, part) in ins.split('\n').enumerate() {
        if i > 0 {
            if doc.blocks[doc.at(doc.sel.from()).0].is_code() {
                doc.insert_text("\n");
            } else {
                keys::split_block(doc);
            }
        }
        if part.is_empty() {
            continue;
        }
        match rules {
            Some(language) => rules::type_text(doc, part, language),
            None => {
                doc.insert_text(part);
                doc.fix();
            }
        }
    }
}

thread_local! {
    // ponytail: cleared whole at 64 entries; an LRU if fields ever hold that many code blocks at once.
    static TOKENS: RefCell<HashMap<(String, String), Rc<Vec<LineToken>>>> = RefCell::default();
}

/// `code_tokens`, remembered: the view asks on every build (D5-R117).
fn tokens(lang: &str, text: &str) -> Rc<Vec<LineToken>> {
    TOKENS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 64 {
            c.clear();
        }
        c.entry((lang.to_string(), text.to_string()))
            .or_insert_with(|| Rc::new(sloppy_chat::code_tokens(lang, text)))
            .clone()
    })
}

/// What a key did in the field (`EditorState::key`).
#[derive(Debug, Clone, PartialEq)]
pub enum KeyOut {
    /// TextEdit's: typing, motions, plain deleting, select all
    Pass,
    /// taken, nothing changed
    Consumed,
    /// the doc changed, and the field with it
    Changed,
    /// ⌘↵
    Send,
    /// ⇥ outside a list: the field's `on_tab`
    Tab,
    /// ⇧⇥ the list can't outdent: the field's `on_shift_tab`
    ShiftTab,
    /// ⌘C / ⌘X: put this on the clipboard; true = ⌘X, which also changed the doc
    Copy(String, bool),
}

impl EditorState {
    /// Load `md`, cursor at the end: the only place the field's TextEdit is made new (R1b).
    pub(crate) fn load(&mut self, md: &str) {
        let mut doc = Doc::new(md);
        let end = doc.end_pos();
        doc.sel = Sel::cursor(end);
        let p = project(&doc);
        let mut edit = p.edit.clone();
        edit.set_caret(p.byte(&doc, end));
        edit.focused = self.edit.focused;
        self.doc = doc;
        self.edit = edit;
        self.map = p.map;
        self.remember();
        self.mention = Default::default();
    }

    /// The map of the field's current state goes in the ring.
    fn remember(&mut self) {
        let map = LineMap {
            ring: vec![],
            ..self.map.clone()
        };
        self.remember_as(map);
    }

    fn remember_as(&mut self, map: LineMap) {
        let k = snap(&self.edit);
        let ring = &mut self.map.ring;
        if ring.last().is_some_and(|(x, m)| *x == k && *m == map) {
            return;
        }
        ring.push((k, map));
        if ring.len() > RING {
            ring.drain(..ring.len() - RING);
        }
    }

    fn set_map(&mut self, map: LineMap) {
        let ring = std::mem::take(&mut self.map.ring);
        self.map = LineMap { ring, ..map };
    }

    /// Write the doc into the field where they differ (one undo step), and remember its map.
    fn settle(&mut self) {
        let p = project(&self.doc);
        if !p.same(&self.edit) {
            let sel = p.bytes(&self.doc);
            write(&mut self.edit, &p, sel);
        }
        self.set_map(p.map);
        self.remember();
    }

    /// The doc's selection from the field's. When it hasn't moved, the stored marks and the input rule ⌫
    /// can undo stay.
    pub(crate) fn sync_sel(&mut self) {
        if !self.edit.is_rich() {
            self.edit = std::mem::take(&mut self.edit).rich();
        }
        let p = project(&self.doc);
        if p.edit.text != self.edit.text {
            return;
        }
        let sel = p.sel(&self.edit);
        if sel != self.doc.sel {
            self.doc.select(sel.anchor, sel.head);
        }
    }

    /// D5-R106: the field changed its own text (typing, deleting, composed text). Diff it into the doc, which
    /// runs the input rules, and write back what the doc made of it.
    pub(crate) fn changed(&mut self, language: Option<&str>) {
        let old = project(&self.doc);
        if old.edit.text == self.edit.text {
            return;
        }
        if self.vim.on && self.vim.mode != Mode::Insert {
            // composed text bypasses on_input_key: normal mode types nothing (D5-R108)
            let sel = old.bytes(&self.doc);
            write(&mut self.edit, &old, sel);
            return;
        }
        let (a, old_end, new_end) = diff(&old.edit.text, &self.edit.text);
        let (a, from) = old.pos(a, false);
        let (b, to) = old.pos(old_end, true);
        let ins = self.edit.text[a..new_end + (b - old_end)].to_string();
        // the field's state as the doc reads it without the rules: what ⌘Z after a rule comes back to
        let mut raw = self.doc.clone();
        splice(&mut raw, from, to, &ins, None);
        self.remember_as(project(&raw).map);
        splice(&mut self.doc, from, to, &ins, Some(language));
        self.settle();
    }

    /// D5-R107/R114: a key before TextEdit sees it. The keymap runs on the doc; TextEdit keeps typing,
    /// motions, plain deleting and select all. Undo is TextEdit's, the doc rebuilt from the state it restores.
    /// Return, ⇥ and ⌫ at a line start never reach TextEdit (it has its own list and code handling).
    pub fn key(&mut self, ev: &KeyEvent, language: Option<&str>) -> KeyOut {
        if self.edit.preedit.is_some() {
            return KeyOut::Pass;
        }
        self.sync_sel();
        let m = ev.mods;
        let plain = !m.cmd && !m.alt && !m.ctrl;
        match &ev.key {
            Key::Command(c) if m.cmd && !m.alt && !m.ctrl => match c.to_ascii_lowercase() {
                'z' | 'y' => {
                    if m.shift || c.eq_ignore_ascii_case(&'y') {
                        self.edit.redo();
                    } else {
                        self.edit.undo();
                    }
                    self.restore();
                    return KeyOut::Changed;
                }
                // no underline in the schema
                'u' => return KeyOut::Consumed,
                'c' | 'x' if self.doc.sel.empty() => return KeyOut::Consumed,
                _ => {}
            },
            Key::Enter if !m.cmd && !m.shift => {
                keys::enter(&mut self.doc, language);
                self.settle();
                return KeyOut::Changed;
            }
            Key::Tab if plain => {
                let done = if m.shift {
                    keys::lift(&mut self.doc)
                } else {
                    keys::sink(&mut self.doc)
                };
                if !done {
                    return if m.shift { KeyOut::ShiftTab } else { KeyOut::Tab };
                }
                self.settle();
                return KeyOut::Changed;
            }
            Key::Backspace if plain && !m.shift => {
                let line = self.edit.line_range(self.edit.line_of_byte(self.edit.focus));
                let at_start = self.doc.sel.empty() && self.edit.focus == line.start;
                if self.doc.rule.is_none() && !at_start {
                    return KeyOut::Pass;
                }
            }
            _ => {}
        }
        match keys::press(&mut self.doc, ev, language) {
            Press::Unhandled => KeyOut::Pass,
            Press::Handled => {
                self.settle();
                KeyOut::Changed
            }
            Press::Send => KeyOut::Send,
            Press::Tab => KeyOut::Tab,
            Press::Copy(text) => {
                let cut = matches!(ev.key, Key::Command(c) if c.eq_ignore_ascii_case(&'x'));
                if cut {
                    self.settle();
                }
                KeyOut::Copy(text, cut)
            }
        }
    }

    /// After TextEdit's undo or redo: the doc again, from the restored state and the map it had.
    fn restore(&mut self) {
        let k = snap(&self.edit);
        let map = match self.map.ring.iter().rfind(|(x, _)| *x == k) {
            Some((_, m)) => m.clone(),
            None => LineMap {
                ring: vec![],
                ..self.map.clone()
            },
        };
        self.doc = from_edit(&self.edit, &map);
        let p = project(&self.doc);
        if p.edit.text == self.edit.text {
            self.doc.sel = p.sel(&self.edit);
        }
        self.set_map(p.map);
    }

    /// D5-R116 paste of `text` at the selection; `last_copy` is D3b's `(text, path)` of the last diff copy.
    pub fn paste_text(&mut self, text: &str, plain: bool, last_copy: Option<(&str, &str)>) {
        self.sync_sel();
        clipboard::paste(&mut self.doc, text, plain, last_copy);
        self.settle();
    }

    /// The `@` before the field's caret (D5-R119). None in vim normal mode.
    pub fn mention_at_caret(&self) -> Option<MentionAt> {
        if self.vim.on && self.vim.mode != Mode::Insert {
            return None;
        }
        let p = project(&self.doc);
        if p.edit.text != self.edit.text {
            return None;
        }
        let mut d = self.doc.clone();
        d.sel = p.sel(&self.edit);
        mentions::mention_at(&d)
    }

    /// The `@` before the caret and what it offers: files, people too with `people`. Or the field's `/` and
    /// the `commands` it offers (none where the field isn't an agent's).
    pub fn mention_items(
        &self,
        all: &Mentionable,
        people: bool,
        commands: &[SlashCommand],
    ) -> Option<(MentionAt, Vec<Mention>)> {
        let at = self.mention_at_caret()?;
        let items = if at.slash {
            // all of them, the menu scrolls: a bare `/` is how the list is browsed. Past the message's start,
            // only what the model can load from there: the user's, a project's and the plugins' skills
            let here: Vec<SlashCommand> = commands.iter().filter(|c| at.first || !c.builtin).cloned().collect();
            mentions::commands_for(&at.query, &here, usize::MAX)
        } else if people {
            mentions_for(&at.query, all, 8)
        } else {
            let files = Mentionable {
                files: all.files.clone(),
                people: vec![],
            };
            mentions_for(&at.query, &files, 8)
        };
        Some((at, items))
    }

    /// The menu follows the caret's `@`: its query, picked item and items (D5-R119/R120).
    pub fn refresh_mention(&mut self, all: &Mentionable, people: bool, commands: &[SlashCommand]) {
        match self.mention_items(all, people, commands) {
            Some((at, items)) => {
                self.mention.sync(Some(&at));
                self.mention.items = items;
            }
            None => {
                self.mention.sync(None);
            }
        }
    }

    /// The `@` the open menu is for: it has items, the caret is still on that query, and Esc didn't dismiss
    /// it. (A caret move alone runs no handler, so a menu for another `@` waits for the next key.)
    pub fn open_mention(&self) -> Option<MentionAt> {
        if self.mention.items.is_empty() {
            return None;
        }
        let at = self.mention_at_caret()?;
        (self.mention.query.as_deref() == Some(at.query.as_str()) && self.mention.dismissed != Some(at.from))
            .then_some(at)
    }

    /// The picked mention in place of `@query`, a space after it.
    pub fn insert_mention(&mut self, from: usize, m: &Mention) {
        self.sync_sel();
        mentions::insert_mention(&mut self.doc, from, m);
        self.settle();
    }

    /// The field's decorations: weight-600 headings and code token colours (D5-R117, spikes/d5-wp9a).
    /// `language` stands in for a `suggestion` block's.
    pub fn decorations(&self, language: Option<&str>) -> Vec<Span> {
        let p = project(&self.doc);
        let th = t();
        let mut out = vec![];
        for row in &p.rows {
            if let Kind::Heading(_) = self.doc.blocks[row.block].kind {
                out.push(Span::new(row.start, row.end()).weight(600.0));
            }
        }
        for (bi, b) in self.doc.blocks.iter().enumerate() {
            let Kind::Code(params) = &b.kind else { continue };
            let lang = params.split_whitespace().next().unwrap_or("");
            let lang = if lang == "suggestion" {
                language.unwrap_or("")
            } else {
                lang
            };
            let text = b.text();
            let Some(row) = p.rows.iter().find(|r| r.block == bi) else {
                continue;
            };
            if lang.is_empty() || text.is_empty() {
                continue;
            }
            for tok in tokens(lang, &text).iter() {
                let style = th.token(tok.ty);
                if style.color.is_none() && !style.bold && !style.italic {
                    continue;
                }
                let mut s = Span::new(row.start + tok.start as usize, row.start + tok.end as usize);
                s.color = style.color;
                s.italic = style.italic;
                if style.bold {
                    s.weight = Some(700.0);
                }
                out.push(s);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::markdown::serialize;
    use super::*;

    #[test]
    fn positions_and_bytes_round_trip_over_multibyte_text_pills_and_code_lines() {
        let mut d = Doc::new("é *b*\\\nx\n\n```\na\nbc\n```");
        let at = d.pos(0, 2);
        d.sel = Sel::cursor(at);
        let m = Mention {
            kind: sloppy_chat::MentionKind::File,
            label: "a.ts".into(),
            detail: None,
            text: "src/a.ts".into(),
        };
        mentions::insert_mention(&mut d, at, &m);
        let p = project(&d);
        assert_eq!(p.edit.text, "é src/a.ts b\nx\na\nbc\n");
        for pos in 0..d.size() {
            let (b, o) = d.at(pos);
            let pos = d.pos(b, o);
            assert_eq!(p.pos(p.byte(&d, pos), false).1, pos, "position {pos}");
        }
        // inside the pill: out to its edges
        assert_eq!(p.pos(5, false), (3, d.pos(0, 2)));
        assert_eq!(p.pos(5, true), (11, d.pos(0, 3)));
        let back = from_edit(&p.edit, &p.map);
        assert_eq!(serialize(&back), serialize(&d));
    }

    #[test]
    fn diff_finds_one_range_on_char_boundaries() {
        assert_eq!(diff("abc", "abXc"), (2, 2, 3));
        assert_eq!(diff("aéb", "aèb"), (1, 3, 3));
        assert_eq!(diff("aa", "aaa"), (2, 2, 3));
        assert_eq!(diff("abc", "abc"), (3, 3, 3));
    }
}
