//! owner: D5-WP1 — 50 §6.5: suggestion_blocks, parse_suggestions

use std::collections::HashMap;
use std::sync::LazyLock;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use sloppy_core::js::js_trim;
use sloppy_core::types::{Side, Suggestion};

/// A top-level suggestion fence; `start`/`end` are byte offsets into the markdown (D5-R41).
#[derive(Debug, Clone, PartialEq)]
pub struct SuggestionBlock {
    pub suggestion: Suggestion,
    pub start: usize,
    pub end: usize,
}

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z0-9_]+)=(?:"([^"]*)"|(\S+))"#).unwrap());

/// The answer's fenced blocks that are suggestions, found the way the answer renders them, so an example
/// inside another code block stays in it. Like the old app, every backtick fence counts, not only top-level
/// ones; a fence in a quote fails the closing-line check anyway.
pub fn suggestion_blocks(md: &str) -> Vec<SuggestionBlock> {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut offsets = vec![0];
    for line in &lines {
        offsets.push(offsets[offsets.len() - 1] + line.len() + 1);
    }
    let line_of = |byte: usize| offsets.partition_point(|&o| o <= byte) - 1;

    let mut blocks = Vec::new();
    let mut open = None;
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(md, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => open = Some((info, range, String::new())),
            Event::Text(text) => {
                if let Some((_, _, content)) = &mut open {
                    content.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let Some((info, range, content)) = open.take() else {
                    continue;
                };
                let fence = md[range.start..].trim_start_matches([' ', '\t']);
                let markup = &fence[..fence.len() - fence.trim_start_matches('`').len()];
                let (first, end) = (line_of(range.start), line_of(range.end.max(1) - 1) + 1);
                // one never closed runs to the end of the answer, it stays the code block it shows as
                let closing = lines.get(end - 1).map_or("", |l| js_trim(l));
                if markup.is_empty()
                    || end - first < 2
                    || !closing.starts_with(markup)
                    || closing.contains(|c| c != '`')
                {
                    continue;
                }
                if let Some(suggestion) = to_suggestion(&info, js_trim(&content.replace("\r\n", "\n"))) {
                    blocks.push(SuggestionBlock {
                        suggestion,
                        start: offsets[first],
                        end: offsets[end].min(md.len()),
                    });
                }
            }
            _ => {}
        }
    }
    blocks
}

fn to_suggestion(info: &str, body: &str) -> Option<Suggestion> {
    static LINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]+)(?:-([0-9]+))?$").unwrap());
    let mut words = info.split_whitespace();
    let kind = words.next()?;
    if kind != "review" && kind != "reply" {
        return None;
    }
    let info = words.collect::<Vec<_>>().join(" ");
    // anything left over is a malformed attribute: `line=12 - 14` isn't line 12
    if !js_trim(&ATTRIBUTE.replace_all(&info, "")).is_empty() || body.is_empty() {
        return None;
    }
    let attributes: HashMap<&str, &str> = ATTRIBUTE
        .captures_iter(&info)
        .map(|c| (c.get(1).unwrap().as_str(), c.get(2).or(c.get(3)).unwrap().as_str()))
        .collect();
    let body = body.to_string();
    if kind == "reply" {
        let thread = attributes.get("thread").filter(|t| !t.is_empty())?;
        return Some(Suggestion::Reply {
            thread: thread.to_string(),
            body,
        });
    }
    let path = attributes.get("path").filter(|p| !p.is_empty())?.to_string();
    let side = match attributes.get("side").copied().unwrap_or("new") {
        "new" => Side::New,
        "old" => Side::Old,
        _ => return None,
    };
    let (line, start_line) = match attributes.get("line") {
        None => (None, None),
        Some(lines) => {
            let c = LINES.captures(lines)?;
            let start: u32 = c[1].parse().ok()?;
            let end: u32 = c.get(2).map_or(Some(start), |m| m.as_str().parse().ok())?;
            if start < 1 || end < start {
                return None;
            }
            (Some(end), (end != start).then_some(start))
        }
    };
    Some(Suggestion::Review {
        path,
        side,
        line,
        start_line,
        body,
    })
}

/// The suggestions in an answer; a malformed block isn't one, it stays a code block.
pub fn parse_suggestions(md: &str) -> Vec<Suggestion> {
    suggestion_blocks(md).into_iter().map(|b| b.suggestion).collect()
}

#[cfg(test)]
mod tests;
