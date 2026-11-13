//! owner: D5-WP8 — 50 §6.10: keymap commands (D5-R114)
//!
//! Each command acts on the `Doc` and its selection and says whether it applied, as ProseMirror commands
//! do. `press` is the old keymap plus the base keymap's ↵ and ⌫; history (⌘Z) is TextEdit's (D5-R107).

use rune::{Key, KeyEvent};
use sloppy_core::js::is_js_space;

use super::clipboard;
use super::doc::{Atom, Doc, Frame, Inl, Kind, Mark, Sel, with_mark, without_mark};
use super::rules::fence;

/// What a key did.
#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    /// not ours: the editor's own handling goes on
    Unhandled,
    Handled,
    /// ⌘↵: send the field (`on_send`)
    Send,
    /// ⇥ outside a list: the field's `on_tab`
    Tab,
    /// ⌘C / ⌘X: put this on the clipboard (⌘X has already deleted the selection)
    Copy(String),
}

/// The field's keymap (D5-R114), after the mention menu and vim.
pub fn press(doc: &mut Doc, ev: &KeyEvent, language: Option<&str>) -> Press {
    let m = ev.mods;
    let done = |ok: bool| if ok { Press::Handled } else { Press::Unhandled };
    match &ev.key {
        Key::Enter if m.cmd => Press::Send,
        Key::Enter if m.shift => done(shift_enter(doc)),
        Key::Enter if !m.alt && !m.ctrl => done(enter(doc, language)),
        Key::Tab if m.shift => done(lift(doc)),
        Key::Tab if !m.cmd && !m.alt && !m.ctrl => {
            if sink(doc) {
                Press::Handled
            } else {
                Press::Tab
            }
        }
        Key::Backspace if !m.cmd && !m.alt && !m.ctrl => done(backspace(doc)),
        Key::Up | Key::Left if !m.cmd && !m.alt && !m.ctrl && !m.shift => done(line_above(doc)),
        Key::Command(c) => match (c.to_ascii_lowercase(), m.shift) {
            ('b', false) => done(toggle_mark(doc, &Mark::Strong)),
            ('i', false) => done(toggle_mark(doc, &Mark::Em)),
            ('e', false) => done(toggle_mark(doc, &Mark::Code)),
            ('x', true) => done(toggle_mark(doc, &Mark::Strike)),
            ('c', false) => clipboard::copy_out(doc).map_or(Press::Unhandled, Press::Copy),
            ('x', false) => match clipboard::copy_out(doc) {
                Some(text) => {
                    let (from, to) = (doc.sel.from(), doc.sel.to());
                    doc.delete(from, to);
                    let (b, o) = doc.at(from);
                    finish_at(doc, b, o);
                    Press::Copy(text)
                }
                None => Press::Unhandled,
            },
            _ => Press::Unhandled,
        },
        _ => Press::Unhandled,
    }
}

/// After a change: cursor at `pos`, no stored marks or input rule, invariants.
fn finish(doc: &mut Doc, pos: usize) -> bool {
    doc.sel = Sel::cursor(pos);
    doc.stored = None;
    doc.rule = None;
    doc.fix();
    true
}

fn finish_at(doc: &mut Doc, b: usize, off: usize) -> bool {
    let pos = doc.pos(b, off);
    finish(doc, pos)
}

/// Both ends of the selection in one textblock: (block, from offset, to offset).
fn same_block(doc: &Doc) -> Option<(usize, usize, usize)> {
    let ((b1, o1), (b2, o2)) = (doc.at(doc.sel.from()), doc.at(doc.sel.to()));
    (b1 == b2).then_some((b1, o1, o2))
}

/// ↵: fence on enter; leave code; split list item; then the base keymap (newline in code, lift an empty
/// block, split the block).
pub fn enter(doc: &mut Doc, language: Option<&str>) -> bool {
    fence_on_enter(doc, language)
        || leave_code(doc)
        || split_list_item(doc)
        || newline_in_code(doc)
        || lift_empty_block(doc)
        || split_block(doc)
}

/// ⇧↵: leave a code block below it; else a hard break.
pub fn shift_enter(doc: &mut Doc) -> bool {
    exit_code(doc) || hard_break(doc)
}

/// ↵ on a line that is only a fence: the rule waits for a space.
pub fn fence_on_enter(doc: &mut Doc, language: Option<&str>) -> bool {
    let (b, o) = doc.cursor();
    let blk = &doc.blocks[b];
    if !doc.sel.empty() || blk.kind != Kind::Paragraph || o != blk.content.len() {
        return false;
    }
    let Some(info) = fence(&blk.text(), false) else {
        return false;
    };
    let params = if info.is_empty() {
        language.unwrap_or("").to_string()
    } else {
        info
    };
    doc.blocks[b].content.clear();
    doc.set_kind(b, Kind::Code(params));
    finish_at(doc, b, 0)
}

/// ↵ on an empty last line of a code block leaves it, into the empty paragraph below (made if missing).
pub fn leave_code(doc: &mut Doc) -> bool {
    let (b, o) = doc.cursor();
    let blk = &doc.blocks[b];
    if !doc.sel.empty()
        || !blk.is_code()
        || o != blk.content.len()
        || blk.content.last().map(|i| &i.atom) != Some(&Atom::Char('\n'))
    {
        return false;
    }
    doc.blocks[b].content.pop();
    let path = doc.blocks[b].path.clone();
    let reuse = doc
        .blocks
        .get(b + 1)
        .is_some_and(|n| n.path == path && n.kind == Kind::Paragraph && n.content.is_empty());
    if !reuse {
        let p = doc.para(path, vec![]);
        doc.blocks.insert(b + 1, p);
    }
    finish_at(doc, b + 1, 0)
}

/// `splitListItem`: ↵ in a list item's paragraph makes a new item (an empty last item is lifted instead).
pub fn split_list_item(doc: &mut Doc) -> bool {
    let Some((b, o1, o2)) = same_block(doc) else {
        return false;
    };
    let path = doc.blocks[b].path.clone();
    let k = match path.last() {
        Some(Frame::Item { .. }) => path.len() - 1,
        _ => return false,
    };
    if doc.blocks[b].kind == Kind::Rule {
        return false;
    }
    let item = doc.run(b, k);
    if doc.blocks[b].content.is_empty() && item.end == b + 1 {
        // an empty last child: nested and the list's last item → a new item of the outer list
        let Frame::Item { list, .. } = path[k] else {
            unreachable!()
        };
        let more_in_list = doc.blocks.get(b + 1).is_some_and(|n| {
            n.path.len() > k
                && n.path[..k] == path[..k]
                && matches!(n.path[k], Frame::Item { list: l, .. } if l == list)
        });
        let Some(Frame::Item {
            list: outer,
            order,
            tight,
            ..
        }) = k.checked_sub(1).map(|i| path[i])
        else {
            return false;
        };
        if more_in_list {
            return false;
        }
        let item = doc.fresh();
        doc.blocks[b].path = [
            &path[..k - 1],
            &[Frame::Item {
                list: outer,
                item,
                order,
                tight,
                checked: None,
            }],
        ]
        .concat();
        return finish_at(doc, b, 0);
    }
    doc.blocks[b].content.drain(o1..o2);
    let at_end = o1 == doc.blocks[b].content.len();
    let right = doc.blocks[b].content.split_off(o1);
    let new_item = doc.fresh();
    let mut moved = path.clone();
    if let Frame::Item { item, .. } = &mut moved[k] {
        *item = new_item;
    }
    let kind = if at_end {
        Kind::Paragraph
    } else {
        doc.blocks[b].kind.clone()
    };
    let id = doc.fresh();
    for i in b + 1..item.end {
        if let Frame::Item { item, .. } = &mut doc.blocks[i].path[k] {
            *item = new_item;
        }
    }
    doc.blocks.insert(
        b + 1,
        super::doc::Block {
            id,
            path: moved,
            kind,
            content: right,
        },
    );
    finish_at(doc, b + 1, 0)
}

/// `newlineInCode`
pub fn newline_in_code(doc: &mut Doc) -> bool {
    let Some((b, _, _)) = same_block(doc) else { return false };
    if !doc.blocks[b].is_code() {
        return false;
    }
    doc.replace_sel(vec![Inl::ch('\n', vec![])]);
    let pos = doc.sel.head;
    finish(doc, pos)
}

/// `liftEmptyBlock`: an empty textblock splits its container (in the middle) or leaves it (at the end).
pub fn lift_empty_block(doc: &mut Doc) -> bool {
    let (b, _) = doc.cursor();
    if !doc.sel.empty() || !doc.blocks[b].content.is_empty() || doc.blocks[b].path.is_empty() {
        return false;
    }
    let d = doc.blocks[b].path.len() - 1;
    let run = doc.run(b, d);
    if run.end > b + 1 {
        // ProseMirror splits the container *before* an empty middle block. The cursor remains
        // in the new container; another Return can lift it once it is the last child.
        let id = doc.fresh();
        for i in b..run.end {
            match &mut doc.blocks[i].path[d] {
                Frame::Quote { id: q } => *q = id,
                Frame::Item { item, .. } => *item = id,
            }
        }
    } else {
        doc.blocks[b].path.pop();
    }
    finish_at(doc, b, 0)
}

/// `splitBlock`: the part after the cursor becomes a new block (a paragraph after the end of a heading).
pub fn split_block(doc: &mut Doc) -> bool {
    let from = doc.sel.from();
    doc.delete(from, doc.sel.to());
    let (b, o) = doc.at(from);
    let blk = &doc.blocks[b];
    let (at_end, at_start) = (o == blk.content.len(), o == 0);
    let kind = if at_end { Kind::Paragraph } else { blk.kind.clone() };
    let path = blk.path.clone();
    if !at_end && at_start && blk.kind != Kind::Paragraph {
        doc.blocks[b].kind = Kind::Paragraph;
    }
    let right = doc.blocks[b].content.split_off(o);
    let id = doc.fresh();
    doc.blocks.insert(
        b + 1,
        super::doc::Block {
            id,
            path,
            kind,
            content: right,
        },
    );
    finish_at(doc, b + 1, 0)
}

/// `exitCode`: an empty paragraph after the code block, cursor in it.
pub fn exit_code(doc: &mut Doc) -> bool {
    let Some((b, _, _)) = same_block(doc) else { return false };
    if !doc.blocks[b].is_code() {
        return false;
    }
    let p = doc.para(doc.blocks[b].path.clone(), vec![]);
    doc.blocks.insert(b + 1, p);
    finish_at(doc, b + 1, 0)
}

/// A hard break in place of the selection, with the typing marks.
pub fn hard_break(doc: &mut Doc) -> bool {
    let br = Inl {
        atom: Atom::Break,
        marks: doc.typing_marks(),
    };
    if matches!(doc.blocks[doc.cursor().0].kind, Kind::Heading(_)) {
        // a heading holds no break: `replaceSelectionWith` splits it, the break opening a paragraph
        let from = doc.sel.from();
        doc.delete(from, doc.sel.to());
        let (b, o) = doc.at(from);
        let content = [vec![br], doc.blocks[b].content.split_off(o)].concat();
        let p = doc.para(doc.blocks[b].path.clone(), content);
        doc.blocks.insert(b + 1, p);
        return finish_at(doc, b + 1, 1);
    }
    doc.replace_sel(vec![br]);
    let pos = doc.sel.head;
    finish(doc, pos)
}

/// ↑/← at the very start of a field that opens with a code block, list or quote: a line above it.
pub fn line_above(doc: &mut Doc) -> bool {
    let first = &doc.blocks[0];
    // a leading rule: `Selection.atStart` is a node selection of it, which the cursor never equals
    if !doc.sel.empty()
        || (first.path.is_empty() && matches!(first.kind, Kind::Paragraph | Kind::Rule))
        || doc.sel.from() != doc.start_pos()
    {
        return false;
    }
    let p = doc.para(vec![], vec![]);
    doc.blocks.insert(0, p);
    finish_at(doc, 0, 0)
}

/// ⌫: undo the input rule just applied; else unblock; else delete or join backward.
pub fn backspace(doc: &mut Doc) -> bool {
    undo_input_rule(doc) || unblock(doc) || delete_backward(doc)
}

/// `undoInputRule`: the doc from before the rule, with the typed text inserted plainly.
pub fn undo_input_rule(doc: &mut Doc) -> bool {
    let Some(u) = doc.rule.take() else { return false };
    doc.blocks = u.blocks;
    let (b, o) = doc.at(u.from);
    let marks = doc.marks_at(b, o);
    doc.delete(u.from, u.to);
    let end = doc.insert(
        u.from,
        super::doc::chars(&u.text, if doc.blocks[b].is_code() { &[] } else { &marks }),
    );
    finish(doc, end)
}

/// ⌫ at the start of a code block or heading makes it a paragraph again.
pub fn unblock(doc: &mut Doc) -> bool {
    let (b, o) = doc.cursor();
    if !doc.sel.empty() || o > 0 || !matches!(doc.blocks[b].kind, Kind::Code(_) | Kind::Heading(_)) {
        return false;
    }
    doc.set_kind(b, Kind::Paragraph);
    finish_at(doc, b, 0)
}

/// The base ⌫, simplified from `joinBackward`: delete the selection or the char before; at a block's start,
/// drop a rule before it, merge a list item into the one before (or lift the first out of its list), lift a
/// quote's first line out of it, else join the line onto the one before.
pub fn delete_backward(doc: &mut Doc) -> bool {
    let (from, to) = (doc.sel.from(), doc.sel.to());
    if from < to {
        doc.delete(from, to);
        let (b, o) = doc.at(from);
        return finish_at(doc, b, o);
    }
    let (b, o) = doc.cursor();
    if o > 0 {
        doc.delete(from - 1, from);
        return finish(doc, from - 1);
    }
    if b == 0 {
        if let Some(frame) = doc.blocks[b].path.last() {
            if frame.is_item() {
                return lift(doc);
            }
            doc.blocks[b].path.pop();
            return finish_at(doc, b, 0);
        }
        return false;
    }
    if doc.blocks[b - 1].kind == Kind::Rule {
        doc.blocks.remove(b - 1);
        return finish_at(doc, b - 1, 0);
    }
    if delete_barrier(doc, b) {
        return finish_at(doc, b, 0);
    }
    let path = doc.blocks[b].path.clone();
    let prev_path = doc.blocks[b - 1].path.clone();
    let d = path.len().saturating_sub(1);
    let first_in_container = !path.is_empty() && (prev_path.len() <= d || prev_path[..=d] != path[..=d]);
    if first_in_container {
        let run = doc.run(b, d);
        match path[d] {
            Frame::Item { list, .. } => {
                let prev_item = match prev_path.get(d) {
                    Some(&Frame::Item { list: l, item, .. }) if l == list && prev_path[..d] == path[..d] => Some(item),
                    _ => None,
                };
                for i in run {
                    match prev_item {
                        Some(p) => {
                            if let Frame::Item { item, .. } = &mut doc.blocks[i].path[d] {
                                *item = p;
                            }
                        }
                        None => {
                            doc.blocks[i].path.remove(d);
                        }
                    }
                }
            }
            Frame::Quote { .. } => {
                doc.blocks[b].path.pop();
            }
        }
        return finish_at(doc, b, 0);
    }
    let content = doc.blocks.remove(b).content;
    let at = doc.blocks[b - 1].content.len();
    let pos = doc.pos(b - 1, at);
    doc.insert(pos, content);
    finish_at(doc, b - 1, at)
}

/// `deleteBarrier` at the cut before block `b`, when a quote or list ends just before it: a quote or list
/// after it joins it (`joinMaybeClear`); otherwise the node after it moves inside, a paragraph into a
/// list as a new item, and a following container of the same kind joins too. (Items of one list: the caller.)
fn delete_barrier(doc: &mut Doc, b: usize) -> bool {
    let (path, prev) = (doc.blocks[b].path.clone(), doc.blocks[b - 1].path.clone());
    let k = path.iter().zip(&prev).take_while(|(x, y)| x == y).count();
    let Some(&before) = prev.get(k) else { return false };
    let after = path.get(k).copied();
    // the node after the cut: a block, a quote, or a whole list (all its items)
    let node_end = |doc: &Doc, at: usize| match doc.blocks[at].path.get(k) {
        None => at + 1,
        Some(Frame::Quote { .. }) => doc.run(at, k).end,
        Some(&Frame::Item { list, .. }) => {
            let p = &doc.blocks[at].path;
            (at..doc.blocks.len())
                .take_while(|&i| {
                    let q = &doc.blocks[i].path;
                    q.len() > k && q[..k] == p[..k] && matches!(q[k], Frame::Item { list: l, .. } if l == list)
                })
                .last()
                .map_or(at + 1, |i| i + 1)
        }
    };
    let end = node_end(doc, b);
    let same_kind = |f: &Frame| match (*f, before) {
        (Frame::Quote { .. }, Frame::Quote { .. }) => true,
        (Frame::Item { order: x, .. }, Frame::Item { order: y, .. }) => x.is_some() == y.is_some(),
        _ => false,
    };
    let retarget = |f: &mut Frame| match (f, before) {
        (Frame::Quote { id }, Frame::Quote { id: q }) => *id = q,
        (Frame::Item { list, .. }, Frame::Item { list: l, .. }) => *list = l,
        _ => {}
    };
    let wrap = match (before, after) {
        (Frame::Quote { .. }, Some(Frame::Quote { .. })) => None,
        (Frame::Item { list, .. }, Some(Frame::Item { list: l, .. })) if l != list => None,
        (Frame::Item { .. }, Some(Frame::Item { .. })) => return false,
        (Frame::Quote { .. }, _) => Some(before),
        // list items hold `block+`
        (Frame::Item { list, order, tight, .. }, _) => Some(Frame::Item {
            list,
            item: doc.fresh(),
            order,
            tight,
            checked: None,
        }),
    };
    for i in b..end {
        match wrap {
            Some(f) => doc.blocks[i].path.insert(k, f),
            None => retarget(&mut doc.blocks[i].path[k]),
        }
    }
    if wrap.is_some()
        && let Some(next) = doc.blocks.get(end)
        && next.path.len() > k
        && next.path[..k] == prev[..k]
        && same_kind(&next.path[k])
    {
        for i in end..node_end(doc, end) {
            retarget(&mut doc.blocks[i].path[k]);
        }
    }
    true
}

/// `sinkListItem` (⇥): the item at the cursor goes into a list inside the item before it.
pub fn sink(doc: &mut Doc) -> bool {
    let (ab, ao) = doc.at(doc.sel.anchor);
    let (hb, ho) = doc.cursor();
    let (b, _) = doc.at(doc.sel.from());
    let Some(k) = doc.item_depth(b) else { return false };
    let Some(run) = selected_items(doc, k) else {
        return false;
    };
    let path = doc.blocks[b].path.clone();
    let Frame::Item { list, order, .. } = path[k] else {
        unreachable!()
    };
    let Some(prev) = run.start.checked_sub(1) else {
        return false;
    };
    let pp = doc.blocks[prev].path.clone();
    let outer = match pp.get(k) {
        Some(f @ Frame::Item { list: l, .. }) if *l == list && pp[..k] == path[..k] => *f,
        _ => return false,
    };
    // the item before already ends with a list of this kind: join it
    let nested = match pp.get(k + 1) {
        Some(Frame::Item {
            list: l,
            order: o,
            tight,
            ..
        }) if o.is_some() == order.is_some() => Some((*l, *o, *tight)),
        _ => None,
    };
    let (inner, inner_order, inner_tight) = nested.unwrap_or_else(|| (doc.fresh(), order.map(|_| 1), false));
    for i in run {
        let p = &doc.blocks[i].path;
        let Frame::Item { item, checked, .. } = p[k] else {
            unreachable!()
        };
        let frame = Frame::Item {
            list: inner,
            item,
            order: inner_order,
            tight: inner_tight,
            checked,
        };
        doc.blocks[i].path = [&p[..k], &[outer, frame], &p[k + 1..]].concat();
    }
    finish_selection(doc, (ab, ao), (hb, ho))
}

/// The selected sibling items, including their nested content. Tab works on the whole selection.
fn selected_items(doc: &Doc, depth: usize) -> Option<std::ops::Range<usize>> {
    let (first, _) = doc.at(doc.sel.from());
    let (last, _) = doc.at(doc.sel.to());
    let path = &doc.blocks[first].path;
    let Frame::Item { list, .. } = *path.get(depth)? else {
        return None;
    };
    let end_path = &doc.blocks[last].path;
    if end_path.len() <= depth
        || end_path[..depth] != path[..depth]
        || !matches!(end_path[depth], Frame::Item { list: l, .. } if l == list)
    {
        return None;
    }
    Some(doc.run(first, depth).start..doc.run(last, depth).end)
}

fn finish_selection(doc: &mut Doc, anchor: (usize, usize), head: (usize, usize)) -> bool {
    doc.stored = None;
    doc.rule = None;
    doc.fix();
    doc.sel = Sel {
        anchor: doc.pos(anchor.0, anchor.1),
        head: doc.pos(head.0, head.1),
    };
    true
}

/// `liftListItem` (⇧⇥): out to the outer list (later siblings come along as its children), or out of the list.
pub fn lift(doc: &mut Doc) -> bool {
    let anchor = doc.at(doc.sel.anchor);
    let head = doc.at(doc.sel.head);
    let (b, _) = doc.at(doc.sel.from());
    let Some(k) = doc.item_depth(b) else { return false };
    let Some(run) = selected_items(doc, k) else {
        return false;
    };
    let path = doc.blocks[b].path.clone();
    match k.checked_sub(1).map(|i| path[i]) {
        Some(Frame::Item {
            list: ol,
            order: oo,
            tight: ot,
            ..
        }) => {
            let Frame::Item {
                list, item, checked, ..
            } = doc.blocks[run.end - 1].path[k]
            else {
                unreachable!()
            };
            let lifted = Frame::Item {
                list: ol,
                item,
                order: oo,
                tight: ot,
                checked,
            };
            let mut end = run.end;
            while end < doc.blocks.len() && {
                let p = &doc.blocks[end].path;
                p.len() > k && p[..k] == path[..k] && matches!(p[k], Frame::Item { list: l, .. } if l == list)
            } {
                end += 1;
            }
            for i in run.clone() {
                let p = &doc.blocks[i].path;
                let Frame::Item { item, checked, .. } = p[k] else {
                    unreachable!()
                };
                let frame = Frame::Item {
                    list: ol,
                    item,
                    order: oo,
                    tight: ot,
                    checked,
                };
                doc.blocks[i].path = [&p[..k - 1], &[frame], &p[k + 1..]].concat();
            }
            for i in run.end..end {
                let p = &doc.blocks[i].path;
                doc.blocks[i].path = [&p[..k - 1], &[lifted], &p[k..]].concat();
            }
        }
        _ => {
            for i in run {
                doc.blocks[i].path.remove(k);
            }
        }
    }
    finish_selection(doc, anchor, head)
}

/// `toggleMark`: on a selection, remove the mark if any of it has it, else add it (not over the ends'
/// whitespace); on a cursor, toggle the stored mark.
pub fn toggle_mark(doc: &mut Doc, m: &Mark) -> bool {
    let (b, _) = doc.cursor();
    if doc.blocks[b].is_code() {
        return false;
    }
    let (from, to) = (doc.sel.from(), doc.sel.to());
    if from == to {
        let cur = doc.typing_marks();
        doc.stored = Some(if cur.iter().any(|x| x.same_type(m)) {
            without_mark(&cur, m)
        } else {
            with_mark(&cur, m)
        });
        return true;
    }
    if doc.has_mark(from, to, m) {
        doc.remove_mark(from, to, m);
    } else {
        let ws = |p: usize| {
            let (b, o) = doc.at(p);
            doc.blocks[b]
                .content
                .get(o)
                .is_some_and(|i| matches!(i.atom, Atom::Char(c) if is_js_space(c)))
        };
        let (mut f, mut t) = (from, to);
        while f < t && ws(f) {
            f += 1;
        }
        while t > f && ws(t - 1) {
            t -= 1;
        }
        doc.add_mark(f, t, m);
    }
    doc.rule = None;
    true
}

#[cfg(test)]
mod tests {
    use super::super::markdown::serialize;
    use super::super::rules::type_text;
    use super::*;

    #[test]
    fn tab_nests_and_shift_tab_lifts() {
        let mut d = Doc::new("");
        type_text(&mut d, "- a", None);
        enter(&mut d, None);
        type_text(&mut d, "b", None);
        assert!(sink(&mut d));
        assert_eq!(serialize(&d), "* a\n  * b");
        assert!(lift(&mut d));
        assert_eq!(serialize(&d), "* a\n* b");
        assert!(lift(&mut d));
        assert_eq!(serialize(&d), "* a\n\nb");
        assert!(!sink(&mut d));
    }

    #[test]
    fn enter_on_an_empty_item_leaves_the_list() {
        let mut d = Doc::new("");
        type_text(&mut d, "- a", None);
        enter(&mut d, None);
        enter(&mut d, None);
        type_text(&mut d, "b", None);
        assert_eq!(serialize(&d), "* a\n\nb");
    }

    #[test]
    fn backspace_undoes_a_rule_and_unblocks() {
        let mut d = Doc::new("");
        type_text(&mut d, "**a**", None);
        assert!(backspace(&mut d));
        assert_eq!(serialize(&d), "\\*\\*a\\*\\*");
        let mut d = Doc::new("```ts\nx\n```");
        assert!(backspace(&mut d));
        assert_eq!(serialize(&d).trim(), "x");
    }

    #[test]
    fn shift_enter_breaks_and_exits_code() {
        let mut d = Doc::new("");
        type_text(&mut d, "a", None);
        shift_enter(&mut d);
        type_text(&mut d, "b", None);
        assert_eq!(serialize(&d), "a\\\nb");
        let mut d = Doc::new("```\nx\n```");
        let end = d.pos(0, 1);
        d.select(end, end);
        shift_enter(&mut d);
        type_text(&mut d, "y", None);
        assert_eq!(serialize(&d), "```\nx\n```\n\ny");
    }

    #[test]
    fn toggles_marks() {
        let mut d = Doc::new("one two");
        d.select(5, 8);
        toggle_mark(&mut d, &Mark::Code);
        assert_eq!(serialize(&d), "one `two`");
        toggle_mark(&mut d, &Mark::Code);
        assert_eq!(serialize(&d), "one two");
        let mut d = Doc::new("a");
        d.select(2, 2);
        toggle_mark(&mut d, &Mark::Strike);
        type_text(&mut d, "b", None);
        assert_eq!(serialize(&d), "a~~b~~");
    }
}
