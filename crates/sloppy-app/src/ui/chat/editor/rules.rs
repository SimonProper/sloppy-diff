//! owner: D5-WP8 — 50 §6.10: input rules (D5-R113)
//!
//! Typed text runs the rules char by char, the char being typed last; a rule that fires replaces the
//! insertion and can be undone by the next ⌫ (`keys::backspace`). The patterns are matched by hand (the app
//! crate has no regex dependency); each fn's doc comment is the old pattern.

use super::doc::{Doc, Frame, Kind, Mark, RuleUndo, Sel, without_mark};
use sloppy_core::js::is_js_space;

/// v1 (S14 step 1 with headings, spikes/d5-wp9a): `^(#{1,3})\s$` is on.
pub const HEADINGS: bool = true;
/// v1 (D5-R108): the task rule `^\[([ x]?)\]\s$` is off; loaded tasks still round-trip.
pub const TASKS: bool = false;

/// Type `text` as the user would: each char through the input rules, else inserted.
pub fn type_text(doc: &mut Doc, text: &str, language: Option<&str>) {
    type_with(doc, text, language, TASKS);
}

/// `type_text` with the task rule switched explicitly (the old behaviour is tested with it on).
pub fn type_with(doc: &mut Doc, text: &str, language: Option<&str>, tasks: bool) {
    for ch in text.chars() {
        type_char(doc, ch, language, tasks);
    }
}

fn type_char(doc: &mut Doc, ch: char, language: Option<&str>, tasks: bool) {
    let before_doc = doc.blocks.clone();
    let (from, to) = (doc.sel.from(), doc.sel.to());
    if doc.sel.empty() && apply(doc, ch, language, tasks) {
        doc.rule = Some(Box::new(RuleUndo {
            blocks: before_doc,
            from,
            to,
            text: ch.to_string(),
        }));
        doc.fix();
        return;
    }
    doc.insert_text(&ch.to_string());
    doc.rule = None;
    doc.fix();
}

fn apply(doc: &mut Doc, ch: char, language: Option<&str>, tasks: bool) -> bool {
    let (b, o) = doc.cursor();
    if doc.blocks[b].is_code() {
        return false;
    }
    let mut before: Vec<char> = doc.blocks[b].content[..o].iter().map(|i| i.text_char()).collect();
    before.push(ch);
    let s: String = before.iter().collect();
    // (list items hold `block+`, so the block rules apply in them too)

    // ^```([\w+#-]*)\s$
    if let Some(info) = fence(&s, true) {
        let params = if info.is_empty() {
            language.unwrap_or("").to_string()
        } else {
            info
        };
        return block_type(doc, b, o, Kind::Code(params));
    }
    // ^\[([ x]?)\]\s$, only at the start of a list item's first child
    if tasks && is_js_space(ch) && ["[]", "[ ]", "[x]"].contains(&&s[..s.len() - ch.len_utf8()]) && doc.first_in_item(b)
    {
        let checked = s.starts_with("[x");
        doc.blocks[b].content.drain(..o);
        let d = doc.blocks[b].path.len() - 1;
        for i in doc.run(b, d) {
            if let Frame::Item { checked: c, .. } = &mut doc.blocks[i].path[d] {
                *c = Some(checked);
            }
        }
        doc.sel = Sel::cursor(doc.pos(b, 0));
        return true;
    }
    // ^(#{1,3})\s$
    let hashes = s.chars().take_while(|&c| c == '#').count();
    if HEADINGS && (1..=3).contains(&hashes) && s.chars().count() == hashes + 1 && is_js_space(ch) {
        return block_type(doc, b, o, Kind::Heading(hashes as u8));
    }
    let trimmed = s.trim_start_matches(is_js_space);
    // ^\s*>\s$
    if trimmed.chars().count() == 2 && trimmed.starts_with('>') && is_js_space(ch) {
        return wrap(doc, b, o, None);
    }
    // ^\s*[-*]\s$
    if trimmed.chars().count() == 2 && trimmed.starts_with(['-', '*']) && is_js_space(ch) {
        return wrap(doc, b, o, Some(None));
    }
    // ^(\d+)\.\s$
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && s.chars().count() == digits + 2 && s[digits..].starts_with('.') && is_js_space(ch) {
        let Ok(n) = s[..digits].parse::<u32>() else {
            return false;
        };
        return wrap(doc, b, o, Some(Some(n)));
    }
    // (\*\*)([^*]+)\*\*$   (?:^|[^*])(\*)([^*\s](?:[^*]*[^*\s])?)\*$   (`)([^`]+)`$   (~~)([^~]+)~~$
    for (open, mark) in [
        ("**", Mark::Strong),
        ("*", Mark::Em),
        ("`", Mark::Code),
        ("~~", Mark::Strike),
    ] {
        if let Some(text_len) = mark_match(&before, open) {
            mark_rule(doc, b, o, open.chars().count(), text_len, &mark);
            return true;
        }
    }
    false
}

/// `^```([\w+#-]*)\s$` (typed) or `^```([\w+#-]*)$` (on ↵): the info string.
pub fn fence(s: &str, typed: bool) -> Option<String> {
    let rest = s.strip_prefix("```")?;
    let info = if typed {
        let last = rest.chars().last()?;
        if !is_js_space(last) {
            return None;
        }
        &rest[..rest.len() - last.len_utf8()]
    } else {
        rest
    };
    info.chars()
        .all(|c| c.is_ascii_alphanumeric() || "_+#-".contains(c))
        .then(|| info.to_string())
}

/// `textblockTypeInputRule`: delete the matched text and set the block's type.
fn block_type(doc: &mut Doc, b: usize, o: usize, kind: Kind) -> bool {
    doc.blocks[b].content.drain(..o);
    doc.set_kind(b, kind);
    doc.sel = Sel::cursor(doc.pos(b, 0));
    true
}

/// `wrappingInputRule`: delete the matched text and wrap the block in a quote (`list` None) or a tight list
/// (`Some(order)`), joining the same kind of container right before it.
fn wrap(doc: &mut Doc, b: usize, o: usize, list: Option<Option<u32>>) -> bool {
    doc.blocks[b].content.drain(..o);
    let depth = doc.blocks[b].path.len();
    // the sibling just before, at this depth
    let before = (b > 0)
        .then(|| &doc.blocks[b - 1])
        .filter(|p| p.path.len() > depth && p.path[..depth] == doc.blocks[b].path[..])
        .map(|p| (p.path[depth], b - 1));
    let frame = match list {
        None => match before {
            Some((f @ Frame::Quote { .. }, _)) => f,
            _ => Frame::Quote { id: doc.fresh() },
        },
        Some(order) => {
            let item = doc.fresh();
            let joined = match before {
                Some((
                    Frame::Item {
                        list: l,
                        order: o2,
                        tight,
                        ..
                    },
                    at,
                )) if o2.is_some() == order.is_some() => {
                    let count = items_in(doc, at, depth) as u32;
                    let join = match (o2, order) {
                        (Some(start), Some(n)) => count + start == n,
                        _ => true,
                    };
                    join.then_some(Frame::Item {
                        list: l,
                        item,
                        order: o2,
                        tight,
                        checked: None,
                    })
                }
                _ => None,
            };
            joined.unwrap_or(Frame::Item {
                list: doc.fresh(),
                item,
                order,
                tight: true,
                checked: None,
            })
        }
    };
    doc.blocks[b].path.push(frame);
    doc.sel = Sel::cursor(doc.pos(b, 0));
    true
}

/// How many items the list that block `at`'s frame `depth` is in has.
fn items_in(doc: &Doc, at: usize, depth: usize) -> usize {
    let mut items: Vec<u32> = vec![];
    let Frame::Item { list, .. } = doc.blocks[at].path[depth] else {
        return 0;
    };
    for blk in &doc.blocks {
        if let Some(Frame::Item { list: l, item, .. }) = blk.path.get(depth)
            && *l == list
            && blk.path[..depth] == doc.blocks[at].path[..depth]
            && !items.contains(item)
        {
            items.push(*item);
        }
    }
    items.len()
}

/// The text length of a closing mark rule matched at the end of `before` (the typed char last).
fn mark_match(before: &[char], open: &str) -> Option<usize> {
    let open: Vec<char> = open.chars().collect();
    let n = before.len();
    let m = open.len();
    if n < 2 * m + 1 || before[n - m..] != open[..] {
        return None;
    }
    let close = n - m;
    let mut i = close;
    while i > 0 && before[i - 1] != open[0] {
        i -= 1;
    }
    let text = &before[i..close];
    if text.is_empty() || i < m || before[i - m..i] != open[..] {
        return None;
    }
    if open == ['*'] {
        // [^*\s](?:[^*]*[^*\s])? and (?:^|[^*]) before the opening `*`
        let ws = |c: &char| is_js_space(*c);
        if text.first().is_some_and(ws) || text.last().is_some_and(ws) {
            return None;
        }
        if i >= 2 && before[i - 2] == '*' {
            return None;
        }
    }
    Some(text.len())
}

/// `markRule`: drop both markers, mark the text, and stop typing on in the mark.
fn mark_rule(doc: &mut Doc, b: usize, o: usize, open: usize, text: usize, mark: &Mark) {
    let text_end = o + 1 - open; // the closing marker's typed part isn't in the doc
    let from = text_end - text - open;
    doc.blocks[b].content.drain(text_end..o);
    doc.blocks[b].content.drain(from..from + open);
    for i in &mut doc.blocks[b].content[from..from + text] {
        i.marks = super::doc::with_mark(&i.marks, mark);
    }
    doc.sel = Sel::cursor(doc.pos(b, from + text));
    doc.stored = Some(without_mark(&doc.marks_at(b, from + text), mark));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_patterns() {
        let m = |s: &str, open| mark_match(&s.chars().collect::<Vec<_>>(), open);
        assert_eq!(m("**bold**", "**"), Some(4));
        assert_eq!(m("**bold*", "*"), None);
        assert_eq!(m("a *em*", "*"), Some(2));
        assert_eq!(m("2 * 3 *", "*"), None);
        assert_eq!(m("**", "*"), None);
        assert_eq!(m("`c`", "`"), Some(1));
        assert_eq!(m("~~x~~", "~~"), Some(1));
    }

    #[test]
    fn fences() {
        assert_eq!(fence("```ts ", true).as_deref(), Some("ts"));
        assert_eq!(fence("``` ", true).as_deref(), Some(""));
        assert_eq!(fence("```ts", true), None);
        assert_eq!(fence("```c++", false).as_deref(), Some("c++"));
        assert_eq!(fence("```a b", false), None);
    }

    #[test]
    fn ordered_lists_join_when_the_number_follows() {
        let mut d = Doc::new("");
        type_text(&mut d, "3. a", None);
        crate::ui::chat::editor::keys::enter(&mut d, None);
        crate::ui::chat::editor::keys::enter(&mut d, None); // out of the list
        type_text(&mut d, "4. b", None);
        assert_eq!(super::super::markdown::serialize(&d), "3. a\n4. b");
        let mut d = Doc::new("");
        type_text(&mut d, "# Title", None);
        assert_eq!(d.blocks[0].kind, Kind::Heading(1));
        type_text(&mut d, "", None);
    }
}
