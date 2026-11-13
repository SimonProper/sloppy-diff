//! owner: D5-WP8 — 50 §6.10: md round trip (D5-R110 parse, D5-R111 serialize, D5-R112 lossless, D5-R118)
//!
//! Parse is pulldown-cmark (I14) shaped like the old markdown-it setup (commonmark, html as text, images as
//! `!` + link, strikethrough, `[ ] ` tasks); serialize is prosemirror-markdown 1.13.9's
//! `defaultMarkdownSerializer` with the old app's task items and `~~` strike.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd, html};
use sloppy_core::js::{is_js_space, js_trim};
use std::ops::Range;

use super::doc::{Atom, Block, Doc, Frame, Inl, Kind, Mark, Node, chars, mention_text, with_mark};

// ---------------------------------------------------------------- parse

enum Ctx {
    Quote {
        id: u32,
        from: usize,
    },
    List {
        id: u32,
        order: Option<u32>,
        tight: Option<bool>,
    },
    /// `src`: where the item's marker starts in the source (task boxes)
    Item {
        id: u32,
        checked: Option<bool>,
        from: usize,
        fresh: bool,
        src: usize,
    },
}

struct Parse<'a> {
    src: &'a str,
    d: Doc,
    stack: Vec<Ctx>,
    cur: Option<Block>,
    marks: Vec<Mark>,
    /// the raw text of the HTML block being read
    html: Option<String>,
}

impl Parse<'_> {
    fn path(&self) -> Vec<Frame> {
        let mut out = vec![];
        let mut list = (0, None, false);
        for c in &self.stack {
            match *c {
                Ctx::Quote { id, .. } => out.push(Frame::Quote { id }),
                Ctx::List { id, order, tight } => list = (id, order, tight.unwrap_or(false)),
                Ctx::Item { id, checked, .. } => out.push(Frame::Item {
                    list: list.0,
                    item: id,
                    order: list.1,
                    tight: list.2,
                    checked,
                }),
            }
        }
        out
    }

    /// Before the first child of a list item: the list's tightness, decided on its first item
    /// (`listIsTight`: its first child is a paragraph without its own events).
    fn enter_child(&mut self, inline: bool) {
        let n = self.stack.len();
        let Some(Ctx::Item { fresh: true, .. }) = self.stack.last() else {
            return;
        };
        if let Some(Ctx::Item { fresh, .. }) = self.stack.last_mut() {
            *fresh = false;
        }
        if n >= 2
            && let Ctx::List { tight: t @ None, .. } = &mut self.stack[n - 2]
        {
            *t = Some(inline);
        }
    }

    fn open(&mut self, kind: Kind) {
        self.close();
        let b = Block {
            id: self.d.fresh(),
            path: self.path(),
            kind,
            content: vec![],
        };
        self.cur = Some(b);
    }

    fn close(&mut self) {
        let Some(mut b) = self.cur.take() else { return };
        if b.is_code() && b.content.last().is_some_and(|i| i.atom == Atom::Char('\n')) {
            b.content.pop();
        }
        // `[ ] ` or `[x] ` opening a list item's first paragraph makes it a task (not when escaped)
        let item = match self.stack.last() {
            Some(Ctx::Item { from, src, .. }) if *from == self.d.blocks.len() => Some(*src),
            _ => None,
        };
        let after_marker = |s: usize| {
            let rest = self.src[s..].trim_start_matches(|c: char| c.is_ascii_digit());
            rest.get(1..).unwrap_or("").trim_start_matches(is_js_space)
        };
        let src = item.map(after_marker).unwrap_or("");
        let boxed = |c: char| [Atom::Char('['), Atom::Char(c), Atom::Char(']'), Atom::Char(' ')];
        let plain = b.content.iter().take(4).all(|i| i.marks.is_empty());
        if b.kind == Kind::Paragraph && src.starts_with('[') && plain && b.content.len() >= 4 {
            let head: Vec<Atom> = b.content[..4].iter().map(|i| i.atom.clone()).collect();
            let checked = [' ', 'x', 'X']
                .into_iter()
                .find(|&c| head == boxed(c))
                .map(|c| c != ' ');
            if let Some(v) = checked {
                b.content.drain(..4);
                if let Some(Frame::Item { checked, .. }) = b.path.last_mut() {
                    *checked = Some(v);
                }
                if let Some(Ctx::Item { checked, .. }) = self.stack.last_mut() {
                    *checked = Some(v);
                }
            }
        }
        self.d.blocks.push(b);
    }

    fn inline(&mut self, items: Vec<Inl>) {
        if self.cur.is_none() {
            self.open(Kind::Paragraph);
        }
        self.cur.as_mut().expect("opened").content.extend(items);
    }

    fn text(&mut self, s: &str) {
        let marks = if self.cur.as_ref().is_some_and(Block::is_code) {
            vec![]
        } else {
            self.marks.clone()
        };
        self.inline(chars(s, &marks));
    }

    /// html is off: an HTML block is read as the markdown it is with no line opening on a tag (inline HTML is
    /// text anyway).
    fn html_block(&mut self, raw: &str) {
        let lines: Vec<String> = raw
            .trim_end_matches('\n')
            .split('\n')
            .map(|l| {
                if l.trim_start().starts_with('<') {
                    l.replacen('<', "\\<", 1)
                } else {
                    l.to_string()
                }
            })
            .collect();
        let sub = parse(&lines.join("\n"));
        let blocks = self.d.adopt(sub.blocks, &self.path());
        self.d.blocks.extend(blocks);
    }

    fn end_container(&mut self, from: usize) {
        self.close();
        if self.d.blocks.len() == from {
            let p = self.d.para(self.path(), vec![]);
            self.d.blocks.push(p);
        }
        self.stack.pop();
    }
}

/// D5-R110: markdown → doc (no line below; `Doc::new` adds it).
pub fn parse(md: &str) -> Doc {
    let mut p = Parse {
        src: md,
        d: Doc::from_blocks(vec![]),
        stack: vec![],
        cur: None,
        marks: vec![],
        html: None,
    };
    p.d.blocks.clear();
    // single `~` is subscript here, so that it stays text (markdown-it's strikethrough needs `~~`)
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_SUBSCRIPT;
    for (ev, range) in md_events(md, opts) {
        let inline = matches!(
            ev,
            Event::Text(_)
                | Event::Code(_)
                | Event::InlineHtml(_)
                | Event::SoftBreak
                | Event::HardBreak
                | Event::Start(
                    Tag::Emphasis
                        | Tag::Strong
                        | Tag::Strikethrough
                        | Tag::Subscript
                        | Tag::Link { .. }
                        | Tag::Image { .. }
                )
        );
        p.enter_child(inline);
        if let Some(raw) = p.html.as_mut() {
            match ev {
                Event::Html(t) => raw.push_str(&t),
                Event::End(TagEnd::HtmlBlock) => {
                    let raw = p.html.take().unwrap_or_default();
                    p.html_block(&raw);
                }
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Start(tag) => match tag {
                Tag::Paragraph => p.open(Kind::Paragraph),
                Tag::HtmlBlock => {
                    p.close();
                    p.html = Some(String::new());
                }
                Tag::Heading { level, .. } => p.open(Kind::Heading(heading_level(level))),
                Tag::CodeBlock(k) => p.open(Kind::Code(match k {
                    CodeBlockKind::Fenced(info) => js_trim(&info).to_string(),
                    CodeBlockKind::Indented => String::new(),
                })),
                Tag::BlockQuote(_) => {
                    p.close();
                    let id = p.d.fresh();
                    p.stack.push(Ctx::Quote {
                        id,
                        from: p.d.blocks.len(),
                    });
                }
                Tag::List(start) => {
                    p.close();
                    let id = p.d.fresh();
                    p.stack.push(Ctx::List {
                        id,
                        // `+start || 1`: a list from 0 reads as from 1
                        order: start.map(|n| (n as u32).max(1)),
                        tight: None,
                    });
                }
                Tag::Item => {
                    p.close();
                    let id = p.d.fresh();
                    p.stack.push(Ctx::Item {
                        id,
                        checked: None,
                        from: p.d.blocks.len(),
                        fresh: true,
                        src: range.start,
                    });
                }
                Tag::Emphasis => p.marks = with_mark(&p.marks, &Mark::Em),
                Tag::Strong => p.marks = with_mark(&p.marks, &Mark::Strong),
                Tag::Strikethrough => p.marks = with_mark(&p.marks, &Mark::Strike),
                Tag::Subscript => p.text("~"),
                Tag::Link {
                    link_type: LinkType::Email,
                    dest_url,
                    title,
                    ..
                } => p.marks = with_mark(&p.marks, &link(&format!("mailto:{dest_url}"), &title)),
                Tag::Link { dest_url, title, .. } => p.marks = with_mark(&p.marks, &link(&dest_url, &title)),
                // images are off: `![x](src)` reads as `!` and a link
                Tag::Image { dest_url, title, .. } => {
                    p.text("!");
                    p.marks = with_mark(&p.marks, &link(&dest_url, &title));
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock => p.close(),
                TagEnd::Subscript => p.text("~"),
                TagEnd::BlockQuote(_) | TagEnd::Item => {
                    let from = match p.stack.last() {
                        Some(Ctx::Quote { from, .. } | Ctx::Item { from, .. }) => *from,
                        _ => 0,
                    };
                    p.end_container(from);
                }
                TagEnd::List(_) => {
                    p.close();
                    p.stack.pop();
                }
                TagEnd::Emphasis => p.marks.retain(|m| *m != Mark::Em),
                TagEnd::Strong => p.marks.retain(|m| *m != Mark::Strong),
                TagEnd::Strikethrough => p.marks.retain(|m| *m != Mark::Strike),
                TagEnd::Link | TagEnd::Image => p.marks.retain(|m| !matches!(m, Mark::Link { .. })),
                _ => {}
            },
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => p.text(&t),
            Event::Code(t) => {
                let marks = with_mark(&p.marks, &Mark::Code);
                p.inline(chars(&t, &marks));
            }
            Event::SoftBreak | Event::HardBreak => {
                let marks = p.marks.clone();
                p.inline(vec![Inl {
                    atom: Atom::Break,
                    marks,
                }]);
            }
            Event::Rule => {
                p.open(Kind::Rule);
                p.close();
            }
            _ => {}
        }
    }
    p.close();
    let mut d = Doc::from_blocks(std::mem::take(&mut p.d.blocks));
    d.sel = super::doc::Sel::cursor(d.start_pos());
    d
}

fn heading_level(l: HeadingLevel) -> u8 {
    l as u8
}

/// pulldown-cmark's events, with each link markdown-it refuses (`validateLink`) as text around its content.
fn md_events(md: &str, opts: Options) -> Vec<(Event<'_>, Range<usize>)> {
    let mut out = vec![];
    let (mut refused, mut last) = (None, 0);
    for (ev, range) in Parser::new_ext(md, opts).into_offset_iter() {
        match &ev {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. })
                if refused.is_none() && !valid_link(dest_url) =>
            {
                let open = if matches!(ev, Event::Start(Tag::Image { .. })) {
                    2
                } else {
                    1
                };
                last = range.start + open;
                refused = Some(range.end);
                out.push((Event::Text(md[range.start..last].into()), range));
                continue;
            }
            Event::End(TagEnd::Link | TagEnd::Image) if refused == Some(range.end) => {
                out.push((Event::Text(md[last..range.end].into()), range));
                refused = None;
                continue;
            }
            _ => {}
        }
        if refused.is_some() {
            last = last.max(range.end);
        }
        out.push((ev, range));
    }
    out
}

/// markdown-it's `validateLink`: no `javascript:`, `vbscript:`, `file:` or non-image `data:` URLs.
fn valid_link(url: &str) -> bool {
    let u = js_trim(url).to_lowercase();
    let bad = ["vbscript:", "javascript:", "file:", "data:"]
        .iter()
        .any(|p| u.starts_with(p));
    !bad || ["gif", "png", "jpeg", "webp"]
        .iter()
        .any(|t| u.starts_with(&format!("data:image/{t};")))
}

/// markdown-it's `normalizeLink` (`mdurl.encode`): what isn't URL-safe percent-encoded, `%XX` kept.
// ponytail: no punycode for non-ASCII hostnames (markdown-it's `toASCII`); they stay percent-encoded.
fn normalize_link(url: &str) -> String {
    let b = url.as_bytes();
    let mut out = String::new();
    for (i, c) in url.char_indices() {
        let escaped = c == '%' && b.len() > i + 2 && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit();
        if c.is_ascii_alphanumeric() || ";/?:@&=+$,-_.!~*'()#".contains(c) || escaped {
            out.push(c);
        } else {
            for byte in c.to_string().bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

fn link(href: &str, title: &str) -> Mark {
    Mark::Link {
        href: normalize_link(href),
        title: (!title.is_empty()).then(|| title.to_string()),
    }
}

// ---------------------------------------------------------------- serialize

/// An inline node as prosemirror-markdown sees it: text runs with one mark set, breaks, images.
#[derive(Clone)]
enum Il {
    Text(String),
    Break,
    Image {
        src: String,
        alt: String,
        title: Option<String>,
    },
}

#[derive(Clone)]
struct INode {
    il: Il,
    marks: Vec<Mark>,
}

/// A block's content as ProseMirror text nodes: equal-mark chars merged, mentions as their text.
fn inline_nodes(content: &[Inl]) -> Vec<INode> {
    let mut out: Vec<INode> = vec![];
    let push_text = |out: &mut Vec<INode>, s: &str, marks: Vec<Mark>| match out.last_mut() {
        Some(INode {
            il: Il::Text(t),
            marks: m,
        }) if *m == marks => t.push_str(s),
        _ => out.push(INode {
            il: Il::Text(s.to_string()),
            marks,
        }),
    };
    for i in content {
        match &i.atom {
            Atom::Char(c) => push_text(&mut out, &c.to_string(), i.marks.clone()),
            Atom::Mention(id) => {
                let marks = if id.starts_with("m:f:") {
                    with_mark(&i.marks, &Mark::Code)
                } else {
                    i.marks.clone()
                };
                push_text(&mut out, &mention_text(id), marks);
            }
            Atom::Break => out.push(INode {
                il: Il::Break,
                marks: i.marks.clone(),
            }),
            Atom::Image { src, alt, title } => out.push(INode {
                il: Il::Image {
                    src: src.clone(),
                    alt: alt.clone(),
                    title: title.clone(),
                },
                marks: i.marks.clone(),
            }),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Closed {
    Block,
    Bullet,
    Ordered,
}

struct Ser {
    out: String,
    delim: String,
    closed: Option<Closed>,
    in_autolink: Option<bool>,
    at_block_start: bool,
    in_tight_list: bool,
}

fn mixable(m: &Mark) -> bool {
    !matches!(m, Mark::Code)
}

fn expels(m: &Mark) -> bool {
    matches!(m, Mark::Em | Mark::Strong | Mark::Strike)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `esc(str, start_of_line)` of D5-R111.
pub fn esc(s: &str, start_of_line: bool) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in cs.iter().enumerate() {
        if "`*\\~[]_".contains(c) {
            let inner_word = c == '_' && i > 0 && i + 1 < cs.len() && is_word(cs[i - 1]) && is_word(cs[i + 1]);
            if !inner_word {
                out.push('\\');
            }
        }
        out.push(c);
    }
    if !start_of_line {
        return out;
    }
    // ^(\+[ ]|[\-*>])
    if out.starts_with("+ ") || out.starts_with(['-', '*', '>']) {
        out.insert(0, '\\');
    }
    // ^(\s*)(#{1,6})(\s|$) → $1\$2$3
    let ws = out.len() - out.trim_start_matches(is_js_space).len();
    let hashes = out[ws..].chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && out[ws + hashes..].chars().next().is_none_or(is_js_space) {
        out.insert(ws, '\\');
    }
    // ^(\s*\d+)\.\s → $1\. (the \s becomes a space)
    let digits = out[ws..].chars().take_while(char::is_ascii_digit).count();
    let rest = &out[ws + digits..];
    if digits > 0 && rest.starts_with('.') && rest[1..].chars().next().is_some_and(is_js_space) {
        let after = &rest[1..];
        let skip = after.chars().next().map_or(0, char::len_utf8);
        out = format!("{}\\. {}", &out[..ws + digits], &after[skip..]);
    }
    out
}

fn backticks_for(n: &INode, side: i32) -> String {
    let mut len = 0;
    if let Il::Text(t) = &n.il {
        let mut run = 0;
        for c in t.chars() {
            run = if c == '`' { run + 1 } else { 0 };
            len = len.max(run);
        }
    }
    let mut r = String::from(if len > 0 && side > 0 { " `" } else { "`" });
    r.push_str(&"`".repeat(len));
    if len > 0 && side < 0 {
        r.push(' ');
    }
    r
}

fn is_plain_url(href: &str, title: &Option<String>, link: &Mark, parent: &[INode], index: usize) -> bool {
    let scheme = href.find(':').is_some_and(|i| i > 0 && href[..i].chars().all(is_word));
    if title.is_some() || !scheme {
        return false;
    }
    let n = &parent[index];
    if !matches!(&n.il, Il::Text(t) if t == href) || n.marks.last() != Some(link) {
        return false;
    }
    index == parent.len() - 1 || !parent[index + 1].marks.contains(link)
}

impl Ser {
    fn at_blank(&self) -> bool {
        self.out.is_empty() || self.out.ends_with('\n')
    }

    fn flush_close(&mut self, size: usize) {
        if self.closed.take().is_some() {
            if !self.at_blank() {
                self.out.push('\n');
            }
            let d = self.delim.trim_end_matches(is_js_space).to_string();
            for _ in 1..size {
                self.out.push_str(&d);
                self.out.push('\n');
            }
        }
    }

    fn write(&mut self, content: &str) {
        self.flush_close(2);
        if !self.delim.is_empty() && self.at_blank() {
            let d = self.delim.clone();
            self.out.push_str(&d);
        }
        self.out.push_str(content);
    }

    fn text(&mut self, text: &str, escape: bool) {
        let lines: Vec<&str> = text.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            self.write("");
            // escape `!` in front of links
            if !escape && line.starts_with('[') {
                let tail: Vec<char> = self.out.chars().rev().take(2).collect();
                if tail.first() == Some(&'!') && tail.get(1) != Some(&'\\') {
                    self.out.pop();
                    self.out.push_str("\\!");
                }
            }
            if escape {
                let e = esc(line, self.at_block_start);
                self.out.push_str(&e);
            } else {
                self.out.push_str(line);
            }
            if i != lines.len() - 1 {
                self.out.push('\n');
            }
        }
    }

    fn wrap_block(&mut self, delim: &str, first: Option<&str>, closed: Closed, f: impl FnOnce(&mut Ser)) {
        let old = self.delim.clone();
        self.write(first.unwrap_or(delim));
        self.delim.push_str(delim);
        f(self);
        self.delim = old;
        self.closed = Some(closed);
    }

    fn render_content(&mut self, nodes: &[Node]) {
        for n in nodes {
            self.render(n);
        }
    }

    fn render(&mut self, n: &Node) {
        match n {
            Node::Quote(children) => self.wrap_block("> ", None, Closed::Block, |s| s.render_content(children)),
            Node::List { order, tight, items } => self.render_list(*order, *tight, items),
            Node::Block(b) => match &b.kind {
                Kind::Code(params) => {
                    let text: String = b.content.iter().map(Inl::text_char).collect();
                    let mut longest = 0;
                    let mut run = 0;
                    for c in text.chars() {
                        run = if c == '`' { run + 1 } else { 0 };
                        longest = longest.max(run);
                    }
                    let fence = if longest >= 3 {
                        "`".repeat(longest + 1)
                    } else {
                        "```".to_string()
                    };
                    self.write(&format!("{fence}{params}\n"));
                    self.text(&text, false);
                    self.write("\n");
                    self.write(&fence);
                    self.closed = Some(Closed::Block);
                }
                Kind::Heading(l) => {
                    self.write(&format!("{} ", "#".repeat(*l as usize)));
                    self.render_inline(&b.content, false);
                    self.closed = Some(Closed::Block);
                }
                Kind::Rule => {
                    self.write("---");
                    self.closed = Some(Closed::Block);
                }
                Kind::Paragraph => {
                    self.render_inline(&b.content, true);
                    self.closed = Some(Closed::Block);
                }
            },
        }
    }

    fn render_list(&mut self, order: Option<u32>, tight: bool, items: &[(Option<bool>, Vec<Node>)]) {
        let ty = if order.is_some() {
            Closed::Ordered
        } else {
            Closed::Bullet
        };
        if self.closed == Some(ty) {
            self.flush_close(3);
        } else if self.in_tight_list {
            self.flush_close(1);
        }
        let prev = self.in_tight_list;
        self.in_tight_list = tight;
        let (delim, first): (String, Box<dyn Fn(usize) -> String>) = match order {
            None => ("  ".into(), Box::new(|_| "* ".into())),
            Some(start) => {
                let max_w = (start as usize + items.len() - 1).to_string().len();
                (
                    " ".repeat(max_w + 2),
                    Box::new(move |i| format!("{:>max_w$}. ", start as usize + i)),
                )
            }
        };
        for (i, (checked, children)) in items.iter().enumerate() {
            if i > 0 && tight {
                self.flush_close(1);
            }
            self.wrap_block(&delim, Some(&first(i)), ty, |s| {
                if let Some(c) = checked {
                    s.write(if *c { "[x] " } else { "[ ] " });
                }
                s.render_content(children);
            });
        }
        self.in_tight_list = prev;
    }

    fn mark_string(&mut self, m: &Mark, open: bool, parent: &[INode], index: usize) -> String {
        match m {
            Mark::Em => "*".into(),
            Mark::Strong => "**".into(),
            Mark::Strike => "~~".into(),
            Mark::Code => {
                if open {
                    backticks_for(&parent[index], -1)
                } else {
                    backticks_for(&parent[index - 1], 1)
                }
            }
            Mark::Link { href, title } => {
                if open {
                    let auto = is_plain_url(href, title, m, parent, index);
                    self.in_autolink = Some(auto);
                    if auto { "<" } else { "[" }.into()
                } else {
                    let auto = self.in_autolink.take().unwrap_or(false);
                    if auto {
                        ">".into()
                    } else {
                        let mut s = String::from("](");
                        for c in href.chars() {
                            if matches!(c, '(' | ')' | '"') {
                                s.push('\\');
                            }
                            s.push(c);
                        }
                        if let Some(t) = title {
                            s.push_str(&format!(" \"{}\"", t.replace('"', "\\\"")));
                        }
                        s.push(')');
                        s
                    }
                }
            }
        }
    }

    fn is_mark_ahead(parent: &[INode], mut index: usize, marks: &[Mark]) -> bool {
        loop {
            let Some(next) = parent.get(index) else { return false };
            if !matches!(next.il, Il::Break) {
                return next.marks.len() >= marks.len() && next.marks[..marks.len()] == *marks;
            }
            index += 2;
        }
    }

    fn render_inline(&mut self, content: &[Inl], from_block_start: bool) {
        let parent = inline_nodes(content);
        self.at_block_start = from_block_start;
        let mut active: Vec<Mark> = vec![];
        let mut trailing = String::new();
        for index in 0..=parent.len() {
            let mut node = parent.get(index).cloned();
            let mut marks = node.as_ref().map(|n| n.marks.clone()).unwrap_or_default();
            if let Some(INode { il: Il::Break, .. }) = &node {
                marks.retain(|m| {
                    let Some(next) = parent.get(index + 1) else {
                        return false;
                    };
                    next.marks.contains(m) && !matches!(&next.il, Il::Text(t) if js_trim(t).is_empty())
                });
            }
            let inner = marks.last().cloned();
            let no_esc = inner == Some(Mark::Code);
            let len = marks.len() - usize::from(no_esc);

            // reorder mixable marks to match the open ones
            let mut i = 0;
            'outer: while i < len {
                let mark = marks[i].clone();
                if !mixable(&mark) {
                    break;
                }
                for j in 0..active.len() {
                    if !mixable(&active[j]) {
                        break;
                    }
                    if mark == active[j] {
                        if i > j {
                            marks = [
                                &marks[..j],
                                std::slice::from_ref(&mark),
                                &marks[j..i],
                                &marks[i + 1..len],
                            ]
                            .concat();
                        } else if j > i {
                            marks = [
                                &marks[..i],
                                &marks[i + 1..j],
                                std::slice::from_ref(&mark),
                                &marks[j..len],
                            ]
                            .concat();
                        }
                        i += 1;
                        continue 'outer;
                    }
                }
                i += 1;
            }

            let mut keep = 0;
            while keep < active.len().min(len) && marks[keep] == active[keep] {
                keep += 1;
            }

            let mut leading = std::mem::take(&mut trailing);
            let is_text = matches!(&node, Some(INode { il: Il::Text(_), .. }));
            if is_text && marks.iter().any(|m| expels(m) && !active[..keep].contains(m)) {
                let Some(INode { il: Il::Text(t), .. }) = &node else {
                    unreachable!()
                };
                let rest = t.trim_start_matches(is_js_space);
                let lead = &t[..t.len() - rest.len()];
                if !lead.is_empty() {
                    leading.push_str(lead);
                    let rest = rest.to_string();
                    node = node.filter(|_| !rest.is_empty()).map(|mut n| {
                        n.il = Il::Text(rest);
                        n
                    });
                    if node.is_none() {
                        marks = active.clone();
                    }
                }
            }
            let is_text = matches!(&node, Some(INode { il: Il::Text(_), .. }));
            if is_text
                && marks
                    .iter()
                    .enumerate()
                    .any(|(i, m)| expels(m) && !Self::is_mark_ahead(&parent, index + 1, &marks[..=i]))
            {
                let Some(INode { il: Il::Text(t), .. }) = &node else {
                    unreachable!()
                };
                let rest = t.trim_end_matches(is_js_space);
                let trail = &t[rest.len()..];
                if !trail.is_empty() {
                    trailing = trail.to_string();
                    let rest = rest.to_string();
                    node = node.filter(|_| !rest.is_empty()).map(|mut n| {
                        n.il = Il::Text(rest);
                        n
                    });
                    if node.is_none() {
                        marks = active.clone();
                    }
                }
            }

            if node.is_some() || index == parent.len() {
                while keep < active.len() {
                    let m = active.pop().expect("open mark");
                    let s = self.mark_string(&m, false, &parent, index);
                    self.text(&s, false);
                }
            }
            if !leading.is_empty() {
                self.text(&leading, true);
            }
            if let Some(n) = node {
                while active.len() < len {
                    let add = marks[active.len()].clone();
                    active.push(add.clone());
                    let s = self.mark_string(&add, true, &parent, index);
                    self.text(&s, false);
                    self.at_block_start = false;
                }
                match &n.il {
                    Il::Text(t) if no_esc => {
                        let inner = inner.as_ref().expect("code mark");
                        let open = self.mark_string(inner, true, &parent, index);
                        let close = self.mark_string(inner, false, &parent, index + 1);
                        self.text(&format!("{open}{t}{close}"), false);
                    }
                    Il::Text(t) => {
                        let escape = self.in_autolink != Some(true);
                        self.text(t, escape);
                    }
                    Il::Break => {
                        if parent[index + 1..].iter().any(|x| !matches!(x.il, Il::Break)) {
                            self.write("\\\n");
                        }
                    }
                    Il::Image { src, alt, title } => {
                        let mut s = format!("![{}](", esc(alt, false));
                        for c in src.chars() {
                            if matches!(c, '(' | ')') {
                                s.push('\\');
                            }
                            s.push(c);
                        }
                        if let Some(t) = title {
                            s.push_str(&format!(" \"{}\"", t.replace('"', "\\\"")));
                        }
                        s.push(')');
                        self.write(&s);
                    }
                }
                self.at_block_start = false;
            }
        }
        self.at_block_start = false;
    }
}

/// D5-R111: doc → markdown.
pub fn serialize(doc: &Doc) -> String {
    serialize_nodes(&doc.tree())
}

pub fn serialize_nodes(nodes: &[Node]) -> String {
    let mut s = Ser {
        out: String::new(),
        delim: String::new(),
        closed: None,
        in_autolink: None,
        at_block_start: false,
        in_tight_list: false,
    };
    s.render_content(nodes);
    s.out
}

// ---------------------------------------------------------------- lossless

/// GitHub's reading of `md` as HTML (D5-R102 flavour: tables, strike, tasks, breaks); None when it has raw HTML.
fn render_gh(md: &str) -> Option<String> {
    // single `~` as subscript, written back as text: GitHub's strikethrough needs `~~` too
    let opts =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_SUBSCRIPT;
    let mut events = vec![];
    let mut code_nl = true;
    for (ev, _) in md_events(md, opts) {
        match ev {
            Event::Html(_) | Event::InlineHtml(_) | Event::Start(Tag::HtmlBlock) => return None,
            Event::SoftBreak => events.push(Event::HardBreak),
            Event::Start(Tag::Subscript) | Event::End(TagEnd::Subscript) => events.push(Event::Text("~".into())),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => events.push(Event::Start(Tag::Link {
                link_type,
                dest_url: normalize_link(&dest_url).into(),
                title,
                id,
            })),
            // code ends with a newline, also an indented block at the end of the input (as markdown-it has it)
            Event::Text(t) => {
                code_nl = t.ends_with('\n');
                events.push(Event::Text(t));
            }
            Event::End(TagEnd::CodeBlock) => {
                if !code_nl {
                    events.push(Event::Text("\n".into()));
                }
                events.push(Event::End(TagEnd::CodeBlock));
            }
            Event::Start(Tag::CodeBlock(k)) => {
                code_nl = true;
                events.push(Event::Start(Tag::CodeBlock(k)));
            }
            ev => events.push(ev),
        }
    }
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    Some(out)
}

/// D5-R112: does `md` survive parse → serialize unchanged (GitHub flavour)? D7, D8.
pub fn lossless(md: &str) -> bool {
    match render_gh(md) {
        Some(a) => render_gh(&serialize(&parse(md))).is_some_and(|b| a == b),
        None => false,
    }
}

/// D5-R118: what follows the last `.` of the basename; "" when the dot is first or there is none.
pub fn extension_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or("");
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(md: &str) -> String {
        serialize(&parse(md))
    }

    #[test]
    fn extension() {
        assert_eq!(extension_of("src/a.ts"), "ts");
        assert_eq!(extension_of("src/.env"), "");
        assert_eq!(extension_of("a.b/Makefile"), "");
        assert_eq!(extension_of("x.typescript"), "typescript");
    }

    #[test]
    fn escapes() {
        assert_eq!(esc("snake_case *x*", false), "snake_case \\*x\\*");
        assert_eq!(esc("_a_", false), "\\_a\\_");
        assert_eq!(esc("- a", true), "\\- a");
        assert_eq!(esc("# a", true), "\\# a");
        assert_eq!(esc("12. a", true), "12\\. a");
        assert_eq!(esc("+ a", true), "\\+ a");
    }

    #[test]
    fn blocks_round_trip() {
        for md in [
            "# Title\n\nbody",
            "> quote\n>\n> more",
            "1. a\n2. b",
            " 9. a\n10. b",
            "* a\n\n  b\n\n* c",
            "* a\n  * b\n* c",
            "---",
            "````\n```\n````",
            "[x](https://a.test \"t\") and <https://a.test>",
            "**a *b***",
            "`` a`b ``",
        ] {
            assert_eq!(rt(md), md, "{md}");
        }
    }

    #[test]
    fn whitespace_goes_outside_marks() {
        let d = parse("a** b **c");
        // not strong in CommonMark: stays text
        assert_eq!(serialize(&d), "a\\*\\* b \\*\\*c");
        let mut d = Doc::new("a b c");
        d.add_mark(2, 5, &Mark::Strong); // " b " → strong
        assert_eq!(serialize(&d), "a **b** c");
    }

    #[test]
    fn empty_and_loose_items() {
        assert_eq!(rt("* \n* b"), "* \n\n* b");
        assert_eq!(rt("1. a\n\n2. b"), "1. a\n\n2. b");
    }
}
