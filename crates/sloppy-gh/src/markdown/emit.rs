//! owner: D7-WP2 — 70 §6.6 D7-R53..R54b: the sanitiser walk, DOM → CommonMark + GFM

use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Node};
use sloppy_core::types::Language;

use super::known::{Known, upload_id};
use crate::images::from_github;

static ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9#]+;").unwrap());
// CommonMark decodes entities in destinations and titles too
static AMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&([A-Za-z0-9#]+;)").unwrap());
static LIST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:- |[0-9]+\. )").unwrap());

/// The internal HTML → the sanitised Markdown: blocks joined by a blank line, no trailing newline.
pub(super) fn emit(html: &str, k: &Known) -> String {
    let doc = Html::parse_fragment(html);
    let mut w = Walk { k, n: 0, marker: None };
    w.blocks(doc.root_element()).join("\n\n")
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Drop,
    Block,
    Inline,
    Plain,
}

fn kind(name: &str) -> Kind {
    match name {
        "script" | "style" | "textarea" | "option" | "xmp" => Kind::Drop,
        "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "ul" | "menu" | "ol" | "li" | "pre" | "hr"
        | "table" | "caption" | "details" | "summary" | "address" | "article" | "aside" | "footer" | "header"
        | "hgroup" | "main" | "nav" | "section" | "figure" | "figcaption" | "div" | "dl" | "dd" | "dt" => Kind::Block,
        "strong" | "b" | "em" | "i" | "cite" | "dfn" | "var" | "del" | "s" | "code" | "kbd" | "samp" | "tt" | "br"
        | "a" | "img" | "video" | "input" | "q" => Kind::Inline,
        // u, ins, mark, sub, sup, small, span, … and unknown tags: their content, unwrapped
        _ => Kind::Plain,
    }
}

enum Piece {
    Text(String),
    Block(String),
}

/// Inline Markdown being written, split where an image (a block in kit Markdown) lands.
#[derive(Default)]
struct Sink(Vec<Piece>);

impl Sink {
    /// Already-Markdown inline text. Collapsed whitespace stays collapsed across the join.
    fn raw(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let Some(Piece::Text(buf)) = self.0.last_mut() else {
            self.0.push(Piece::Text(s.to_string()));
            return;
        };
        let s = if buf.ends_with([' ', '\n']) {
            s.strip_prefix(' ').unwrap_or(s)
        } else {
            s
        };
        // `!` before a link would make it an image
        if buf.ends_with('!') && s.starts_with('[') {
            buf.pop();
            buf.push_str("\\!");
        }
        buf.push_str(s);
    }

    fn text(&mut self, t: &str) {
        let boundary = match self.0.last() {
            Some(Piece::Text(buf)) => buf.len(),
            _ => 0,
        };
        self.raw(&esc(&collapse(t)));
        // Unwrapped DOM nodes can complete an entity across text-node boundaries.
        // Escape the joined spelling too, or the Markdown parser decodes it a second time.
        if let Some(Piece::Text(buf)) = self.0.last_mut()
            && let Some(at) = buf.rfind('&')
            && at < boundary
            && let Some(entity) = ENTITY.find(&buf[at + 1..])
            && at + 1 + entity.end() > boundary
            && buf[..at].chars().rev().take_while(|&c| c == '\\').count() % 2 == 0
        {
            buf.insert(at, '\\');
        }
    }

    fn hard_break(&mut self) {
        if let Some(Piece::Text(buf)) = self.0.last_mut() {
            buf.truncate(buf.trim_end_matches(' ').len());
        }
        self.raw("\\\n");
    }

    fn block(&mut self, b: String) {
        self.0.push(Piece::Block(b));
    }

    /// `inner` with `open`/`close` around each text run; edge spaces move outside, empty runs emit nothing.
    fn wrapped(&mut self, inner: Sink, open: &str, close: &str) {
        for p in inner.0 {
            match p {
                Piece::Text(t) => {
                    let core = t.trim_matches(' ');
                    if core.is_empty() {
                        self.raw(if t.is_empty() { "" } else { " " });
                        continue;
                    }
                    if t.starts_with(' ') {
                        self.raw(" ");
                    }
                    self.raw(&format!("{open}{core}{close}"));
                    if t.ends_with(' ') {
                        self.raw(" ");
                    }
                }
                Piece::Block(b) => self.block(b),
            }
        }
    }

    /// Text runs become paragraphs (trimmed, line starts escaped); empty ones are dropped.
    fn flush(self, out: &mut Vec<String>) {
        for p in self.0 {
            match p {
                Piece::Text(t) => {
                    let t = trim_block(&t);
                    if !t.is_empty() {
                        out.push(t.split('\n').map(esc_line).collect::<Vec<_>>().join("\n"));
                    }
                }
                Piece::Block(b) => out.push(b),
            }
        }
    }
}

fn trim_block(mut t: &str) -> &str {
    loop {
        let s = t.trim_matches(' ');
        let s = s.strip_prefix("\\\n").unwrap_or(s);
        let s = s.strip_suffix("\\\n").unwrap_or(s);
        if s.len() == t.len() {
            return s;
        }
        t = s;
    }
}

/// Whitespace runs → one space, as a browser does.
fn collapse(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        if c.is_ascii_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// D7-R54b `esc`: Markdown punctuation, and `&` where it would start an entity.
fn esc(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for (i, c) in t.char_indices() {
        if "\\`*_[]<>~|".contains(c) || (c == '&' && ENTITY.is_match(&t[i + 1..])) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// D7-R54b: a line can't start a heading, list, setext underline or ordered item.
fn esc_line(line: &str) -> String {
    if line.starts_with(['#', '+', '-', '=']) {
        return format!("\\{line}");
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && line[digits..].starts_with(['.', ')']) {
        return format!("{}\\{}", &line[..digits], &line[digits..]);
    }
    line.to_string()
}

/// A `<…>` link destination.
fn url(u: &str) -> String {
    let mut out = String::from("<");
    for c in u.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\\' => out.push_str("%5C"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
    out.push('>');
    AMP.replace_all(&out, r"\&$1").into_owned()
}

/// D7-R54 `allowed`: absolute http(s)/ftp/mailto/tel, `//x` as https; anything else is no link.
fn allowed(href: &str) -> Option<String> {
    let href = href.trim_matches(|c: char| c.is_ascii_whitespace());
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let scheme = href.split_once(':')?.0;
    ["http", "https", "ftp", "mailto", "tel"]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(scheme))
        .then(|| href.to_string())
}

fn longest_run(t: &str, c: char) -> usize {
    t.split(|x| x != c).map(str::len).max().unwrap_or(0)
}

fn fence(info: &str, text: &str) -> String {
    let f = "`".repeat((longest_run(text, '`') + 1).max(3));
    if text.is_empty() {
        format!("{f}{info}\n{f}")
    } else {
        format!("{f}{info}\n{text}\n{f}")
    }
}

fn code_span(text: &str) -> String {
    let t = collapse(text);
    if t.is_empty() {
        return t;
    }
    let f = "`".repeat(longest_run(&t, '`') + 1);
    let pad = if t.starts_with(['`', ' ']) || t.ends_with(['`', ' ']) {
        " "
    } else {
        ""
    };
    format!("{f}{pad}{t}{pad}{f}")
}

fn quote(blocks: Vec<String>) -> Vec<String> {
    if blocks.is_empty() {
        return blocks;
    }
    let q = blocks
        .join("\n\n")
        .split('\n')
        .map(|l| {
            if l.is_empty() {
                ">".to_string()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    vec![q]
}

/// `|` escaped unless an odd run of backslashes already escapes it.
fn cell_pipes(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut slashes = 0;
    for c in t.chars() {
        if c == '|' && slashes % 2 == 0 {
            out.push('\\');
        }
        slashes = if c == '\\' { slashes + 1 } else { 0 };
        out.push(c);
    }
    out
}

fn elements<'a>(r: ElementRef<'a>, name: &'a str) -> impl Iterator<Item = ElementRef<'a>> + 'a {
    r.child_elements().filter(move |c| c.value().name() == name)
}

struct Walk<'k, 'a> {
    k: &'k Known,
    /// suggestion blocks seen, indexing `k.replaced`
    n: usize,
    /// the checkbox that is the current list item's task marker
    marker: Option<ElementRef<'a>>,
}

impl<'a> Walk<'_, 'a> {
    /// An element's children as blocks; inline content met here forms implicit paragraphs.
    fn blocks(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let mut out = Vec::new();
        let mut para = Sink::default();
        self.block_children(r, &mut out, &mut para);
        para.flush(&mut out);
        out
    }

    fn block_children(&mut self, r: ElementRef<'a>, out: &mut Vec<String>, para: &mut Sink) {
        for c in r.children() {
            match c.value() {
                Node::Text(t) => para.text(t),
                Node::Element(e) => {
                    let c = ElementRef::wrap(c).unwrap();
                    match kind(e.name()) {
                        Kind::Drop => {}
                        Kind::Plain => self.block_children(c, out, para),
                        Kind::Inline => self.inline(c, para),
                        Kind::Block => {
                            std::mem::take(para).flush(out);
                            out.extend(self.block(c).into_iter().filter(|b| !b.is_empty()));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn block(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let e = r.value();
        match e.name() {
            "p" if e.classes().any(|c| c == "markdown-alert-title") => self.bold(r),
            "dt" | "summary" => self.bold(r),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.heading(r),
            "blockquote" => quote(self.blocks(r)),
            "div" if is_alert(r) => quote(self.blocks(r)),
            "ul" | "menu" => self.list(r, None),
            "ol" => self.list(
                r,
                Some(r.attr("start").and_then(|s| s.trim().parse().ok()).unwrap_or(1)),
            ),
            "pre" => self.pre(r),
            "hr" => vec!["---".into()],
            "table" => self.table(r),
            _ => self.blocks(r),
        }
    }

    fn inline_children(&mut self, r: ElementRef<'a>, sink: &mut Sink) {
        for c in r.children() {
            match c.value() {
                Node::Text(t) => sink.text(t),
                Node::Element(_) => self.inline(ElementRef::wrap(c).unwrap(), sink),
                _ => {}
            }
        }
    }

    fn wrap(&mut self, r: ElementRef<'a>, sink: &mut Sink, open: &str, close: &str) {
        let mut inner = Sink::default();
        self.inline_children(r, &mut inner);
        sink.wrapped(inner, open, close);
    }

    fn inline(&mut self, r: ElementRef<'a>, sink: &mut Sink) {
        let name = r.value().name();
        match name {
            "strong" | "b" => self.wrap(r, sink, "**", "**"),
            "em" | "i" | "cite" | "dfn" | "var" => self.wrap(r, sink, "*", "*"),
            "del" | "s" => self.wrap(r, sink, "~~", "~~"),
            "q" => self.wrap(r, sink, "“", "”"),
            "code" | "kbd" | "samp" | "tt" => sink.raw(&code_span(&r.text().collect::<String>())),
            "br" => sink.hard_break(),
            "a" => self.link(r, sink),
            "img" => {
                let src = self.k.resolve(r.attr("src").unwrap_or(""));
                if from_github(&src) {
                    let alt = esc(collapse(r.attr("alt").unwrap_or("")).trim_matches(' '));
                    let title = r
                        .attr("title")
                        .map(|t| {
                            let t = collapse(t).replace('\\', "\\\\").replace('"', "\\\"");
                            format!(" \"{}\"", AMP.replace_all(&t, r"\&$1"))
                        })
                        .unwrap_or_default();
                    sink.block(format!("![{alt}]({}{title})", url(&src)));
                }
            }
            "video" => {
                let src = self.k.resolve(r.attr("src").unwrap_or(""));
                if from_github(&src) {
                    sink.raw(&format!("[▶ Video]({})", url(&src)));
                }
            }
            "input" if r.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) => {
                let checked = r.attr("checked").is_some();
                if self.marker == Some(r) {
                    sink.raw(if checked { "[x] " } else { "[ ] " });
                } else {
                    sink.raw(if checked { "☑" } else { "☐" });
                }
            }
            _ => match kind(name) {
                Kind::Drop | Kind::Inline => {}
                Kind::Plain => self.inline_children(r, sink),
                // a block inside inline content (a table cell, a `<b><p>`): its text, spaced
                Kind::Block => {
                    sink.raw(" ");
                    self.inline_children(r, sink);
                    sink.raw(" ");
                }
            },
        }
    }

    fn link(&mut self, r: ElementRef<'a>, sink: &mut Sink) {
        let href = r.attr("href");
        // a bare link to an uploaded video stands for the video
        if let Some(up) = href.and_then(upload_id).and_then(|id| self.k.uploads.get(id))
            && up.video
            && from_github(&up.src)
        {
            sink.raw(&format!("[▶ Video]({})", url(&up.src)));
            return;
        }
        match href.and_then(allowed) {
            Some(u) => self.wrap(r, sink, "[", &format!("]({})", url(&u))),
            None => self.inline_children(r, sink),
        }
    }

    fn bold(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let mut s = Sink::default();
        self.wrap(r, &mut s, "**", "**");
        let mut out = Vec::new();
        s.flush(&mut out);
        out
    }

    fn heading(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let level: usize = r.value().name()[1..].parse().unwrap_or(1);
        let mut s = Sink::default();
        self.inline_children(r, &mut s);
        s.0.into_iter()
            .filter_map(|p| match p {
                Piece::Text(t) => {
                    let t = collapse(&t.replace("\\\n", " "));
                    let t = t.trim_matches(' ');
                    // a trailing `#` would close the heading
                    let t = t.strip_suffix('#').map_or_else(|| t.to_string(), |h| format!("{h}\\#"));
                    (!t.is_empty()).then(|| format!("{} {t}", "#".repeat(level)))
                }
                Piece::Block(b) => Some(b),
            })
            .collect()
    }

    fn list(&mut self, r: ElementRef<'a>, start: Option<i64>) -> Vec<String> {
        let mut items = Vec::new();
        for c in r.child_elements() {
            if kind(c.value().name()) == Kind::Drop {
                continue;
            }
            self.marker = task_marker(c).flatten();
            items.push(self.blocks(c));
            self.marker = None;
        }
        if items.is_empty() {
            return Vec::new();
        }
        // tight when every item is one block, nested lists aside
        let tight = items.iter().all(|b| b.iter().skip(1).all(|x| LIST.is_match(x)));
        let mut out = Vec::new();
        for (n, blocks) in (start.unwrap_or(0)..).zip(items) {
            let marker = if start.is_some() {
                format!("{n}. ")
            } else {
                "- ".to_string()
            };
            let mut body = String::new();
            for (i, b) in blocks.iter().enumerate() {
                if i > 0 {
                    body += if LIST.is_match(b) { "\n" } else { "\n\n" };
                }
                body += b;
            }
            let pad = " ".repeat(marker.len());
            let item: Vec<String> = body
                .split('\n')
                .enumerate()
                .map(|(i, l)| match (i, l.is_empty()) {
                    (0, _) => format!("{marker}{l}"),
                    (_, true) => String::new(),
                    _ => format!("{pad}{l}"),
                })
                .collect();
            out.push(item.join("\n").trim_end().to_string());
        }
        vec![out.join(if tight { "\n" } else { "\n\n" })]
    }

    fn pre(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let mut code: String = r.text().collect();
        if code.ends_with('\n') {
            code.pop();
        }
        match r.attr("lang") {
            Some("suggestion") => {
                let old = self.k.replaced.get(self.n).cloned().flatten();
                self.n += 1;
                let mut lines: Vec<String> = Vec::new();
                // a blank line replaced is still one; an empty suggestion deletes the lines
                if let Some(old) = old {
                    lines.extend(old.split('\n').map(|l| format!("-{l}")));
                }
                if !code.is_empty() {
                    lines.extend(code.split('\n').map(|l| format!("+{l}")));
                }
                vec!["**Suggested change**".into(), fence("diff", &lines.join("\n"))]
            }
            Some(lang) if Language::from_name(lang).is_some() => vec![fence(lang, &code)],
            _ => vec![fence("", &code)],
        }
    }

    fn table(&mut self, r: ElementRef<'a>) -> Vec<String> {
        let mut out = Vec::new();
        let (mut head, mut body) = (Vec::new(), Vec::new());
        for c in r.child_elements() {
            match c.value().name() {
                "caption" => out.extend(self.blocks(c)),
                "thead" => head.extend(elements(c, "tr")),
                "tbody" | "tfoot" => body.extend(elements(c, "tr")),
                "tr" => body.push(c),
                _ => {}
            }
        }
        let mut rows: Vec<ElementRef> = head.into_iter().chain(body).collect();
        if rows.is_empty() {
            return out;
        }
        let header = rows.remove(0);
        let cells = |w: &mut Self, tr: ElementRef<'a>| -> Vec<(String, Option<&'a str>)> {
            tr.child_elements()
                .filter(|c| matches!(c.value().name(), "th" | "td"))
                .map(|c| (w.cell(c), c.attr("align")))
                .collect()
        };
        let header = cells(self, header);
        let rows: Vec<Vec<String>> = rows
            .into_iter()
            .map(|tr| cells(self, tr).into_iter().map(|c| c.0).collect())
            .collect();
        let cols = rows
            .iter()
            .map(Vec::len)
            .chain([header.len()])
            .max()
            .unwrap_or(0)
            .max(1);
        let line = |cells: Vec<String>| {
            let mut cells = cells;
            cells.resize(cols, String::new());
            format!("| {} |", cells.join(" | "))
        };
        let delim = (0..cols)
            .map(|i| {
                match header.get(i).and_then(|h| h.1).map(str::to_ascii_lowercase).as_deref() {
                    Some("left") => ":--",
                    Some("center") => ":-:",
                    Some("right") => "--:",
                    _ => "---",
                }
                .to_string()
            })
            .collect();
        let mut table = vec![line(header.into_iter().map(|h| h.0).collect()), line(delim)];
        table.extend(rows.into_iter().map(line));
        out.push(table.join("\n"));
        out
    }

    /// Inline content only: blocks joined by a space, breaks as spaces, `|` escaped.
    fn cell(&mut self, c: ElementRef<'a>) -> String {
        let mut s = Sink::default();
        self.inline_children(c, &mut s);
        let joined =
            s.0.into_iter()
                .map(|p| match p {
                    Piece::Text(t) | Piece::Block(t) => t,
                })
                .collect::<Vec<_>>()
                .join(" ");
        cell_pipes(collapse(&joined.replace("\\\n", " ")).trim_matches(' '))
    }
}

fn is_alert(r: ElementRef) -> bool {
    let all: Vec<&str> = r.value().classes().collect();
    all.contains(&"markdown-alert")
        && all.iter().any(|c| {
            c.strip_prefix("markdown-alert-")
                .is_some_and(|k| ["note", "tip", "important", "warning", "caution"].contains(&k))
        })
}

/// The item's first inline, if it is a checkbox: `None` = nothing yet, `Some(None)` = something else.
fn task_marker(r: ElementRef) -> Option<Option<ElementRef>> {
    for c in r.children() {
        match c.value() {
            Node::Text(t) if t.chars().all(|c| c.is_ascii_whitespace()) => {}
            Node::Text(_) => return Some(None),
            Node::Element(e) => {
                let c = ElementRef::wrap(c).unwrap();
                match e.name() {
                    "input" if c.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) => {
                        return Some(Some(c));
                    }
                    "input" => {}
                    "img" | "video" | "br" | "hr" => return Some(None),
                    name if kind(name) == Kind::Drop => {}
                    _ => {
                        if let Some(found) = task_marker(c) {
                            return Some(found);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(html: &str) -> String {
        emit(html, &Known::default())
    }

    #[test]
    fn escapes() {
        assert_eq!(
            esc("a*b_[c]<d>~|`\\ &amp; & x"),
            "a\\*b\\_\\[c\\]\\<d\\>\\~\\|\\`\\\\ \\&amp; & x"
        );
        assert_eq!(
            md("<p># a</p><p>1. b</p><p>12) c</p><p>- d</p><p>x<br>+ y</p>"),
            "\\# a\n\n1\\. b\n\n12\\) c\n\n\\- d\n\nx\\\n\\+ y"
        );
        assert_eq!(md("<p>Wow!<a href=\"https://a\">x</a></p>"), "Wow\\![x](<https://a>)");
    }

    #[test]
    fn inline() {
        assert_eq!(
            md("<p>a <b> bold </b>c<i></i> <code>x`y</code> <kbd> k</kbd></p>"),
            "a **bold** c ``x`y`` `  k `"
        );
        assert_eq!(
            md("<p><q>hi</q> <del>x</del> <sub>2</sub> <input type=checkbox checked></p>"),
            "“hi” ~~x~~ 2 ☑"
        );
        assert_eq!(
            md("<p><a href=\"/rel\">r</a> <a href=\"//h/x y\">p</a> <a href=\"https://a\"></a></p>"),
            "r [p](<https://h/x%20y>)"
        );
        assert_eq!(
            md("<p>a <img src=\"https://github.com/x.png\" title='t \"q\"'> b</p>"),
            "a\n\n![](<https://github.com/x.png> \"t \\\"q\\\"\")\n\nb"
        );
    }

    #[test]
    fn blocks() {
        assert_eq!(
            md("<h2>a<br>b</h2><hr><blockquote><p>x</p><p></p><p>y</p></blockquote>"),
            "## a b\n\n---\n\n> x\n>\n> y"
        );
        assert_eq!(
            md("<ol start=\"9\"><li>a</li><li>b<ul><li>c</li></ul></li></ol>"),
            "9. a\n10. b\n    - c"
        );
        assert_eq!(md("<ul><li><p>a</p><p>b</p></li><li>c</li></ul>"), "- a\n\n  b\n\n- c");
        assert_eq!(
            md("<dl><dt>T</dt><dd>d</dd></dl><div>x<p>y</p></div>"),
            "**T**\n\nd\n\nx\n\ny"
        );
        assert_eq!(md("<pre>a ``` b\n</pre>"), "````\na ``` b\n````");
    }

    #[test]
    fn tables() {
        assert_eq!(
            md(
                "<table><caption>C</caption><tr><th align=\"right\">a|b</th><th>c</th></tr><tr><td><p>x</p><p>y</p></td></tr></table>"
            ),
            "C\n\n| a\\|b | c |\n| --: | --- |\n| x y |  |"
        );
    }
}
