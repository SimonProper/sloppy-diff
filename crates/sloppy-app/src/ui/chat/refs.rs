//! owner: refs-svg — upstream 29b2e3d `Refs.svelte` / `RefCard.svelte`
//! An answer's `path:line` refs as chips that open into the lines they point at: from the diff, else the
//! file read whole, found again by what they read once the code has moved, kept as they were once gone.
//! A ref on a line of its own is the header of its lines, which open under it in place. One written in a
//! sentence is a chip (Rune's Markdown has no inline elements of an app's own), its lines opening under the
//! block (paragraph, list item) it's in, the chip lit.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use pulldown_cmark::{Event, Options, Parser, Tag};
use rune::{El, Tx, col, el, row, text};
use sloppy_chat::{find_ref, parse_ref, path_in, whole_as_diff};
use sloppy_core::types::{DiffFile, SavedRefs, WholeFile, in_span};

use super::lines_chip::OnAnchor;
use crate::AppState;
use crate::ui::chat::diagram::render_diagram;
use crate::ui::chat::diagram_view::{DiagramProps, Shown, diagram_frame, drawn, placeholder, put_dialog};
use crate::ui::chat::markdown::{ref_lines, ref_links, ref_names, ref_spans};
use crate::ui::chat::{MarkdownOpts, markdown, model_markdown};
use crate::ui::chats::hunk_excerpt::hr;
use crate::ui::diff::diff_rows;
use crate::ui::visual::primitives::dialog;
use crate::ui::visual::{Look, Size, Variant, button, t, ty};

/// A file read whole for refs outside the diff: None while it's read.
type Whole = Option<Result<Arc<WholeFile>, String>>;

/// `AppState.threads.refs`.
#[derive(Default)]
pub struct RefsUi {
    /// refs opened, by `{owner}#{ref as written}`
    pub open: HashSet<String>,
    /// files read whole, by `whole_key`
    pub whole: HashMap<String, Whole>,
    /// 35eaee8: the answers' drawings as shown, by `{owner}/svg{hash}`; none yet, at their first step
    pub diagrams: HashMap<String, Shown>,
    /// the drawing open in its dialog
    pub enlarged: Option<String>,
}

fn whole_key(repo: &str, rev: &str, path: &str) -> String {
    format!("{repo}\0{rev}\0{path}")
}

/// What an answer's refs open from, and what's open of them now.
#[derive(Clone, Default)]
pub struct AnswerRefs {
    /// the answer's own key, `{thread}/{message}` or `session:{id}/{item}`
    pub owner: String,
    /// the lines the refs pointed at when the answer was written
    pub saved: Option<SavedRefs>,
    /// the diff the answer is beside, refs to it open their lines from it
    pub files: Arc<Vec<DiffFile>>,
    /// where the files are read from for a ref outside the diff: (repo, rev), rev "" for the working tree
    pub source: Option<(String, String)>,
    pub on_jump: Option<OnAnchor>,
    /// the refs open, as written
    open: HashSet<String>,
    whole: HashMap<String, Whole>,
    diagrams: HashMap<String, Shown>,
    enlarged: Option<String>,
}

impl fmt::Debug for AnswerRefs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnswerRefs")
            .field("owner", &self.owner)
            .field("open", &self.open)
            .finish()
    }
}

impl PartialEq for AnswerRefs {
    // ponytail: what the view shows, the callbacks and the diff are taken as the same
    fn eq(&self, o: &Self) -> bool {
        (&self.owner, &self.saved, &self.source, &self.open) == (&o.owner, &o.saved, &o.source, &o.open)
            && (&self.diagrams, &self.enlarged) == (&o.diagrams, &o.enlarged)
            && self.whole.len() == o.whole.len()
    }
}

impl AnswerRefs {
    /// `owner`'s refs as the store has them open now.
    pub fn new(s: &AppState, owner: String, saved: Option<SavedRefs>, files: Arc<Vec<DiffFile>>) -> Self {
        let prefix = format!("{owner}#");
        let st = &s.threads.refs;
        AnswerRefs {
            open: (st.open.iter())
                .filter_map(|k| k.strip_prefix(&prefix))
                .map(str::to_string)
                .collect(),
            whole: st.whole.clone(),
            diagrams: st.diagrams.clone(),
            enlarged: st.enlarged.clone(),
            owner,
            saved,
            files,
            ..Default::default()
        }
    }

    pub fn source(self, repo: String, rev: String) -> Self {
        AnswerRefs {
            source: Some((repo, rev)),
            ..self
        }
    }

    pub fn on_jump(self, f: Option<OnAnchor>) -> Self {
        AnswerRefs { on_jump: f, ..self }
    }

    fn saved_of(&self, key: &str) -> Option<&str> {
        self.saved.as_ref()?.get(key).map(String::as_str)
    }

    /// the ref's path from the source's root, when there's a source to read it from
    fn path(&self, key: &str) -> Option<(String, String, String)> {
        let (repo, rev) = self.source.as_ref()?;
        let path = path_in(repo, &parse_ref(key)?.path)?;
        Some((repo.clone(), rev.clone(), path))
    }
}

/// A chip pressed: its lines opened in its place, or folded; with nothing to show them from, its file in the
/// diff at least.
pub(crate) fn press(s: &mut AppState, tx: &mut Tx, r: &AnswerRefs, key: &str) {
    let Some(rf) = parse_ref(key) else { return };
    let id = format!("{}#{key}", r.owner);
    if s.threads.refs.open.remove(&id) {
        return;
    }
    let found = find_ref(&r.files, &rf, r.saved_of(key));
    let in_diff = found.as_ref().is_some_and(|f| f.span.is_some() || f.changed.is_some());
    let path = r.path(key);
    if !in_diff && path.is_none() {
        if let (Some(f), Some(jump)) = (found, &r.on_jump) {
            jump(s, tx, &f.anchor);
        }
        return;
    }
    s.threads.refs.open.insert(id);
    if let Some((repo, rev, path)) = path.filter(|_| !in_diff) {
        let k = whole_key(&repo, &rev, &path);
        if s.threads.refs.whole.contains_key(&k) {
            return;
        }
        s.threads.refs.whole.insert(k.clone(), None);
        s.shell.bridge().clone().command(
            async move { sloppy_diff::get_whole_file(&repo, &rev, &path).await },
            move |s: &mut AppState, _, got| {
                let got = got.map(Arc::new).map_err(|e| e.to_string());
                s.threads.refs.whole.insert(k, Some(got));
            },
        );
    }
}

/// The top-level blocks of `src`, a list's items each one of their own: where an open ref's lines go after.
fn blocks(src: &str) -> Vec<Range<usize>> {
    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let (mut depth, mut list) = (0usize, false);
    let mut out = Vec::new();
    for (ev, r) in Parser::new_ext(src, opts).into_offset_iter() {
        match ev {
            Event::Start(tag) => {
                match (depth, &tag) {
                    (0, Tag::List(_)) => list = true,
                    (0, _) => out.push(r),
                    (1, Tag::Item) if list => out.push(r),
                    _ => {}
                }
                depth += 1;
            }
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                list &= depth > 0;
            }
            _ if depth == 0 => out.push(r),
            _ => {}
        }
    }
    out
}

/// The refs a block is nothing but (bare, in code spans, a bullet's): the ones drawn as headers in its place.
fn alone(md: &str, block: &Range<usize>, spans: &[(Range<usize>, String)]) -> Vec<String> {
    let mut rest = md[block.clone()].to_string();
    let mut keys = Vec::new();
    for (at, key) in spans.iter().rev().filter(|(at, _)| block.contains(&at.start)) {
        rest.replace_range(at.start - block.start..at.end.min(block.end) - block.start, "");
        if !keys.contains(key) {
            keys.insert(0, key.clone());
        }
    }
    if rest.chars().all(|c| c.is_whitespace() || "`-*+".contains(c)) {
        keys
    } else {
        Vec::new()
    }
}

/// An answer's text with its refs: one on a line of its own the header of its lines, open or not, in the
/// line's place; one in a sentence a chip, its lines after the block it's in once open.
pub fn answer_with_refs(md: &str, r: &AnswerRefs, opts: MarkdownOpts) -> El {
    let spans = ref_spans(md);
    let names = ref_names(&spans);
    let blocks = blocks(md);
    // each ref's lines once: (the text up to here, on from here, the ref, a header in its block's place)
    let mut cuts: Vec<(usize, usize, String, bool)> = Vec::new();
    for b in &blocks {
        let keys = alone(md, b, &spans);
        // written alone a second time: left a chip, a key is one element
        if keys.iter().any(|k| cuts.iter().any(|c| &c.2 == k)) {
            continue;
        }
        for (i, key) in keys.into_iter().enumerate() {
            cuts.push((if i == 0 { b.start } else { b.end }, b.end, key, true));
        }
    }
    let block_end = |at: usize| blocks.iter().find(|b| b.contains(&at)).map_or(md.len(), |b| b.end);
    for (at, key) in &spans {
        if r.open.contains(key) && !cuts.iter().any(|c| &c.2 == key) {
            let end = block_end(at.start);
            cuts.push((end, end, key.clone(), false));
        }
    }
    // a part of a drawing opened: under the drawing
    for key in &r.open {
        let part = [format!("data-ref=\"{key}\""), format!("data-ref='{key}'")];
        if let Some(at) = part.iter().filter_map(|p| md.find(p.as_str())).min()
            && !cuts.iter().any(|c| &c.2 == key)
        {
            let end = block_end(at);
            cuts.push((end, end, key.clone(), false));
        }
    }
    cuts.sort_by_key(|c| c.0);
    let me = Rc::new(r.clone());
    let shared = me.clone();
    let on_ref: Rc<dyn Fn(&mut AppState, &str, &mut Tx)> = Rc::new(move |s, key, tx| press(s, tx, &shared, key));
    let shared = Rc::new(r.clone());
    let opts = MarkdownOpts {
        on_ref: Some(on_ref),
        diagrams: Some(Rc::new(move |src: &str, open| {
            Some(if open { placeholder() } else { drawing(&shared, src)? })
        })),
        ..opts
    };
    let open = |k: &str| r.open.contains(k);
    let mut out = col().w_full();
    let mut from = 0;
    let mut n = 0;
    let mut part = |out: El, to: usize, from: &mut usize| {
        if to <= *from {
            return out;
        }
        let seg = &md[*from..to];
        *from = to;
        n += 1;
        out.child(
            col()
                .key(format!("{}/md{n}", r.owner))
                .w_full()
                .child(markdown(&model_markdown(&ref_links(seg, &names, &open)), opts.clone())),
        )
    };
    for (to, resume, key, bar) in &cuts {
        out = part(out, *to, &mut from).child(card(
            &me,
            key,
            names.get(&parse_ref(key).map(|p| p.path).unwrap_or_default()),
            *bar,
        ));
        from = from.max(*resume);
    }
    part(out, md.len(), &mut from)
}

/// The answer still being written, in the elements `answer_with_refs` puts it in once it's all in (its first
/// stretch of markdown): the same ones then, so nothing leaves and comes back, which would fade out and in.
pub fn answer_unsettled(r: &AnswerRefs, md: El) -> El {
    col()
        .w_full()
        .child(col().key(format!("{}/md1", r.owner)).w_full().child(md))
}

/// 35eaee8: an answer's drawing in its frame, and in its dialog while it's enlarged.
fn drawing(r: &Rc<AnswerRefs>, src: &str) -> Option<El> {
    let d = render_diagram(src)?;
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    let key = format!("{}/svg{:08x}", r.owner, h.finish() as u32);
    let shown = r.diagrams.get(&key).copied().unwrap_or(Shown {
        at: d.first,
        before: false,
    });
    let drawn = drawn(&d, shown, &r.files, r.saved.as_ref(), &r.open)?;
    let props = |big: bool| {
        let (k1, k2, refs) = (key.clone(), key.clone(), r.clone());
        DiagramProps {
            key: if big { format!("{key}/big") } else { key.clone() },
            diagram: d.clone(),
            shown,
            drawn: drawn.clone(),
            big,
            on_show: Rc::new(move |s: &mut AppState, to| {
                s.threads.refs.diagrams.insert(k1.clone(), to);
            }),
            on_ref: Rc::new(move |s: &mut AppState, tx: &mut Tx, k: &str| press(s, tx, &refs, k)),
            on_expand: (!big).then(|| {
                Rc::new(move |s: &mut AppState| s.threads.refs.enlarged = Some(k2.clone())) as Rc<dyn Fn(&mut AppState)>
            }),
        }
    };
    let frame = diagram_frame(props(false));
    if r.enlarged.as_deref() != Some(key.as_str()) {
        return Some(frame);
    }
    // as big as the window, a dialog of its own so its keys never reach the panel
    let big = diagram_frame(props(true)).my(0.0).border(0.0, t().line);
    let dialog = dialog(
        &format!("{key}/dialog"),
        None,
        1040.0,
        col().padding(16.0).child(big),
        |s| {
            s.threads.refs.enlarged = None;
        },
    );
    put_dialog(dialog);
    Some(frame)
}

const GHOST: Look = Look {
    variant: Variant::Ghost,
    size: Size::Xs,
    icon: false,
    pressed: false,
};

/// One ref's lines: their header, then them once it's open. A `bar` is written on a line of its own, there
/// in its place open or not; the other is under its chip's block while it's open.
fn card(r: &Rc<AnswerRefs>, key: &str, name: Option<&String>, bar: bool) -> El {
    let th = t();
    let Some(rf) = parse_ref(key) else { return el() };
    let open = !bar || r.open.contains(key);
    let saved = r.saved_of(key);
    let in_diff = find_ref(&r.files, &rf, saved).filter(|f| f.span.is_some() || f.changed.is_some());
    let path = r.path(key);
    // not in the diff: the file read whole, its lines unchanged
    let whole: Whole = match (&in_diff, &path) {
        (None, Some((repo, rev, p))) => r.whole.get(&whole_key(repo, rev, p)).cloned().flatten(),
        _ => None,
    };
    let as_diff = match (&whole, &path) {
        (Some(Ok(w)), Some((_, _, p))) => vec![whole_as_diff(p, w)],
        _ => Vec::new(),
    };
    let found = in_diff.or_else(|| find_ref(&as_diff, &rf, saved));
    let label = match &found {
        None => ref_lines(&rf),
        Some(f) if f.span.is_some() => f.anchor.label.clone(),
        Some(_) => "changed since".into(),
    };
    let jump = match find_ref(&r.files, &rf, saved).filter(|f| f.span.is_some() || f.changed.is_some()) {
        Some(f) => Some(f.anchor),
        None => find_ref(&r.files, &rf, None).map(|f| f.anchor),
    };

    let id = format!("{}#{key}", r.owner);
    let mono = ty::UI.mono();
    let mut header = row().h(30.0).pr(4.0).gap(8.0).items_center().child(
        row()
            .key(format!("{id}/head"))
            .role("button")
            .focusable(true)
            .help(format!("{}, click to {}", rf.path, if open { "close" } else { "open" }))
            .h_full()
            .grow(1.0)
            .min_w(0.0)
            .shrink()
            .pl(10.0)
            .gap(6.0)
            .items_center()
            .hover_group()
            .child(text(if open { "▾" } else { "▸" }).font(mono).color(th.faint))
            .child(
                text(name.cloned().unwrap_or(rf.path.clone()))
                    .font(mono)
                    .color(th.muted)
                    .group_color(th.fg)
                    .truncate_head(),
            )
            .child(text(format!("· {label}")).font(mono).color(th.faint))
            .on_press_tx({
                let (r, key) = (r.clone(), key.to_string());
                move |s: &mut AppState, tx: &mut Tx| press(s, tx, &r, &key)
            }),
    );
    if let (Some(go), Some(anchor)) = (r.on_jump.clone(), jump) {
        header = header.child(
            button(GHOST)
                .key(format!("{}#{key}/jump", r.owner))
                .child(GHOST.label("Show in diff ↗"))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| go(s, tx, &anchor)),
        );
    }
    let note = |s: String, c| text(s).font(ty::UI).color(c).wrap().px(12.0).py(8.0);
    let body = match (&found, &whole) {
        _ if !open => None,
        (None, Some(Err(_))) => Some(note(
            format!("Couldn't read {}", path.map(|p| p.2).unwrap_or_default()),
            th.faint,
        )),
        (None, _) => None,
        (Some(f), _) => Some(match (f.hunk, &f.span, &f.changed) {
            (Some(hunk), Some(span), _) => {
                let rows: Vec<_> = f.rows.clone().map(|i| (Arc::new(hunk.lines[i].clone()), i)).collect();
                let span = span.clone();
                diff_rows::<AppState>(&rows, move |i, l| in_span(&span, i as u32, l, None), |_| false, None)
            }
            // gone: the lines as they read when the answer was written
            (_, _, Some(changed)) => text(changed.clone())
                .font(ty::CODE)
                .color(th.fg)
                .wrap()
                .px(12.0)
                .py(8.0),
            _ => note("The file has no line there anymore.".into(), th.muted),
        }),
    };
    let mut card = col()
        .key(format!("{}#{key}/card", r.owner))
        .my(if bar { 4.0 } else { 8.0 })
        .w_full()
        .radius(8.0)
        .border(1.0, th.line)
        .fill(th.surface)
        .clip_rounded(8.0)
        .child(header);
    if let Some(body) = body {
        card = card.child(hr()).child(body);
    }
    card
}

#[cfg(test)]
mod tests;
