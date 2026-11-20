//! owner: D5-WP5 — 50 §6.9 R100–R102: markdown(md, MarkdownOpts), model_markdown

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use rune::{El, Image, LinkPaint, Span, TextStyle, Tx};
use rune_kit::syntax::{Highlight, Highlighter, Paint};
use rune_kit::{Markdown, MarkdownStyle};

use crate::AppState;
use crate::ui::visual::t;

/// The one Markdown config (S13).
#[derive(Clone, Default)]
pub struct MarkdownOpts {
    pub streaming: bool,
    /// fenced code through D3a's highlighter
    pub highlight: bool,
    pub selectable: bool,
    /// D7's allowlisted resolver; None = no image ever loads (model output)
    pub images: Option<Rc<dyn Fn(&str) -> Option<Image>>>,
    /// px; None = the prose default
    pub base_size: Option<f32>,
    /// Only links with one of these schemes open (D7's second check, 70 §7.19: `GH_SCHEMES`); None = any (D5-R101,
    /// whose pre-pass has already unlinked the unsafe ones).
    pub schemes: Option<&'static [&'static str]>,
    /// 29b2e3d: a `ref:` link (`ref_links`) pressed, with the ref as written
    pub on_ref: Option<Rc<dyn Fn(&mut AppState, &str, &mut Tx)>>,
    /// 35eaee8: an ```` ```svg ```` fence's source (and whether it's still arriving) drawn, None to show it as
    /// its code
    pub diagrams: Option<Rc<dyn Fn(&str, bool) -> Option<El>>>,
}

/// What a GitHub text's link may open with (70 §7.19); its sanitiser (R54) has already dropped the rest.
pub const GH_SCHEMES: &[&str] = &["http", "https", "ftp", "mailto", "tel"];

/// Whether `url` opens: any URL, or with `schemes` only an absolute one whose scheme (case-insensitive, after
/// trimming) is in the list.
pub fn link_opens(url: &str, schemes: Option<&[&str]>) -> bool {
    let Some(schemes) = schemes else { return true };
    let url = url.trim();
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let well_formed = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    well_formed && schemes.iter().any(|s| s.eq_ignore_ascii_case(scheme))
}

/// rune-kit `Markdown` over `md` as given: model output goes through `model_markdown` first, D7 skips it.
pub fn markdown(md: &str, o: MarkdownOpts) -> El {
    let highlighter = if o.highlight {
        Highlighter::new(fence_highlights).key(t().id.clone())
    } else {
        // kit's built-in scanners would colour known fences: "no highlighter" means plain
        Highlighter::new(|_, _| Vec::new())
    };
    let images = o.images.unwrap_or_else(|| Rc::new(|_| None));
    let schemes = o.schemes;
    let on_ref = o.on_ref;
    let diagrams = o.diagrams;
    let th = t();
    let (muted, fg, chip, ring) = (th.muted, th.fg, th.surface, th.line);
    Markdown::new(md)
        .streaming(o.streaming)
        .selectable(o.selectable)
        // SP-MD: `sloppy_core::linkify` (through the pre-pass) is the only linkifier
        .autolink(false)
        .on_link_tx(move |s: &mut AppState, url: &str, tx: &mut Tx| {
            if let Some(key) = url.strip_prefix(REF_SCHEME) {
                if let Some(f) = &on_ref {
                    f(s, key, tx);
                }
            } else if link_opens(url, schemes) {
                let _ = tx.open_url(url);
            }
        })
        // a ref's chip: the header of the lines it opens into
        .link_style(move |url| {
            let span = Span::new(0, 0).mono().color(muted).bg(chip, 3.0);
            url.starts_with(REF_SCHEME).then(|| (span, LinkPaint::new().color(fg)))
        })
        .link_ring(move |url| url.starts_with(REF_SCHEME).then_some((ring, 1.0)))
        .images(move |src| images(src))
        // kit sizes a picture `w_full().max_w(its width)`, and as a column's child its height is counted from the
        // unclamped width: one narrower than the text left a blank under the text as tall as it would be at full
        // width. In a row its width is clamped first
        .image_frame(|e, _| rune::row().w_full().items_start().child(e))
        .highlighter(highlighter)
        .code_frame(move |card, c| match (&diagrams, c.language) {
            (Some(draw), Some("svg")) => draw(c.source, c.open).unwrap_or(card),
            _ => card,
        })
        .render(&prose(o.base_size.unwrap_or(13.5)))
}

/// D5-R101 fences: D3a's grammar for the fence's language, in the theme's token colours; empty when unknown.
pub fn fence_highlights(lang: Option<&str>, code: &str) -> Vec<Highlight> {
    let Some(lang) = lang.and_then(sloppy_diff::fence_language) else {
        return Vec::new();
    };
    let th = t();
    sloppy_diff::highlight_block(lang, code)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(a, b, ty)| Some((a..b, Paint::Color(th.token(ty).color?))))
        .collect()
}

/// `.prose` (20 §7): the theme's colours over kit's neutral layout.
fn prose(size: f32) -> MarkdownStyle {
    let th = t();
    let heading = TextStyle::new(size, 600.0).lh(size * 1.3);
    let h1 = TextStyle::new(size * 1.1, 600.0).lh(size * 1.1 * 1.3);
    MarkdownStyle::neutral(th.dark)
        .text(th.fg)
        .muted(th.muted)
        .link(th.accent)
        .link_underline(th.accent)
        .inline_code_bg(th.subtle)
        .inline_code_font(0.88, 400.0)
        .code_block(th.subtle, th.subtle)
        .quote(th.line, 3.0, size * 0.75, th.fg)
        .rule(th.line)
        .selection(th.selection)
        .body_font(TextStyle::new(size, 400.0).lh(size * 1.625))
        .heading_font(1, h1)
        .heading_font(2, heading)
        .heading_font(3, heading)
        .heading_font(4, heading)
        .strong_weight(600.0)
        .list(size * 1.25, size * 0.25)
}

/// D5-R100: the model-output pre-pass (raw HTML as text, no images, safe links, linkify).
pub fn model_markdown(src: &str) -> String {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    // (at, replace up to, with); non-overlapping, applied back to front
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let insert = |edits: &mut Vec<(usize, usize, String)>, at: usize, s: &str| edits.push((at, at, s.into()));
    let mut in_link = 0usize;
    let mut in_code = false;
    // contiguous Text ranges outside links and code, linkified as one run
    let mut runs: Vec<Range<usize>> = Vec::new();

    for (ev, r) in Parser::new_ext(src, opts).into_offset_iter() {
        match ev {
            // 1. raw HTML is text (markdown-it `html: false`)
            Event::Html(_) | Event::InlineHtml(_) => {
                edits.push((r.start, r.end, src[r.clone()].replace('<', "&lt;")));
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                in_link += 1;
                // 2. no images: a literal `!` and a link
                insert(&mut edits, r.start, "\\");
                if !safe(&dest_url) {
                    insert(&mut edits, r.start + 1, "\\");
                }
            }
            Event::Start(Tag::Link {
                link_type, dest_url, ..
            }) => {
                in_link += 1;
                // 3. markdown-it refuses the link and shows its source as text
                if !safe(&dest_url) {
                    insert(&mut edits, r.start, "\\");
                    if link_type == LinkType::Reference
                        && let Some(i) = src[r.clone()].rfind('[').filter(|&i| i > 0)
                    {
                        insert(&mut edits, r.start + i, "\\");
                    }
                }
            }
            Event::End(TagEnd::Image | TagEnd::Link) => in_link -= 1,
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Text(_) if in_link == 0 && !in_code => match runs.last_mut() {
                Some(last) if last.end == r.start => last.end = r.end,
                _ => runs.push(r),
            },
            _ => {}
        }
    }

    // 4. linkify
    for run in runs {
        for (m, href) in sloppy_core::linkify::find(&src[run.clone()]) {
            let (a, b) = (run.start + m.start, run.start + m.end);
            let text = &src[a..b];
            let with = if href.starts_with("http://www.") && !text.contains("://") {
                format!("[{text}]({href})")
            } else {
                // a URL or e-mail autolink shows as written
                format!("<{text}>")
            };
            edits.push((a, b, with));
        }
    }

    edits.sort_by_key(|e| (e.0, e.1));
    let mut out = src.to_string();
    for (a, b, with) in edits.into_iter().rev() {
        out.replace_range(a..b, &with);
    }
    out
}

/// What a ref's link goes to: `ref:` and the ref as written.
pub const REF_SCHEME: &str = "ref:";

/// 29b2e3d: where model output has `path:line` refs, as (where in `src`, the ref as written): in its text, or
/// a code span that's one whole; never in a link, raw HTML or a code block.
pub fn ref_spans(src: &str) -> Vec<(Range<usize>, String)> {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let (mut in_link, mut in_code) = (0usize, false);
    let mut out = Vec::new();
    // text comes cut at each `:`, put back together to find a ref in it
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (ev, r) in Parser::new_ext(src, opts).into_offset_iter() {
        match ev {
            Event::Start(Tag::Image { .. } | Tag::Link { .. }) => in_link += 1,
            Event::End(TagEnd::Image | TagEnd::Link) => in_link -= 1,
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Code(code) if in_link == 0 && sloppy_chat::parse_ref(&code).is_some() => {
                out.push((r, code.to_string()));
            }
            Event::Text(_) if in_link == 0 && !in_code => match runs.last_mut() {
                Some(last) if last.end == r.start => last.end = r.end,
                _ => runs.push(r),
            },
            _ => {}
        }
    }
    for run in runs {
        for m in sloppy_chat::ref_ranges(&src[run.clone()]) {
            let at = run.start + m.start..run.start + m.end;
            out.push((at.clone(), src[at].to_string()));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// The short name of each ref's path in `spans`, as `sloppy_chat::short_names` gives it.
pub fn ref_names(spans: &[(Range<usize>, String)]) -> HashMap<String, String> {
    let paths: Vec<String> = spans
        .iter()
        .filter_map(|(_, k)| sloppy_chat::parse_ref(k))
        .map(|r| r.path)
        .collect();
    sloppy_chat::short_names(&paths.iter().map(String::as_str).collect::<Vec<_>>())
}

/// The lines a ref is written to: `line 6`, `lines 2–4`.
pub fn ref_lines(r: &sloppy_chat::Ref) -> String {
    if r.start == r.end {
        format!("line {}", r.start)
    } else {
        format!("lines {}–{}", r.start, r.end)
    }
}

/// 29b2e3d: each ref in `src` as a `ref:` link whose text is its chip, `▸ name · line 6`, the name as short
/// as `names` has it; `open` turns its chevron down. Before `model_markdown`, whose linkify would take
/// `foo.md` for a domain.
pub fn ref_links(src: &str, names: &HashMap<String, String>, open: &dyn Fn(&str) -> bool) -> String {
    let mut out = src.to_string();
    for (at, key) in ref_spans(src).into_iter().rev() {
        let Some(r) = sloppy_chat::parse_ref(&key) else {
            continue;
        };
        let name = names.get(&r.path).cloned().unwrap_or_else(|| r.path.clone());
        let lines = ref_lines(&r);
        let chevron = if open(&key) { '▾' } else { '▸' };
        let text = escape(&format!("{chevron} {name} · {lines}"));
        out.replace_range(at, &format!("[{text}](<{REF_SCHEME}{key}>)"));
    }
    out
}

/// Markdown's punctuation escaped, to show as written.
fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| (c.is_ascii_punctuation().then_some('\\')).into_iter().chain([c]))
        .collect()
}

/// markdown-it `validateLink`.
fn safe(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    let bad = ["javascript:", "vbscript:", "file:", "data:"]
        .iter()
        .any(|p| u.starts_with(p));
    let good_data = ["gif", "png", "jpeg", "webp"]
        .iter()
        .any(|k| u.starts_with(&format!("data:image/{k};")));
    !bad || good_data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_render_as_headers_by_a_short_name_in_code_or_text_not_in_links_nor_as_domains() {
        let links = |src: &str| ref_links(src, &ref_names(&ref_spans(src)), &|_| false);
        let md = links("see `src/a.ts:6` and README.md:2-4.");
        assert_eq!(
            md,
            "see [▸ a\\.ts · line 6](<ref:src/a.ts:6>) and [▸ README\\.md · lines 2–4](<ref:README.md:2-4>)."
        );
        assert_eq!(links("[x](https://a.com/b.ts:3)"), "[x](https://a.com/b.ts:3)");
        assert_eq!(links("`a.ts:3 is here`"), "`a.ts:3 is here`");
        assert_eq!(links("```\nsrc/a.ts:3\n```"), "```\nsrc/a.ts:3\n```");
        // through the pre-pass, the chip stays a link and isn't linkified as a domain
        assert_eq!(model_markdown(&md), md);
        let open = ref_links("a.ts:1", &HashMap::new(), &|k| k == "a.ts:1");
        assert!(open.starts_with("[▾ a\\.ts"), "{open}");
    }

    #[test]
    fn a_github_link_opens_only_with_an_allowed_scheme() {
        let gh = Some(GH_SCHEMES);
        for url in [
            "https://github.com/a/b",
            "HTTP://x.dev",
            " ftp://x/y",
            "mailto:a@b.c",
            "tel:+15551234",
        ] {
            assert!(link_opens(url, gh), "{url}");
        }
        for url in [
            "javascript:alert(1)",
            " JavaScript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,x",
            "vbscript:x",
            "/relative",
            "x",
        ] {
            assert!(!link_opens(url, gh), "{url}");
        }
        // D5's model output: the pre-pass has unlinked what isn't safe, the rest opens
        assert!(link_opens("vscode://file/a.rs", None));
    }
}
