//! owner: refs-svg — upstream 35eaee8 `src/lib/chat/diagram.ts`, the `.diagram` rules of `layout.css`,
//! `DiagramDialog.svelte`
//! A sanitised drawing (`diagram::render_diagram`) in the app's theme: its styles resolved here as the old
//! stylesheet would have (resvg's CSS has no `:is`, `:not` or `color-mix`), rasterised with resvg, re-drawn
//! for each step, state, theme and open ref. Its parts with refs tinted by how the diff changed their lines
//! and pressed to open them under the drawing.
// GAP(refs-svg-3): no glide of keyed parts between steps, no hover lighting of groups or ref parts, labels
// aren't shrunk to their box nor ringed off lines, no tooltip with a part's counts; parts with refs are
// pressed by pointer only (the drawing is one image, not elements a keyboard can reach)

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use resvg::usvg::roxmltree::{Document, Node, NodeId};
use resvg::{tiny_skia, usvg};
use rune::color::srgb_encode;
use rune::{Color, El, Pixels, Tx, col, el, row, text};
use sloppy_core::types::{DiffFile, LineKind, SavedRefs};

use super::diagram::{Diagram, MAX_DOTS};
use crate::AppState;
use crate::ui::visual::{Icon, Look, Size, Variant, button, t, ty};

/// How a drawing is shown: its step (0 the overview), and the before rather than the after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Shown {
    pub at: u32,
    pub before: bool,
}

/// How a ref's lines changed in the diff (`refChange`): None when they're not in it.
pub fn ref_change(files: &[DiffFile], key: &str, saved: Option<&str>) -> Option<(LineKind, bool, u32, u32)> {
    let r = sloppy_chat::parse_ref(key)?;
    let found = sloppy_chat::find_ref(files, &r, saved)?;
    let (hunk, span) = (found.hunk?, found.span?);
    let end = (span.end as usize + 1).min(hunk.lines.len());
    let lines = &hunk.lines[(span.start as usize).min(end)..end];
    let add = lines.iter().filter(|l| l.kind == LineKind::Add).count() as u32;
    let del = lines.iter().filter(|l| l.kind == LineKind::Del).count() as u32;
    // (kind, both, added, removed): Ctx for unchanged
    let kind = match (add, del) {
        (0, 0) => LineKind::Ctx,
        (_, 0) => LineKind::Add,
        (0, _) => LineKind::Del,
        _ => LineKind::Add,
    };
    Some((kind, add > 0 && del > 0, add, del))
}

/// past this share of the drawing a box is a frame: the tint keeps to its outline
const FRAME: f32 = 0.2;
/// what's kept round what's drawn when a drawing's cut to it
const MARGIN: f32 = 24.0;
/// device pixels a unit of the drawing is rasterised at: half as big again, at 2×
const SCALE: f32 = 3.0;
const SHAPE: [&str; 4] = ["rect", "circle", "ellipse", "polygon"];
const SANS: &str = "Helvetica Neue, Helvetica, Arial, sans-serif";
const MONO: &str = "Menlo, Monaco, monospace";

fn hex(c: Color) -> String {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (srgb_encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `color-mix(in oklab, a p, b)`
fn mix(a: Color, p: f32, b: Color) -> Color {
    let (x, y) = (a.to_oklab(), b.to_oklab());
    Color::from_oklab([0, 1, 2, 3].map(|i| x[i] * p + y[i] * (1.0 - p)))
}

fn classes<'a>(n: Node<'a, 'a>) -> impl Iterator<Item = &'a str> {
    n.attribute("class").unwrap_or_default().split_whitespace()
}

fn has_class(n: Node, c: &str) -> bool {
    classes(n).any(|x| x == c)
}

/// the drawing's parts hidden at `shown`: a step not reached, the other state, or an earlier step of the
/// same keyed thing (`goTo`, `showState`, `settle`); and the steps before it, set back
fn hidden(doc: &Document, d: &Diagram, shown: Shown, all: bool) -> (HashSet<NodeId>, HashSet<NodeId>) {
    let (mut out, mut past) = (HashSet::new(), HashSet::new());
    if all {
        return (out, past);
    }
    let state = if shown.before { "before" } else { "after" };
    for n in doc.descendants().filter(|n| n.is_element()) {
        let step: u32 = n.attribute("data-step").and_then(|s| s.parse().ok()).unwrap_or(0);
        let later = d.steps > 0 && shown.at > 0 && step > shown.at;
        if d.steps > 0 && shown.at > 0 && step > 0 && step < shown.at {
            past.insert(n.id());
        }
        let off = n.attribute("data-state").is_some_and(|s| s != state);
        if later || off {
            out.insert(n.id());
        }
    }
    let gone = |n: Node| n.ancestors().any(|a| out.contains(&a.id()));
    let mut latest: HashMap<&str, Node> = HashMap::new();
    let mut gone_too = Vec::new();
    for n in doc
        .descendants()
        .filter(|n| n.attribute("data-key").is_some() && !gone(*n))
    {
        let key = n.attribute("data-key").unwrap_or_default();
        let step = |n: Node| {
            n.attribute("data-step")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0)
        };
        match latest.get(key) {
            Some(o) if step(*o) > step(n) => gone_too.push(n.id()),
            other => {
                if let Some(o) = other {
                    gone_too.push(o.id());
                }
                latest.insert(key, n);
            }
        }
    }
    out.extend(gone_too);
    (out, past)
}

/// a box's area in the drawing's units, as `getBBox` measures it
fn area(n: Node) -> f32 {
    let num = |k: &str| n.attribute(k).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0);
    match n.tag_name().name() {
        "rect" => num("width") * num("height"),
        "circle" => (2.0 * num("r")).powi(2),
        "ellipse" => 4.0 * num("rx") * num("ry"),
        _ => {
            let p: Vec<f32> = (n.attribute("points").unwrap_or_default())
                .split([' ', ','])
                .filter_map(|s| s.parse().ok())
                .collect();
            let (xs, ys): (Vec<f32>, Vec<f32>) = p.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0], c[1])).unzip();
            let span =
                |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
            if xs.is_empty() { 0.0 } else { span(&xs) * span(&ys) }
        }
    }
}

/// What a themed drawing needs beyond the drawing.
struct Look_<'a> {
    files: &'a [DiffFile],
    saved: Option<&'a SavedRefs>,
    open: &'a HashSet<String>,
    view: Option<[f32; 4]>,
}

/// What `walk` resolves a part's style by.
struct Ctx<'a> {
    hide: HashSet<NodeId>,
    past: HashSet<NodeId>,
    /// the boxes tinted by how their part's lines changed: (tone, a frame's outline only)
    tints: HashMap<NodeId, (Color, bool)>,
    open: &'a HashSet<String>,
}

/// The drawing as resvg draws it, each part's style resolved; its parts with refs `id="hit{n}"`, their refs
/// returned in that order.
fn themed(d: &Diagram, shown: Shown, all: bool, look: &Look_) -> Option<(String, Vec<String>)> {
    let doc = Document::parse(&d.svg).ok()?;
    let (hide, past) = hidden(&doc, d, shown, all);
    let th = t();
    let view = doc
        .root_element()
        .attribute("viewBox")
        .unwrap_or("0 0 640 240")
        .to_string();
    let vb: Vec<f32> = view.split([' ', ',']).filter_map(|s| s.parse().ok()).collect();
    let whole = vb.get(2).zip(vb.get(3)).map_or(0.0, |(w, h)| w * h);
    let mut tints: HashMap<NodeId, (Color, bool)> = HashMap::new();
    for part in doc.descendants().filter(|n| n.attribute("data-ref").is_some()) {
        let key = part.attribute("data-ref").unwrap_or_default();
        let Some((kind, both, ..)) =
            ref_change(look.files, key, look.saved.and_then(|s| s.get(key)).map(String::as_str))
        else {
            continue;
        };
        let tone = match (kind, both) {
            (_, true) => th.r#mod,
            (LineKind::Add, _) => th.add,
            (LineKind::Del, _) => th.del,
            (LineKind::Ctx, _) => continue,
        };
        let shape = |n: &Node| n.is_element() && SHAPE.contains(&n.tag_name().name());
        let b = if shape(&part) {
            Some(part)
        } else {
            part.children().find(shape)
        };
        if let Some(b) = b.filter(|b| !b.ancestors().any(|a| has_class(a, "accent"))) {
            tints.insert(b.id(), (tone, area(b) > FRAME * whole));
        }
    }
    let mut out = String::new();
    let mut hits = Vec::new();
    let cx = Ctx {
        hide,
        past,
        tints,
        open: look.open,
    };
    walk(doc.root_element(), th.muted, &cx, &mut out, &mut hits, true);
    if let Some([x, y, w, h]) = look.view {
        let at = out.find("viewBox=\"")? + 9;
        let end = at + out[at..].find('"')?;
        out.replace_range(at..end, &format!("{x} {y} {w} {h}"));
    }
    Some((out, hits))
}

fn walk(n: Node, inherited: Color, cx: &Ctx, out: &mut String, hits: &mut Vec<String>, root: bool) {
    if n.is_text() {
        let t = n.text().unwrap_or_default();
        out.push_str(&t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
        return;
    }
    if !n.is_element() || cx.hide.contains(&n.id()) {
        return;
    }
    let th = t();
    let tag = n.tag_name().name();
    // `title` and `desc` are the page's, not the drawing's
    if tag == "title" || tag == "desc" {
        return;
    }
    let class_tone = classes(n).find_map(|c| match c {
        "fg" => Some(th.fg),
        "muted" => Some(th.muted),
        "faint" => Some(th.faint),
        "accent" => Some(th.accent),
        _ => None,
    });
    let text_tone = match () {
        _ if has_class(n, "head") => Some(th.muted),
        _ if has_class(n, "note") => Some(th.faint),
        _ => class_tone.or(Some(th.fg)),
    };
    let tone = if tag == "text" {
        text_tone.unwrap_or(th.fg)
    } else {
        class_tone.unwrap_or(inherited)
    };
    let mut attrs: Vec<(String, String)> = Vec::new();
    for a in n.attributes() {
        let v = a.value();
        let v = if v == "currentColor" { hex(tone) } else { v.to_string() };
        attrs.push((a.name().to_string(), v));
    }
    let mut set = |k: &str, v: String| match attrs.iter_mut().find(|(n, _)| n == k) {
        Some(e) => e.1 = v,
        None => attrs.push((k.into(), v)),
    };
    let emphasised = n.ancestors().any(|a| has_class(a, "fg") || has_class(a, "accent"));
    let open_part = n
        .ancestors()
        .find_map(|a| a.attribute("data-ref"))
        .filter(|k| cx.open.contains(*k));
    if root {
        set("xmlns", "http://www.w3.org/2000/svg".into());
        set("fill", "none".into());
        set("stroke", hex(tone));
        set("stroke-width", "1".into());
        set("stroke-linecap", "round".into());
        set("stroke-linejoin", "round".into());
        set("font-family", SANS.into());
        set("font-size", "12".into());
    } else if SHAPE.contains(&tag) {
        let own_fill = n.attribute("fill").is_some();
        let tint = cx.tints.get(&n.id());
        let mut stroke = if emphasised { tone } else { mix(tone, 0.45, th.surface) };
        let mut fill = n
            .attribute("fill")
            .map(|f| if f == "currentColor" { hex(tone) } else { f.to_string() });
        if !own_fill {
            fill = Some(hex(mix(tone, 0.04, th.surface)));
        }
        if has_class(n, "wash") {
            fill = Some(hex(mix(tone, 0.10, th.surface)));
        }
        if has_class(n, "solid") {
            fill = Some(hex(tone));
        }
        if let Some((c, line)) = tint {
            if !emphasised {
                stroke = mix(*c, 0.7, th.line);
            }
            if !line {
                fill = Some(hex(mix(*c, 0.08, th.surface)));
            }
        }
        if open_part.is_some() {
            stroke = th.accent;
            fill = Some(hex(mix(th.accent, 0.08, th.surface)));
        }
        set("stroke", hex(stroke));
        if let Some(f) = fill {
            set("fill", f);
        }
        if tag == "rect" && n.attribute("rx").is_none() {
            set("rx", "4".into());
        }
    } else if tag == "text" || tag == "tspan" {
        set("fill", hex(tone));
        set("stroke", "none".into());
        if has_class(n, "head") {
            set("font-size", "13".into());
            set("font-weight", "600".into());
        } else if has_class(n, "note") {
            set("font-size", "10.5".into());
        }
    } else if tag != "g" && tag != "svg" && tag != "defs" && tag != "marker" && tag != "use" {
        // a line or path: the root's `stroke: currentColor`, its own tone, unless it says none
        if !n.attribute("stroke").is_some_and(|s| s == "none" || s == "transparent") {
            set("stroke", hex(tone));
        }
        if has_class(n, "solid") {
            set("fill", hex(tone));
        } else if has_class(n, "wash") {
            set("fill", hex(mix(tone, 0.10, th.surface)));
        }
        if n.ancestors().any(|a| a.tag_name().name() == "marker") {
            set("fill", "none".into());
            set("stroke", "context-stroke".into());
            set("stroke-width", "1.25".into());
        }
    } else if tag == "g" && class_tone.is_some() {
        set("stroke", hex(tone));
    }
    if has_class(n, "mono") || (tag == "text" && n.ancestors().skip(1).any(|a| has_class(a, "mono"))) {
        set("font-family", MONO.into());
        set("font-size", "11".into());
    }
    if has_class(n, "bold") {
        set("font-weight", "600".into());
    }
    if has_class(n, "dashed") {
        set("stroke-dasharray", "3 3".into());
    }
    if cx.past.contains(&n.id()) {
        set("opacity", "0.45".into());
    }
    if let Some(key) = n.attribute("data-ref") {
        set("id", format!("hit{}", hits.len()));
        hits.push(key.to_string());
    }
    attrs.retain(|(k, _)| !k.starts_with("data-") && k != "class" && k != "role" && k != "tabindex");
    out.push('<');
    out.push_str(tag);
    for (k, v) in &attrs {
        out.push_str(&format!(
            " {k}=\"{}\"",
            v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
        ));
    }
    out.push('>');
    for c in n.children() {
        walk(c, tone, cx, out, hits, false);
    }
    out.push_str(&format!("</{tag}>"));
}

/// A drawing drawn: its pixels, its (cropped) viewBox's size, and where its parts with refs are, as
/// fractions of it.
pub struct Drawn {
    pub pixels: Pixels,
    pub w: f32,
    pub h: f32,
    pub hits: Vec<(String, [f32; 4])>,
}

static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_system_fonts();
    db.set_sans_serif_family("Helvetica Neue");
    db.set_monospace_family("Menlo");
    Arc::new(db)
});

fn tree(svg: &str) -> Option<usvg::Tree> {
    let opt = usvg::Options {
        fontdb: FONTS.clone(),
        font_family: "Helvetica Neue".into(),
        ..Default::default()
    };
    usvg::Tree::from_str(svg, &opt).ok()
}

/// The viewBox cut down to what's drawn in it and its margin, every step and state counted (`crop`).
fn crop(d: &Diagram, look: &Look_) -> Option<[f32; 4]> {
    let (svg, _) = themed(d, Shown::default(), true, look)?;
    let doc = Document::parse(&svg).ok()?;
    let vb: Vec<f32> = (doc.root_element().attribute("viewBox")?)
        .split([' ', ','])
        .filter_map(|s| s.parse().ok())
        .collect();
    let [x, y, w, h] = <[f32; 4]>::try_from(vb).ok()?;
    let drawn = tree(&svg)?.root().abs_bounding_box();
    if w <= 0.0 || drawn.width() <= 0.0 {
        return Some([x, y, w, h]);
    }
    // the tree's units are the viewBox's moved to 0, 0
    let (dx, dy) = (drawn.x() + x, drawn.y() + y);
    let left = x.max(dx - MARGIN);
    let top = y.max(dy - MARGIN);
    let right = (x + w).min(dx + drawn.width() + MARGIN);
    let bottom = (y + h).min(dy + drawn.height() + MARGIN);
    Some([left, top, right - left, bottom - top])
}

fn draw(d: &Diagram, shown: Shown, look: &Look_) -> Option<Drawn> {
    let view = crop(d, look);
    let look = Look_ { view, ..*look };
    let (svg, keys) = themed(d, shown, false, &look)?;
    let tree = tree(&svg)?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let (pw, ph) = (
        (w * SCALE).ceil().min(4096.0) as u32,
        (h * SCALE).ceil().min(4096.0) as u32,
    );
    let mut map = tiny_skia::Pixmap::new(pw.max(1), ph.max(1))?;
    let k = pw as f32 / w;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut map.as_mut());
    let rgba: Vec<u8> = map
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    let pixels = Pixels::new();
    pixels.set(map.width(), map.height(), rgba);
    let hits = (keys.into_iter().enumerate())
        .filter_map(|(i, key)| {
            let b = tree.node_by_id(&format!("hit{i}"))?.abs_bounding_box();
            Some((key, [b.x() / w, b.y() / h, b.width() / w, b.height() / h]))
        })
        .collect();
    Some(Drawn { pixels, w, h, hits })
}

thread_local! {
    /// drawings drawn, by what they were drawn from
    static DRAWN: RefCell<HashMap<u64, Rc<Drawn>>> = RefCell::default();
    /// where each drawing is laid out (w, h) and where the pointer last was on it (x, y), by its key
    static POINTER: RefCell<HashMap<String, [f32; 4]>> = RefCell::default();
    /// a drawing's dialog, built where the drawing is, for the window root to mount
    static DIALOGS: RefCell<Vec<El>> = const { RefCell::new(Vec::new()) };
}

/// Mounts `dialog` at the window root (a modal inside the chat would keep the chat's clip).
pub fn put_dialog(dialog: impl IntoIterator<Item = El>) {
    DIALOGS.with_borrow_mut(|d| d.extend(dialog));
}

/// The dialogs put this view run, for the window root's last children (before the popovers).
pub fn take_dialogs() -> Vec<El> {
    DIALOGS.take()
}

/// `d` drawn at `shown` in the theme now, from the cache when it's been drawn so.
pub fn drawn(
    d: &Diagram,
    shown: Shown,
    files: &[DiffFile],
    saved: Option<&SavedRefs>,
    open: &HashSet<String>,
) -> Option<Rc<Drawn>> {
    let look = Look_ {
        files,
        saved,
        open,
        view: None,
    };
    let mut h = DefaultHasher::new();
    (&d.svg, shown, &t().id, t().dark).hash(&mut h);
    // what changes its look: the open refs and the tints it has
    let mut refs: Vec<(&str, bool, Option<(LineKind, bool, u32, u32)>)> = Vec::new();
    if let Ok(doc) = Document::parse(&d.svg) {
        for k in doc.descendants().filter_map(|n| n.attribute("data-ref")) {
            refs.push((
                k,
                open.contains(k),
                ref_change(files, k, saved.and_then(|s| s.get(k)).map(String::as_str)),
            ));
        }
        format!("{refs:?}").hash(&mut h);
    }
    let key = h.finish();
    if let Some(hit) = DRAWN.with_borrow(|m| m.get(&key).cloned()) {
        return Some(hit);
    }
    let out = Rc::new(draw(d, shown, &look)?);
    DRAWN.with_borrow_mut(|m| {
        // ponytail: forgets every drawing past 48, the next view draws what it shows again
        if m.len() >= 48 {
            m.clear();
        }
        m.insert(key, out.clone());
    });
    Some(out)
}

/// What a drawing's frame does when its controls or parts are pressed.
pub struct DiagramProps {
    pub key: String,
    pub diagram: Diagram,
    pub shown: Shown,
    pub drawn: Rc<Drawn>,
    /// in its dialog, as big as it gets
    pub big: bool,
    pub on_show: Rc<dyn Fn(&mut AppState, Shown)>,
    pub on_ref: Rc<dyn Fn(&mut AppState, &mut Tx, &str)>,
    pub on_expand: Option<Rc<dyn Fn(&mut AppState)>>,
}

const GHOST: Look = Look {
    variant: Variant::Ghost,
    size: Size::Xs,
    icon: true,
    pressed: false,
};

/// The drawing in its frame: enlarge, the picture, and its caption, before and after, and steps.
pub fn diagram_frame(p: DiagramProps) -> El {
    let th = t();
    let k = |s: &str| format!("{}/{s}", p.key);
    let Drawn { w, h, .. } = *p.drawn;
    let max = if p.big { w * 2.5 } else { w * 1.5 };
    let (hits, key, on_ref) = (p.drawn.hits.clone(), p.key.clone(), p.on_ref.clone());
    let (k1, k2) = (p.key.clone(), p.key.clone());
    let picture = el()
        .key(k("picture"))
        .w_full()
        .max_w(max)
        .aspect_ratio(w / h.max(1.0))
        .role("img")
        .pixels(&p.drawn.pixels)
        .on_layout_tx(move |_: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            POINTER.with_borrow_mut(|m| {
                let e = m.entry(k1.clone()).or_default();
                (e[2], e[3]) = (r[2], r[3]);
            });
            tx.live_only();
        })
        .on_pointer_move_any(move |e, tx| {
            POINTER.with_borrow_mut(|m| {
                let p = m.entry(k2.clone()).or_default();
                (p[0], p[1]) = (e.x, e.y);
            });
            tx.live_only();
        })
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            let [x, y, w, h] = POINTER.with_borrow(|m| m.get(&key).copied().unwrap_or_default());
            let (fx, fy) = (x / w.max(1.0), y / h.max(1.0));
            // the smallest part under the pointer
            let hit = (hits.iter())
                .filter(|(_, b)| fx >= b[0] && fx <= b[0] + b[2] && fy >= b[1] && fy <= b[1] + b[3])
                .min_by(|a, b| (a.1[2] * a.1[3]).total_cmp(&(b.1[2] * b.1[3])));
            if let Some((r, _)) = hit {
                on_ref(s, tx, r);
            }
        });
    let mut frame = col()
        .key(p.key.clone())
        .w_full()
        .my(8.0)
        .padding(12.0)
        .radius(8.0)
        .border(1.0, th.line)
        .fill(th.surface)
        .items_center()
        .child(picture);
    if let Some(expand) = p.on_expand.clone() {
        frame = frame.child(
            button(GHOST)
                .key(k("expand"))
                .label("Enlarge")
                .pin(None, Some(6.0), Some(6.0), None)
                .child(GHOST.icon(Icon::Expand, 14.0))
                .on_press(move |s: &mut AppState| expand(s)),
        );
    }
    let d = &p.diagram;
    if d.steps == 0 && !d.states {
        return frame;
    }
    let mut controls = row().mt(8.0).gap(16.0).items_center().justify_center().flex_wrap();
    if d.steps > 0 {
        // what the step shown is, as the drawing's <desc> for it says
        let caption = caption(&d.svg, p.shown.at);
        frame = frame.child(text(caption).font(ty::UI).color(th.muted).mt(8.0).min_h(16.0));
    }
    if d.states {
        let mut toggle = row().gap(4.0).label("Show the code");
        for (name, before) in [("Before", true), ("After", false)] {
            let on = p.shown.before == before;
            let (show, shown) = (p.on_show.clone(), p.shown);
            toggle = toggle.child(
                button(Look {
                    pressed: on,
                    icon: false,
                    ..GHOST
                })
                .key(k(name))
                .child(text(name).font(ty::UI).color(if on { th.fg } else { th.muted }))
                .on_press(move |s: &mut AppState| show(s, Shown { before, ..shown })),
            );
        }
        controls = controls.child(toggle);
    }
    if d.steps > 0 {
        let at = p.shown.at;
        let go = |to: u32| {
            let (show, shown) = (p.on_show.clone(), p.shown);
            move |s: &mut AppState| show(s, Shown { at: to, ..shown })
        };
        let mut stepper = row().gap(4.0).items_center();
        let prev = button(GHOST)
            .key(k("prev"))
            .label("Previous step")
            .child(GHOST.icon(Icon::ChevronLeft, 14.0));
        stepper = stepper.child(if at > d.first {
            prev.on_press(go(at - 1))
        } else {
            prev.opacity(0.4)
        });
        if d.steps <= MAX_DOTS {
            for n in d.first..=d.steps {
                let tone = match n.cmp(&at) {
                    std::cmp::Ordering::Equal => th.fg,
                    std::cmp::Ordering::Less => th.muted,
                    std::cmp::Ordering::Greater => th.faint,
                };
                let dot = if n == 0 {
                    el().size(7.0, 7.0).radius(4.0).border(1.5, tone)
                } else {
                    el().size(6.0, 6.0).radius(3.0).fill(tone)
                };
                let label = if n == 0 {
                    "Overview".to_string()
                } else {
                    format!("Step {n}")
                };
                stepper = stepper.child(
                    row()
                        .key(k(&format!("dot{n}")))
                        .role("button")
                        .label(label)
                        .size(20.0, 24.0)
                        .items_center()
                        .justify_center()
                        .child(dot)
                        .on_press(go(n)),
                );
            }
        } else {
            let at_text = if at == 0 {
                "Overview".to_string()
            } else {
                format!("{at} / {}", d.steps)
            };
            stepper = stepper.child(text(at_text).font(ty::UI.mono()).color(th.muted));
        }
        let next = button(GHOST)
            .key(k("next"))
            .label("Next step")
            .child(GHOST.icon(Icon::ChevronRight, 14.0));
        stepper = stepper.child(if at < d.steps {
            next.on_press(go(at + 1))
        } else {
            next.opacity(0.4)
        });
        controls = controls.child(stepper);
    }
    frame.child(controls)
}

/// what step `at` is, as the drawing's `<desc data-step>` says; the overview's own
pub fn caption(svg: &str, at: u32) -> String {
    let found = Document::parse(svg).ok().and_then(|doc| {
        let n = doc.descendants().find(|n| {
            n.tag_name().name() == "desc" && n.attribute("data-step").and_then(|s| s.parse::<u32>().ok()) == Some(at)
        })?;
        Some(
            n.descendants()
                .filter(|c| c.is_text())
                .filter_map(|c| c.text())
                .collect::<String>()
                .trim()
                .to_string(),
        )
    });
    match found.filter(|s| !s.is_empty()) {
        Some(s) => s,
        None if at == 0 => "Overview".into(),
        None => String::new(),
    }
}

/// While the answer streams, its drawing is a placeholder.
pub fn placeholder() -> El {
    let th = t();
    row()
        .w_full()
        .h(96.0)
        .my(8.0)
        .radius(8.0)
        .border(1.0, th.line)
        .fill(th.surface)
        .items_center()
        .justify_center()
        .child(text("Drawing…").font(ty::UI).color(th.faint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::chat::diagram::render_diagram;

    const SVG: &str = r#"<svg viewBox="0 0 640 200" data-overview="">
  <desc data-step="1">one</desc>
  <g data-step="1" data-ref="src/a.ts:1"><rect x="40" y="40" width="80" height="32"/><text x="80" y="60">first</text></g>
  <g data-step="2" class="accent"><rect x="160" y="40" width="80" height="32"/></g>
  <rect x="40" y="120" width="80" height="32" data-state="before" class="dashed"/>
</svg>"#;

    fn look<'a>(open: &'a HashSet<String>) -> Look_<'a> {
        Look_ {
            files: &[],
            saved: None,
            open,
            view: None,
        }
    }

    #[test]
    fn a_step_hides_what_comes_after_it_and_sets_back_what_came_before() {
        let d = render_diagram(SVG).unwrap();
        let open = HashSet::new();
        let at = |at: u32| themed(&d, Shown { at, before: false }, false, &look(&open)).unwrap().0;
        let one = at(1);
        assert!(one.contains(">first</text>") && !one.contains("x=\"160\""));
        let two = at(2);
        assert!(two.contains("x=\"160\"") && two.contains("opacity=\"0.45\""));
        // the overview: all of it, nothing set back; the before hidden after the change
        let all = at(0);
        assert!(all.contains("x=\"160\"") && !all.contains("opacity") && !all.contains("y=\"120\""));
        assert!(
            themed(&d, Shown { at: 0, before: true }, false, &look(&open))
                .unwrap()
                .0
                .contains("y=\"120\"")
        );
        // resolved for resvg: no classes or data left, the accent's box in the accent, the root in the SVG namespace
        assert!(!all.contains("class=") && !all.contains("data-"));
        assert!(all.starts_with("<svg") && all.contains("xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(all.contains(&format!("stroke=\"{}\"", hex(t().accent))));
        assert_eq!(caption(&d.svg, 1), "one");
        assert_eq!(caption(&d.svg, 0), "Overview");
    }

    #[test]
    fn drawn_cut_to_what_it_draws_and_where_its_parts_with_refs_are() {
        let d = render_diagram(SVG).unwrap();
        let drawn = drawn(&d, Shown { at: 1, before: false }, &[], None, &HashSet::new()).unwrap();
        // 40..240 wide and 40..152 high drawn, with 24 round it
        assert_eq!((drawn.w, drawn.h), (248.0, 160.0));
        assert_eq!(drawn.pixels.size(), ((248.0 * SCALE) as u32, (160.0 * SCALE) as u32));
        assert_eq!(drawn.hits.len(), 1);
        let (key, [x, y, ..]) = &drawn.hits[0];
        assert_eq!(key, "src/a.ts:1");
        assert!(
            (x * 248.0 - 24.0).abs() < 1.0 && (y * 160.0 - 24.0).abs() < 1.0,
            "{x} {y}"
        );
    }
}
