//! owner: D5-WP8 — 50 §6.10: paste/copy (D5-R116)

use super::doc::{Block, Doc, Frame, Kind, Mark, Sel, chars};
use super::markdown::{extension_of, parse, serialize};
use sloppy_core::js::{is_js_space, js_trim};

/// D5-R116 paste of `text` at the selection. `plain` is ⇧-paste; `last_copy` is D3b's `(text, path)` of the
/// last diff copy (`DiffCopy`), so lines copied from the diff paste as code in their file's language.
pub fn paste(doc: &mut Doc, text: &str, plain: bool, last_copy: Option<(&str, &str)>) {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let (b, _) = doc.at(doc.sel.from());
    let in_code = doc.blocks[b].is_code();
    doc.rule = None;
    if !js_trim(&text).is_empty() && !in_code {
        let t = js_trim(&text);
        let url = (t.starts_with("http://") || t.starts_with("https://"))
            && t.split_once("://").is_some_and(|(_, r)| !r.is_empty())
            && !t.contains(is_js_space);
        if !doc.sel.empty() && url {
            let (from, to) = (doc.sel.from(), doc.sel.to());
            doc.add_mark(
                from,
                to,
                &Mark::Link {
                    href: t.to_string(),
                    title: None,
                },
            );
            return;
        }
        let squash = |s: &str| s.chars().filter(|c| !is_js_space(*c)).collect::<String>();
        if let Some((_, path)) = last_copy.filter(|(c, _)| squash(c) == squash(&text)) {
            let lang = extension_of(path);
            let lines = text.trim_end_matches('\n');
            if lines.contains('\n') {
                insert_block(doc, Kind::Code(lang), lines);
            } else {
                doc.replace_sel(chars(js_trim(lines), &[Mark::Code]));
                doc.fix();
            }
            return;
        }
    }
    if in_code {
        doc.replace_sel(chars(&text, &[]));
        doc.fix();
        return;
    }
    let pasted = if plain {
        // a paragraph a line (`split(/\n+/)`: empty only at the ends)
        let parts: Vec<&str> = text.split('\n').collect();
        let last = parts.len() - 1;
        let mut d = Doc::from_blocks(vec![]);
        let mut blocks = vec![];
        for (i, l) in parts.into_iter().enumerate() {
            if !l.is_empty() || i == 0 || i == last {
                blocks.push(d.para(vec![], chars(l, &[])));
            }
        }
        blocks
    } else {
        parse(&text).blocks
    };
    insert_blocks(doc, pasted);
}

/// `replaceSelectionWith(node)` for a code block or a rule: replaces an empty block, else goes before, after
/// or splits it. The cursor goes on to the next textblock (`Selection.near(end, 1)`); without one it ends
/// the code, or the rule is selected.
fn insert_block(doc: &mut Doc, kind: Kind, text: &str) {
    let from = doc.sel.from();
    doc.delete(from, doc.sel.to());
    let (b, o) = doc.at(from);
    let path = doc.blocks[b].path.clone();
    let code = Block {
        id: doc.fresh(),
        path: path.clone(),
        kind,
        content: chars(text, &[]),
    };
    let len = doc.blocks[b].content.len();
    let at = if len == 0 {
        doc.blocks[b] = code;
        b
    } else if o == 0 {
        doc.blocks.insert(b, code);
        b
    } else {
        if o < len {
            let right = doc.blocks[b].content.split_off(o);
            let rest = Block {
                id: doc.fresh(),
                path,
                kind: doc.blocks[b].kind.clone(),
                content: right,
            };
            doc.blocks.insert(b + 1, rest);
        }
        doc.blocks.insert(b + 1, code);
        b + 1
    };
    let next = (at + 1..doc.blocks.len()).find(|&i| doc.blocks[i].kind != Kind::Rule);
    doc.fix();
    doc.sel = match next {
        Some(i) => Sel::cursor(doc.pos(i, 0)),
        None if doc.blocks[at].kind == Kind::Rule => {
            let p = doc.pos(at, 0);
            Sel { anchor: p, head: p + 1 }
        }
        None => Sel::cursor(doc.pos(at, doc.blocks[at].content.len())),
    };
    doc.stored = None;
}

/// Pasted blocks as an open slice at the cursor (`Slice.maxOpen`), inside the cursor's containers: the
/// containers the first block opens are dropped (list items go into the cursor's list instead), its text joins
/// the text before the cursor, and the text after it joins the last block. At a block's start, a slice opening
/// with a defining node (list item, heading, code block) goes before the block whole. A lone rule is a node
/// (`replaceSelectionWith`).
// ponytail: matches ProseMirror's replaceRange/Fitter for the shapes a markdown paste gives (checked against
// the old editor); deeper fitting, e.g. a list item's required first paragraph, isn't modelled.
fn insert_blocks(doc: &mut Doc, pasted: Vec<Block>) {
    if let [only] = &pasted[..]
        && only.kind == Kind::Rule
    {
        return insert_block(doc, Kind::Rule, "");
    }
    let from = doc.sel.from();
    doc.delete(from, doc.sel.to());
    let (b, o) = doc.at(from);
    let base: Vec<Frame> = doc.blocks[b].path.clone();
    let mut pasted = doc.adopt(pasted, &[]);
    let first_frame = pasted[0].path.first().copied();
    let defining = match first_frame {
        Some(f) => f.is_item(),
        None => matches!(pasted[0].kind, Kind::Heading(_) | Kind::Code(_)),
    };
    let nonempty = !doc.blocks[b].content.is_empty();
    let joins = !(o == 0 && defining) && pasted[0].kind != Kind::Rule;
    // a list item fits any list: its list becomes the cursor's
    let into_list = joins
        && matches!(
            (base.last(), first_frame),
            (Some(Frame::Item { .. }), Some(Frame::Item { .. }))
        );
    let first_path = pasted[0].path.clone();
    for block in &mut pasted {
        let mut prefix = base.clone();
        if into_list
            && let (
                Some(Frame::Item {
                    list,
                    item,
                    order,
                    tight,
                    checked,
                }),
                Some(Frame::Item {
                    list: first_list,
                    item: first_item,
                    ..
                }),
                Some(Frame::Item {
                    list: l,
                    item: i,
                    order: o,
                    tight: t,
                    checked: c,
                }),
            ) = (base.last().copied(), first_frame, block.path.first_mut())
            && *l == first_list
        {
            prefix.pop();
            (*l, *o, *t) = (list, order, tight);
            if *i == first_item {
                (*i, *c) = (item, checked);
            }
        } else if joins {
            // the slice's open start (the first block's containers) opens into the cursor's block
            let open = block.path.iter().zip(&first_path).take_while(|(x, y)| x == y).count();
            block.path.drain(..open);
        }
        block.path = [prefix, block.path.clone()].concat();
    }
    let plain_para = |x: &Block| x.path == base && x.kind == Kind::Paragraph;
    if pasted.len() == 1 && (plain_para(&pasted[0]) || joins) {
        let content = pasted.remove(0).content;
        let end = doc.insert(from, content);
        doc.sel = Sel::cursor(end);
        doc.stored = None;
        doc.fix();
        return;
    }
    let right = doc.blocks[b].content.split_off(o);
    let kind = doc.blocks[b].kind.clone();
    let mut at = b + 1;
    if plain_para(&pasted[0]) || joins {
        let first = pasted.remove(0);
        doc.blocks[b].content.extend(first.content);
    } else if o == 0 && (nonempty || kind == Kind::Paragraph) {
        doc.blocks.remove(b);
        at = b;
    }
    let last = at + pasted.len() - 1;
    doc.blocks.splice(at..at, pasted);
    if doc.blocks[last].kind == Kind::Rule {
        // a closed end: the text after the cursor stays a block of its own, else the rule is selected
        if right.is_empty() {
            doc.fix();
            let p = doc.pos(last, 0);
            doc.sel = Sel { anchor: p, head: p + 1 };
        } else {
            let rest = Block {
                id: doc.fresh(),
                path: base,
                kind,
                content: right,
            };
            doc.blocks.insert(last + 1, rest);
            doc.fix();
            doc.sel = Sel::cursor(doc.pos(last + 1, 0));
        }
        doc.stored = None;
        return;
    }
    let off = doc.blocks[last].content.len();
    let tail = if doc.blocks[last].is_code() {
        chars(&right.iter().map(|i| i.text_char()).collect::<String>(), &[])
    } else {
        right
    };
    doc.blocks[last].content.extend(tail);
    doc.fix();
    doc.sel = Sel::cursor(doc.pos(last, off));
    doc.stored = None;
}

/// ⌘C/⌘X: the selection as markdown, a lone code block as its text; None for an empty selection.
pub fn copy_out(doc: &Doc) -> Option<String> {
    (!doc.sel.empty()).then(|| copy_range(doc, doc.sel.from(), doc.sel.to()))
}

/// The slice `from..to` with its containers (`clipboardTextSerializer`).
pub fn copy_range(doc: &Doc, from: usize, to: usize) -> String {
    if from >= to {
        return String::new();
    }
    let (starts, _) = doc.layout();
    let node_start = |b: usize| starts[b] - usize::from(doc.blocks[b].kind != Kind::Rule);
    let node_end = |b: usize| starts[b] + doc.blocks[b].content.len() + 1;
    let Some(b1) = (0..doc.blocks.len()).find(|&b| node_end(b) > from) else {
        return String::new();
    };
    let Some(b2) = (b1..doc.blocks.len()).rfind(|&b| node_start(b) < to) else {
        return String::new();
    };
    let mut blocks = doc.blocks[b1..=b2].to_vec();
    blocks
        .last_mut()
        .expect("a block")
        .content
        .truncate(to.saturating_sub(starts[b2]));
    let n = from.saturating_sub(starts[b1]).min(blocks[0].content.len());
    blocks[0].content.drain(..n);
    // The view copies `selection.content()`, a slice with every ancestor (`includeParents`): text inside a
    // list item copies as `* text`, inside a heading as `# text`. Its content is always doc blocks, so the
    // old `textBetween` fallback for an invalid doc can't happen.
    if let [only] = &blocks[..]
        && only.path.is_empty()
        && only.is_code()
    {
        return only.text();
    }
    serialize(&Doc::from_blocks(blocks))
}
