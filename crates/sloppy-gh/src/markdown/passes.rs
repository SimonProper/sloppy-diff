//! owner: D7-WP2 — 70 §6.6 D7-R51: pulldown-cmark event passes (fences, task boxes, alerts, links/refs/emoji)

use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, TextMergeStream};
use regex::Regex;
use sloppy_diff::fence_language;

use super::known::Known;

static TASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[([ xX])\][ \t]+").unwrap());
static ALERT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\[!(note|tip|important|warning|caution)\][ \t]*(?:\n|$)").unwrap());
// 70 D7-R51 pass 4, minus its look-arounds (checked by hand in `refs`); JS `\w`/`\d` are ASCII.
static REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"@[A-Za-z0-9_-]+(?:/[A-Za-z0-9_-]+)?",
        r"|(?:[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)?#[0-9]+",
        r"|(?:[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+@)?[0-9a-f]{7,40}",
        r"|:[A-Za-z0-9_+-]+:|CVE-[0-9]+-[0-9]+|GHSA(?:-[a-z0-9]{4}){3}",
    ))
    .unwrap()
});
static COMMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)@)?([0-9a-f]{7,40})$").unwrap());
static A_OPEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^<a[\s>]").unwrap());
static A_CLOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^</a\s*>").unwrap());

pub(super) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The comment's markdown, rewritten by the passes and rendered to the internal HTML the walk re-parses.
pub(super) fn to_html(md: &str, k: &Known) -> String {
    let parser = Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    let ev: Vec<Event> = TextMergeStream::new(parser)
        .map(|e| if e == Event::SoftBreak { Event::HardBreak } else { e })
        .collect();
    let mut ev = fences(ev);
    tasks(&mut ev);
    alerts(&mut ev);
    let ev = links(ev, k);
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, ev.into_iter());
    html
}

/// Pass 1: every code block becomes `<pre[ lang]><code>…</code></pre>`, lang = `suggestion` or a Language id.
fn fences(ev: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::with_capacity(ev.len());
    let mut code: Option<(Option<&str>, String)> = None;
    for e in ev {
        match e {
            Event::Start(Tag::CodeBlock(kind)) => {
                let name = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let lang = if name == "suggestion" {
                    Some("suggestion")
                } else {
                    fence_language(&name).map(|l| l.as_str())
                };
                code = Some((lang, String::new()));
            }
            Event::Text(t) if code.is_some() => code.as_mut().unwrap().1.push_str(&t),
            Event::End(TagEnd::CodeBlock) => {
                let (lang, text) = code.take().unwrap_or_default();
                let attr = lang.map(|l| format!(" lang=\"{l}\"")).unwrap_or_default();
                out.push(Event::Html(
                    format!("<pre{attr}><code>{}</code></pre>\n", escape_html(&text)).into(),
                ));
            }
            e => out.push(e),
        }
    }
    out
}

/// Pass 2: `[x] ` / `[ ] ` leading a list item's first paragraph becomes a checkbox and one space.
fn tasks(ev: &mut Vec<Event>) {
    let mut i = 0;
    while i < ev.len() {
        if matches!(ev[i], Event::Start(Tag::Item)) {
            let j = if matches!(ev.get(i + 1), Some(Event::Start(Tag::Paragraph))) {
                i + 2
            } else {
                i + 1
            };
            if let Some(Event::Text(t)) = ev.get(j)
                && let Some(c) = TASK.captures(t)
            {
                let checked = if &c[1] == " " { "" } else { " checked" };
                let rest = format!(" {}", &t[c.get(0).unwrap().end()..]);
                ev[j] = Event::InlineHtml(format!("<input type=\"checkbox\"{checked}>").into());
                ev.insert(j + 1, Event::Text(rest.into()));
            }
        }
        i += 1;
    }
}

/// Pass 3: a quote opening with `[!NOTE]` (etc.) on a line of its own becomes an alert.
fn alerts(ev: &mut Vec<Event>) {
    let mut i = 0;
    while i < ev.len() {
        if let Some(kind) = alert_at(ev, i) {
            // the marker, then its break if any; then the paragraph if that left it empty
            ev.remove(i + 2);
            if ev[i + 2] == Event::HardBreak {
                ev.remove(i + 2);
            }
            if ev[i + 2] == Event::End(TagEnd::Paragraph) {
                ev.drain(i + 1..i + 3);
            }
            let end = (i + 1..ev.len())
                .scan(1usize, |depth, j| {
                    match ev[j] {
                        Event::Start(Tag::BlockQuote(_)) => *depth += 1,
                        Event::End(TagEnd::BlockQuote(_)) => *depth -= 1,
                        _ => {}
                    }
                    Some((j, *depth))
                })
                .find(|&(_, d)| d == 0)
                .map(|(j, _)| j);
            let name = format!("{}{}", kind[..1].to_uppercase(), &kind[1..]);
            ev[i] = Event::Html(
                format!(
                    "<div class=\"markdown-alert markdown-alert-{kind}\"><p class=\"markdown-alert-title\">{name}</p>\n"
                )
                .into(),
            );
            if let Some(end) = end {
                ev[end] = Event::Html("</div>\n".into());
            }
        }
        i += 1;
    }
}

fn alert_at(ev: &[Event], i: usize) -> Option<String> {
    let (Event::Start(Tag::BlockQuote(_)), Some(Event::Start(Tag::Paragraph)), Some(Event::Text(t))) =
        (&ev[i], ev.get(i + 1), ev.get(i + 2))
    else {
        return None;
    };
    let tail = match ev.get(i + 3) {
        Some(Event::HardBreak) => "\n",
        Some(Event::End(TagEnd::Paragraph)) => "",
        _ => return None,
    };
    let lead = format!("{t}{tail}");
    ALERT.captures(&lead).map(|c| c[1].to_lowercase())
}

/// Pass 4 (with the autolinks): text outside links, images and code gets linkify's links, then GitHub's refs
/// and emoji.
fn links<'a>(ev: Vec<Event<'a>>, k: &Known) -> Vec<Event<'a>> {
    let mut out = Vec::with_capacity(ev.len());
    let mut linked = 0usize;
    for e in ev {
        match &e {
            Event::Start(Tag::Link { .. } | Tag::Image { .. }) => linked += 1,
            Event::End(TagEnd::Link | TagEnd::Image) => linked = linked.saturating_sub(1),
            Event::InlineHtml(h) if A_OPEN.is_match(h) => linked += 1,
            Event::InlineHtml(h) if A_CLOSE.is_match(h) => linked = linked.saturating_sub(1),
            Event::Text(t) if linked == 0 => {
                let mut at = 0;
                for (r, href) in sloppy_core::linkify::find(t) {
                    refs(&t[at..r.start], k, &mut out);
                    link(&mut out, href, t[r.clone()].to_string());
                    at = r.end;
                }
                refs(&t[at..], k, &mut out);
                continue;
            }
            _ => {}
        }
        out.push(e);
    }
    out
}

fn link(out: &mut Vec<Event>, href: String, text: String) {
    out.push(Event::Start(Tag::Link {
        link_type: LinkType::Inline,
        dest_url: href.into(),
        title: CowStr::Borrowed(""),
        id: CowStr::Borrowed(""),
    }));
    out.push(Event::Text(text.into()));
    out.push(Event::End(TagEnd::Link));
}

fn text(out: &mut Vec<Event>, s: &str) {
    if !s.is_empty() {
        out.push(Event::Text(s.to_string().into()));
    }
}

fn refs(s: &str, k: &Known, out: &mut Vec<Event>) {
    let (mut at, mut last) = (0, 0);
    while let Some(m) = REF.find_at(s, at) {
        let before = s[..m.start()].chars().next_back();
        let after = s[m.end()..].chars().next();
        let word_char = |c: char, extra: &str| c.is_ascii_alphanumeric() || c == '_' || extra.contains(c);
        if before.is_some_and(|c| word_char(c, "@#/.-")) || after.is_some_and(|c| word_char(c, "/-")) {
            at = m.start() + s[m.start()..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        let word = m.as_str();
        let emoji = word
            .strip_prefix(':')
            .and_then(|w| w.strip_suffix(':'))
            .and_then(|alias| k.emoji.get(alias));
        let href = if emoji.is_none() { link_of(k, word) } else { None };
        if emoji.is_some() || href.is_some() {
            text(out, &s[last..m.start()]);
            match (emoji, href) {
                (Some(e), _) => text(out, e),
                (_, Some(h)) => link(out, h, word.to_string()),
                _ => unreachable!(),
            }
            last = m.end();
        }
        at = m.end();
    }
    text(out, &s[last..]);
}

fn link_of(k: &Known, word: &str) -> Option<String> {
    let Some(c) = COMMIT.captures(word) else {
        return k.refs.get(word).cloned();
    };
    let needle = format!("{}/commit/{}", c.get(1).map_or("", |m| m.as_str()), &c[2]);
    k.commits.iter().find(|h| h.contains(&needle)).cloned()
}
