//! owner: D5-WP8 — 50 §6.10 R105–R122: the Doc model
//!
//! The 50 §6.10b schema, stored flat: one [`Block`] per textblock (paragraph, heading, code block) or
//! horizontal rule, in document order, each with the `path` of containers (blockquotes, list items) it sits
//! in. Consecutive blocks whose frames carry the same id share that container, so the ProseMirror tree is
//! `tree()` and every TextEdit line maps to one block (a code block to one line per `\n`): `lines()` /
//! `from_lines()` are what D5-WP9's `LineMap` caches and restores.
//!
//! Positions follow ProseMirror's integer scheme (each node's open and close tag count 1, each char and
//! each leaf counts 1), counted in chars (03 §G, note 13c), so vim's `start/end/before/after` port as is.

use std::collections::HashSet;
use std::mem::discriminant;

/// Marks, in the schema's order: em, strong, link, code, strike (derived `Ord` keeps a set sorted).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    Em,
    Strong,
    Link { href: String, title: Option<String> },
    Code,
    Strike,
}

impl Mark {
    pub fn same_type(&self, other: &Mark) -> bool {
        discriminant(self) == discriminant(other)
    }
}

/// `set` with `m` in it: one mark per type (a new link replaces the old), kept in schema order.
pub fn with_mark(set: &[Mark], m: &Mark) -> Vec<Mark> {
    let mut out: Vec<Mark> = set.iter().filter(|x| !x.same_type(m)).cloned().collect();
    out.push(m.clone());
    out.sort();
    out
}

pub fn without_mark(set: &[Mark], m: &Mark) -> Vec<Mark> {
    set.iter().filter(|x| !x.same_type(m)).cloned().collect()
}

/// One inline unit, size 1 in positions.
#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    Char(char),
    /// `hard_break`
    Break,
    /// an `@` mention pill (D5-R105): `m:f:<path>` (serialized as code) or `m:p:<login>` (as `@login`)
    Mention(String),
    /// parse only (never typed or pasted)
    Image {
        src: String,
        alt: String,
        title: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Inl {
    pub atom: Atom,
    pub marks: Vec<Mark>,
}

impl Inl {
    pub fn ch(c: char, marks: Vec<Mark>) -> Inl {
        Inl {
            atom: Atom::Char(c),
            marks,
        }
    }
    /// The char input rules and `mention_at` see: the char, or U+FFFC for a leaf.
    pub fn text_char(&self) -> char {
        match self.atom {
            Atom::Char(c) => c,
            _ => '\u{fffc}',
        }
    }
}

pub fn chars(s: &str, marks: &[Mark]) -> Vec<Inl> {
    s.chars().map(|c| Inl::ch(c, marks.to_vec())).collect()
}

/// What a block is. A `Rule` is the `horizontal_rule` leaf (no content).
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Paragraph,
    Heading(u8),
    /// `code_block{params}`; its text holds `\n`s and no marks
    Code(String),
    Rule,
}

/// A container a block sits in. List attributes ride on every item of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Quote {
        id: u32,
    },
    Item {
        list: u32,
        item: u32,
        /// `ordered_list.order`; None = `bullet_list`
        order: Option<u32>,
        tight: bool,
        checked: Option<bool>,
    },
}

impl Frame {
    /// The container ids it opens: a quote one, an item two (its list, then itself).
    fn ids(&self, out: &mut Vec<u32>) {
        match *self {
            Frame::Quote { id } => out.push(id),
            Frame::Item { list, item, .. } => out.extend([list, item]),
        }
    }
    pub fn is_item(&self) -> bool {
        matches!(self, Frame::Item { .. })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// unique within the doc; a code block's lines share it in `lines()`
    pub id: u32,
    pub path: Vec<Frame>,
    pub kind: Kind,
    pub content: Vec<Inl>,
}

impl Block {
    pub fn text(&self) -> String {
        self.content.iter().map(Inl::text_char).collect()
    }
    pub fn is_code(&self) -> bool {
        matches!(self.kind, Kind::Code(_))
    }
}

/// One TextEdit line's structure (D5-R105): what the adapter's `LineMap` keeps per line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub block: u32,
    pub path: Vec<Frame>,
    pub kind: Kind,
}

/// A selection in positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sel {
    pub anchor: usize,
    pub head: usize,
}

impl Sel {
    pub fn cursor(pos: usize) -> Sel {
        Sel { anchor: pos, head: pos }
    }
    pub fn from(&self) -> usize {
        self.anchor.min(self.head)
    }
    pub fn to(&self) -> usize {
        self.anchor.max(self.head)
    }
    pub fn empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// What ⌫ restores right after an input rule (`undoInputRule`).
#[derive(Debug, Clone, PartialEq)]
pub struct RuleUndo {
    pub blocks: Vec<Block>,
    pub from: usize,
    pub to: usize,
    pub text: String,
}

/// The rich field's source of truth (ProseMirror-shaped, 50 §6.10b), with its selection, stored marks and
/// the input rule ⌫ can undo: the old `EditorState`, minus history (TextEdit's, D5-R107).
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub sel: Sel,
    pub stored: Option<Vec<Mark>>,
    pub rule: Option<Box<RuleUndo>>,
    next: u32,
}

impl Default for Doc {
    fn default() -> Doc {
        Doc::new("")
    }
}

/// A node of the ProseMirror tree, built from the flat blocks (serializing).
pub enum Node<'a> {
    Block(&'a Block),
    Quote(Vec<Node<'a>>),
    List {
        order: Option<u32>,
        tight: bool,
        /// `(checked, children)`
        items: Vec<(Option<bool>, Vec<Node<'a>>)>,
    },
}

fn chain(path: &[Frame]) -> Vec<u32> {
    let mut out = vec![];
    for f in path {
        f.ids(&mut out);
    }
    out
}

fn common(a: &[u32], b: &[u32]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

impl Doc {
    /// `parse(md)` plus the line below (D5-R115), cursor at the start (the old `createState`).
    pub fn new(md: &str) -> Doc {
        let mut d = super::markdown::parse(md);
        d.fix();
        d.sel = Sel::cursor(d.start_pos());
        d
    }

    /// Blocks in order, ids from 1; `fix()` renumbers what isn't contiguous.
    pub fn from_blocks(blocks: Vec<Block>) -> Doc {
        let next = blocks
            .iter()
            .map(|b| b.id)
            .chain(blocks.iter().flat_map(|b| chain(&b.path)))
            .max()
            .unwrap_or(0);
        let mut d = Doc {
            blocks,
            sel: Sel::default(),
            stored: None,
            rule: None,
            next,
        };
        if d.blocks.is_empty() {
            let p = d.para(vec![], vec![]);
            d.blocks.push(p);
        }
        d.sel = Sel::cursor(d.start_pos());
        d
    }

    pub fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// Another doc's blocks, renumbered with fresh ids and put inside the containers `base`.
    pub fn adopt(&mut self, mut blocks: Vec<Block>, base: &[Frame]) -> Vec<Block> {
        let mut ids: std::collections::HashMap<u32, u32> = Default::default();
        let mut map = |d: &mut Doc, id: u32| *ids.entry(id).or_insert_with(|| d.fresh());
        for b in blocks.iter_mut() {
            b.id = map(self, b.id);
            for f in b.path.iter_mut() {
                match f {
                    Frame::Quote { id } => *id = map(self, *id),
                    Frame::Item { list, item, .. } => (*list, *item) = (map(self, *list), map(self, *item)),
                }
            }
            b.path = [base, &b.path[..]].concat();
        }
        blocks
    }

    /// A new paragraph block in `path`.
    pub fn para(&mut self, path: Vec<Frame>, content: Vec<Inl>) -> Block {
        Block {
            id: self.fresh(),
            path,
            kind: Kind::Paragraph,
            content,
        }
    }

    // ---- structure ----

    /// The ProseMirror tree of the doc's content.
    pub fn tree(&self) -> Vec<Node<'_>> {
        tree(&self.blocks, 0)
    }

    /// The doc's top-level child count.
    pub fn child_count(&self) -> usize {
        self.tree().len()
    }

    /// The field shows its placeholder: exactly one empty paragraph (D5-R115).
    pub fn is_empty(&self) -> bool {
        matches!(&self.blocks[..], [b] if b.path.is_empty() && b.kind == Kind::Paragraph && b.content.is_empty())
    }

    /// The doc's text, leaves left out except mentions (`textContent`).
    pub fn text_content(&self) -> String {
        let mut s = String::new();
        for b in &self.blocks {
            for i in &b.content {
                match &i.atom {
                    Atom::Char(c) => s.push(*c),
                    Atom::Mention(id) => s.push_str(&mention_text(id)),
                    _ => {}
                }
            }
        }
        s
    }

    /// One entry per TextEdit line: each textblock, a code block once per `\n`-separated line.
    pub fn lines(&self) -> Vec<(Line, Vec<Inl>)> {
        let mut out = vec![];
        for b in &self.blocks {
            let line = Line {
                block: b.id,
                path: b.path.clone(),
                kind: b.kind.clone(),
            };
            if b.is_code() {
                for part in b.content.split(|i| i.atom == Atom::Char('\n')) {
                    out.push((line.clone(), part.to_vec()));
                }
            } else {
                out.push((line, b.content.clone()));
            }
        }
        out
    }

    /// The inverse of `lines()`: consecutive code lines of one block join with `\n`. Cursor at the start.
    pub fn from_lines(lines: impl IntoIterator<Item = (Line, Vec<Inl>)>) -> Doc {
        let mut blocks: Vec<Block> = vec![];
        for (l, content) in lines {
            if let Some(last) = blocks
                .last_mut()
                .filter(|b| b.is_code() && b.id == l.block && b.kind == l.kind)
            {
                last.content.push(Inl::ch('\n', vec![]));
                last.content.extend(content);
                continue;
            }
            blocks.push(Block {
                id: l.block,
                path: l.path,
                kind: l.kind,
                content,
            });
        }
        let mut d = Doc::from_blocks(blocks);
        d.fix();
        d.sel = Sel::cursor(d.start_pos());
        d
    }

    /// After every change: container ids made contiguous, block ids unique, and the line below (D5-R115).
    pub fn fix(&mut self) {
        if self.blocks.is_empty() {
            let p = self.para(vec![], vec![]);
            self.blocks.push(p);
        }
        // a container id reused after its run closed becomes a new container
        let mut used: HashSet<u32> = HashSet::new();
        let mut blocks_seen: HashSet<u32> = HashSet::new();
        let (mut prev_old, mut prev_new): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
        for i in 0..self.blocks.len() {
            let old = chain(&self.blocks[i].path);
            let k = common(&prev_old, &old);
            let mut new = prev_new[..k].to_vec();
            for &id in &old[k..] {
                let id = if used.insert(id) { id } else { self.fresh() };
                used.insert(id);
                new.push(id);
            }
            let mut at = 0;
            for f in self.blocks[i].path.iter_mut() {
                match f {
                    Frame::Quote { id } => {
                        *id = new[at];
                        at += 1;
                    }
                    Frame::Item { list, item, .. } => {
                        (*list, *item) = (new[at], new[at + 1]);
                        at += 2;
                    }
                }
            }
            if !blocks_seen.insert(self.blocks[i].id) {
                self.blocks[i].id = self.fresh();
                blocks_seen.insert(self.blocks[i].id);
            }
            (prev_old, prev_new) = (old, new);
        }
        // a list's attributes come from its first item
        let mut first: Vec<(u32, Option<u32>, bool)> = vec![];
        for b in self.blocks.iter_mut() {
            for f in b.path.iter_mut() {
                if let Frame::Item { list, order, tight, .. } = f {
                    match first.iter().find(|x| x.0 == *list) {
                        Some(&(_, o, t)) => (*order, *tight) = (o, t),
                        None => first.push((*list, *order, *tight)),
                    }
                }
            }
        }
        let last = self.blocks.last().expect("a doc has a block");
        if !last.path.is_empty() || last.kind != Kind::Paragraph {
            let p = self.para(vec![], vec![]);
            self.blocks.push(p);
            // lineBelow's appended transaction resets the input rule plugin, so ⌫ can't undo this rule
            self.rule = None;
        }
    }

    // ---- positions ----

    /// Each block's content start (a rule: its node position), and the doc's content size.
    pub fn layout(&self) -> (Vec<usize>, usize) {
        let (mut pos, mut prev, mut out) = (0, vec![], vec![]);
        for b in &self.blocks {
            let c = chain(&b.path);
            let k = common(&prev, &c);
            pos += prev.len() - k + c.len() - k;
            if b.kind == Kind::Rule {
                out.push(pos);
                pos += 1;
            } else {
                out.push(pos + 1);
                pos += b.content.len() + 2;
            }
            prev = c;
        }
        (out, pos + prev.len())
    }

    pub fn size(&self) -> usize {
        self.layout().1
    }

    /// The position of offset `off` in block `b`.
    pub fn pos(&self, b: usize, off: usize) -> usize {
        self.layout().0[b] + off
    }

    /// The textblock and offset at `pos`: between blocks, the start of the next one.
    pub fn at(&self, pos: usize) -> (usize, usize) {
        let (starts, _) = self.layout();
        let mut last = 0;
        for (i, b) in self.blocks.iter().enumerate() {
            if b.kind == Kind::Rule {
                continue;
            }
            last = i;
            if pos <= starts[i] + b.content.len() {
                return (i, pos.saturating_sub(starts[i]));
            }
        }
        (last, self.blocks[last].content.len())
    }

    /// `Selection.atStart(doc).from`
    pub fn start_pos(&self) -> usize {
        let i = self.blocks.iter().position(|b| b.kind != Kind::Rule).unwrap_or(0);
        self.layout().0[i]
    }

    /// `Selection.atEnd(doc).from`
    pub fn end_pos(&self) -> usize {
        let i = self.blocks.iter().rposition(|b| b.kind != Kind::Rule).unwrap_or(0);
        self.pos(i, self.blocks[i].content.len())
    }

    /// The textblock the selection's head is in, and the head's offset.
    pub fn cursor(&self) -> (usize, usize) {
        self.at(self.sel.head)
    }

    pub fn select(&mut self, anchor: usize, head: usize) {
        self.sel = Sel { anchor, head };
        self.stored = None;
        self.rule = None;
    }

    /// `$pos.marks()`: the marks text typed at `off` in block `b` gets (a link doesn't extend).
    pub fn marks_at(&self, b: usize, off: usize) -> Vec<Mark> {
        let c = &self.blocks[b].content;
        if c.is_empty() {
            return vec![];
        }
        let (main, other) = if off > 0 {
            (c.get(off - 1), c.get(off))
        } else {
            (c.first(), None)
        };
        let main = main.expect("offset inside the block");
        main.marks
            .iter()
            .filter(|m| !matches!(m, Mark::Link { .. }) || other.is_some_and(|o| o.marks.contains(m)))
            .cloned()
            .collect()
    }

    /// The marks typed text gets now: the stored marks, else those at the cursor.
    pub fn typing_marks(&self) -> Vec<Mark> {
        if let Some(s) = &self.stored {
            return s.clone();
        }
        let (b, o) = self.at(self.sel.from());
        if self.blocks[b].is_code() {
            vec![]
        } else {
            self.marks_at(b, o)
        }
    }

    // ---- edits (positions; the selection is the caller's) ----

    /// Delete `from..to`. Across blocks, the first block keeps its type and takes the last one's tail.
    pub fn delete(&mut self, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let (starts, _) = self.layout();
        let rules: HashSet<u32> = self
            .blocks
            .iter()
            .enumerate()
            .filter(|(b, block)| block.kind == Kind::Rule && starts[*b] >= from && starts[*b] < to)
            .map(|(_, block)| block.id)
            .collect();
        let ((b1, o1), (b2, o2)) = (self.at(from), self.at(to));
        if b1 == b2 {
            self.blocks[b1].content.drain(o1..o2.max(o1));
            self.blocks.retain(|block| !rules.contains(&block.id));
            return;
        }
        let tail = self.blocks[b2].content.split_off(o2);
        self.blocks[b1].content.truncate(o1);
        self.blocks.drain(b1 + 1..=b2);
        self.blocks[b1].content.extend(tail);
        self.sanitize(b1);
        self.blocks.retain(|block| !rules.contains(&block.id));
    }

    /// Insert inline content at `pos`; returns the position after it.
    pub fn insert(&mut self, pos: usize, items: Vec<Inl>) -> usize {
        let (b, o) = self.at(pos);
        let n = items.len();
        self.blocks[b].content.splice(o..o, items);
        self.sanitize(b);
        self.pos(b, o) + n
    }

    /// Replace the selection with `items`, cursor after them. Clears the stored marks.
    pub fn replace_sel(&mut self, items: Vec<Inl>) {
        let from = self.sel.from();
        self.delete(from, self.sel.to());
        let end = self.insert(from, items);
        self.sel = Sel::cursor(end);
        self.stored = None;
    }

    /// Type `text` at the selection with the typing marks (no input rules: see `rules::type_text`).
    pub fn insert_text(&mut self, text: &str) {
        let marks = self.typing_marks();
        self.replace_sel(chars(text, &marks));
    }

    /// Add `m` to the inline content in `from..to` (not in code blocks).
    pub fn add_mark(&mut self, from: usize, to: usize, m: &Mark) {
        self.each_inline(from, to, |i| i.marks = with_mark(&i.marks, m));
    }

    pub fn remove_mark(&mut self, from: usize, to: usize, m: &Mark) {
        self.each_inline(from, to, |i| i.marks = without_mark(&i.marks, m));
    }

    /// Whether any inline content in `from..to` has a mark of `m`'s type.
    pub fn has_mark(&self, from: usize, to: usize, m: &Mark) -> bool {
        let mut any = false;
        self.visit(from, to, |b, o| {
            any |= self.blocks[b].content[o].marks.iter().any(|x| x.same_type(m))
        });
        any
    }

    fn visit(&self, from: usize, to: usize, mut f: impl FnMut(usize, usize)) {
        let (starts, _) = self.layout();
        for (b, block) in self.blocks.iter().enumerate() {
            if block.is_code() || block.kind == Kind::Rule {
                continue;
            }
            for o in 0..block.content.len() {
                let p = starts[b] + o;
                if p >= from && p < to {
                    f(b, o);
                }
            }
        }
    }

    fn each_inline(&mut self, from: usize, to: usize, mut f: impl FnMut(&mut Inl)) {
        let mut at = vec![];
        self.visit(from, to, |b, o| at.push((b, o)));
        for (b, o) in at {
            f(&mut self.blocks[b].content[o]);
        }
    }

    /// `setBlockType`: to code, marks and leaves go (a mention keeps its text); from code, `\n` → space.
    pub fn set_kind(&mut self, b: usize, kind: Kind) {
        let was_code = self.blocks[b].is_code();
        self.blocks[b].kind = kind;
        if was_code && !self.blocks[b].is_code() {
            for i in self.blocks[b].content.iter_mut() {
                if i.atom == Atom::Char('\n') {
                    i.atom = Atom::Char(' ');
                }
            }
        }
        self.sanitize(b);
    }

    /// A code block holds plain text only; a heading `(text | image)*`.
    fn sanitize(&mut self, b: usize) {
        if let Kind::Heading(_) = self.blocks[b].kind {
            self.blocks[b].content.retain(|i| i.atom != Atom::Break);
        }
        if !self.blocks[b].is_code() {
            return;
        }
        let old = std::mem::take(&mut self.blocks[b].content);
        for i in old {
            match i.atom {
                Atom::Char(c) => self.blocks[b].content.push(Inl::ch(c, vec![])),
                Atom::Mention(id) => self.blocks[b].content.extend(chars(&mention_text(&id), &[])),
                Atom::Break | Atom::Image { .. } => {}
            }
        }
    }

    // ---- containers ----

    /// The index in `path` of the block's innermost list item.
    pub fn item_depth(&self, b: usize) -> Option<usize> {
        self.blocks[b].path.iter().rposition(Frame::is_item)
    }

    /// The blocks sharing block `b`'s containers up to `path[depth]` (inclusive): a contiguous range.
    pub fn run(&self, b: usize, depth: usize) -> std::ops::Range<usize> {
        let key = chain(&self.blocks[b].path[..=depth]);
        let same = |i: usize| self.blocks[i].path.len() > depth && chain(&self.blocks[i].path[..=depth]) == key;
        let mut s = b;
        while s > 0 && same(s - 1) {
            s -= 1;
        }
        let mut e = b + 1;
        while e < self.blocks.len() && same(e) {
            e += 1;
        }
        s..e
    }

    /// Whether block `b` is the first child of its innermost list item (where only a paragraph may go).
    pub fn first_in_item(&self, b: usize) -> bool {
        let p = &self.blocks[b].path;
        matches!(p.last(), Some(Frame::Item { .. })) && self.run(b, p.len() - 1).start == b
    }
}

/// What a mention pill reads as: the path, or `@login`.
pub fn mention_text(id: &str) -> String {
    match (id.strip_prefix("m:f:"), id.strip_prefix("m:p:")) {
        (Some(path), _) => path.to_string(),
        (_, Some(login)) => format!("@{login}"),
        _ => id.to_string(),
    }
}

fn tree(blocks: &[Block], depth: usize) -> Vec<Node<'_>> {
    let mut out = vec![];
    let mut i = 0;
    while i < blocks.len() {
        let b = &blocks[i];
        if b.path.len() <= depth {
            out.push(Node::Block(b));
            i += 1;
            continue;
        }
        let f = b.path[depth];
        let same = |x: &Block, by_item: bool| {
            x.path.len() > depth
                && match (x.path[depth], f) {
                    (Frame::Quote { id: a }, Frame::Quote { id: c }) => a == c,
                    (Frame::Item { list: a, item: ia, .. }, Frame::Item { list: c, item: ic, .. }) => {
                        a == c && (!by_item || ia == ic)
                    }
                    _ => false,
                }
        };
        let mut j = i + 1;
        while j < blocks.len() && same(&blocks[j], false) {
            j += 1;
        }
        match f {
            Frame::Quote { .. } => out.push(Node::Quote(tree(&blocks[i..j], depth + 1))),
            Frame::Item { order, tight, .. } => {
                let mut items = vec![];
                let mut s = i;
                while s < j {
                    let Frame::Item { item, checked, .. } = blocks[s].path[depth] else {
                        unreachable!()
                    };
                    let mut e = s + 1;
                    while e < j && matches!(blocks[e].path[depth], Frame::Item { item: x, .. } if x == item) {
                        e += 1;
                    }
                    items.push((checked, tree(&blocks[s..e], depth + 1)));
                    s = e;
                }
                out.push(Node::List { order, tight, items });
            }
        }
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_follow_prosemirror() {
        // doc > p("ab") ; bullet_list > item > p("c") ; p("")
        let d = Doc::new("ab\n\n* c");
        let (starts, size) = d.layout();
        // <p>ab</p> = 0..4; <ul><li><p>c</p></li></ul> starts at 4: content at 7; then <p></p>
        assert_eq!(starts, vec![1, 7, 12]);
        assert_eq!(size, 13);
        assert_eq!(d.at(8), (1, 1));
        assert_eq!(d.at(5), (1, 0));
        assert_eq!(d.child_count(), 3);
    }

    #[test]
    fn lines_round_trip_through_the_line_map() {
        let d = Doc::new("```ts\na\nb\n```\n\n> * one\n>\n>   two");
        let lines = d.lines();
        assert_eq!(lines.len(), 5); // a, b, one, two, line below
        assert_eq!(lines[0].0, lines[1].0);
        let back = Doc::from_lines(lines);
        assert_eq!(back.blocks, d.blocks);
    }

    #[test]
    fn fix_splits_reused_ids() {
        let mut d = Doc::new("* a\n* b");
        let p = d.para(vec![], vec![]);
        d.blocks.insert(1, p);
        d.fix();
        assert_eq!(d.child_count(), 4); // list, p, list, line below
    }
}
