//! owner: refs-svg — upstream 35eaee8 `src/lib/server/diagram.ts` (HEAD 1548510)
//! An agent's ```` ```svg ```` fence kept to what the app draws: shapes and text through an allowlist, the
//! trust boundary for an answer's drawing (it's untrusted model output). `diagram_view` themes and draws it.

use resvg::usvg::roxmltree::{Document, Node};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// a drawing's source as written, past which it's shown as its code instead
const MAX_CHARS: usize = 64_000;

const SHAPES: [&str; 7] = ["path", "rect", "circle", "ellipse", "line", "polyline", "polygon"];
const TAGS: [&str; 9] = ["svg", "g", "defs", "marker", "use", "text", "tspan", "title", "desc"];
/// what a tag that isn't allowed takes with it, rather than leaving its text (sanitize-html's `nonTextTags`)
const NON_TEXT: [&str; 4] = ["script", "style", "textarea", "option"];

const GEOMETRY: [&str; 19] = [
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "dx",
    "dy",
    "width",
    "height",
    "d",
    "points",
    "transform",
    "pathLength",
];
const PAINT: [&str; 12] = [
    "fill",
    "stroke",
    "stroke-width",
    "stroke-dasharray",
    "stroke-linecap",
    "stroke-linejoin",
    "opacity",
    "fill-opacity",
    "stroke-opacity",
    "marker-start",
    "marker-mid",
    "marker-end",
];
const TEXT: [&str; 4] = ["text-anchor", "dominant-baseline", "font-weight", "font-size"];
/// what the app does with a part: open lines, light up together, show at a step, or before or after, move
/// as the same thing
const PARTS: [&str; 7] = [
    "class",
    "id",
    "data-ref",
    "data-group",
    "data-step",
    "data-state",
    "data-key",
];

/// The app styles a part by these, nothing else does: emphasis, the one thing to look at, fills, the type
/// scale, an arrowhead. How the diff changed a part's lines is the app's to colour, never the agent's.
pub const CLASSES: [&str; 12] = [
    "fg", "muted", "faint", "accent", "wash", "solid", "head", "note", "mono", "bold", "arrow", "dashed",
];

/// steps past which they're counted rather than drawn as dots
pub const MAX_DOTS: u32 = 9;

/// A drawing as the page can show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    /// the sanitised SVG, the app's arrowhead in its defs
    pub svg: String,
    /// `data-step`s, 0 for none
    pub steps: u32,
    /// it has a before and an after
    pub states: bool,
    /// it opens on the whole of it, every step shown (never for one step)
    pub overview: bool,
    /// the step it opens at: 0 the overview, else 1
    pub first: u32,
    /// its viewBox's, past which it's not scaled up any further than half as big again
    pub width: f32,
    /// what its ids are prefixed with
    pub prefix: String,
}

fn allowed(tag: &str, name: &str) -> bool {
    let own: &[&str] = match tag {
        "svg" => &["viewBox", "data-overview"],
        "use" => &["href"],
        "marker" => &["viewBox", "refX", "refY", "markerWidth", "markerHeight", "orient", "id"],
        _ => &[],
    };
    own.contains(&name)
        || GEOMETRY.contains(&name)
        || PAINT.contains(&name)
        || TEXT.contains(&name)
        || PARTS.contains(&name)
        || ["tabindex", "role", "data-name"].contains(&name)
}

// upstream's regexes, by hand (sloppy-app has no `regex`), `\w` as JS has it

/// `^[\w-]+$`
fn word_id(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
/// `^(?:none|currentColor|transparent)$`
fn paint(s: &str) -> bool {
    ["none", "currentColor", "transparent"].contains(&s)
}
/// `^url\(#([\w-]+)\)$`
fn local_url(s: &str) -> bool {
    s.strip_prefix("url(#")
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(word_id)
}
/// `/url\(/i`
fn has_url(s: &str) -> bool {
    s.to_ascii_lowercase().contains("url(")
}
/// `^[1-9]\d?$`
fn step_number(s: &str) -> bool {
    let b = s.as_bytes();
    matches!(b.first(), Some(b'1'..=b'9')) && b.len() <= 2 && b.iter().all(u8::is_ascii_digit)
}

struct Walk {
    prefix: String,
    steps: u32,
    states: bool,
    overview: bool,
    width: f32,
    out: String,
}

/// An agent's SVG as the page can show it inline: shapes and text, coloured by the app's tones, never a
/// script, a handler, a style of its own or anything loaded from elsewhere, an image or a font, a way to send
/// data out of a prompt injection. Its ids are its own, so they can't stand in for the page's. None when
/// there's no drawing left of it, shown as its code then.
// GAP(refs-svg-2): parsed as strict XML (roxmltree, no DTD) where upstream's htmlparser2 is lenient: a
// drawing that isn't well-formed shows as its code
pub fn render_diagram(source: &str) -> Option<Diagram> {
    let start = source.trim_start().strip_prefix("<svg");
    let starts = start
        .and_then(|r| r.chars().next())
        .is_some_and(|c| c == '>' || c.is_whitespace());
    if source.chars().count() > MAX_CHARS || !starts {
        return None;
    }
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    let prefix = format!("d{:08x}-", h.finish() as u32);
    let doc = Document::parse(source).ok()?;
    let mut w = Walk {
        prefix: prefix.clone(),
        steps: 0,
        states: false,
        overview: false,
        width: 640.0,
        out: String::new(),
    };
    for n in doc.root().children() {
        w.node(n);
    }
    let svg = std::mem::take(&mut w.out);
    let open = svg.strip_prefix("<svg").filter(|r| r.starts_with([' ', '>', '/']))?;
    let at = open.find('>')? + 4;
    // an arrowhead that takes its line's colour, as thin as its line
    let arrow = format!(
        r#"<defs><marker id="{prefix}arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><path d="M2 1.5 9 5 2 8.5"/></marker></defs>"#
    );
    let svg = format!("{}{arrow}{}", &svg[..=at], &svg[at + 1..]);
    // an overview only before a build-up of more than one step
    let overview = w.overview && w.steps >= 2;
    Some(Diagram {
        svg,
        steps: w.steps,
        states: w.states,
        overview,
        first: if overview { 0 } else { 1 },
        width: w.width,
        prefix,
    })
}

impl Walk {
    fn node(&mut self, n: Node) {
        if n.is_text() {
            self.out.push_str(&escape(n.text().unwrap_or_default(), false));
            return;
        }
        if !n.is_element() {
            return;
        }
        let name = n.tag_name().name();
        let svg_ns = n
            .tag_name()
            .namespace()
            .is_none_or(|ns| ns == "http://www.w3.org/2000/svg");
        let attrs = self.transform(name, n);
        let keep = svg_ns && (TAGS.contains(&name) || SHAPES.contains(&name));
        if !keep {
            if !NON_TEXT.contains(&name) {
                n.children().for_each(|c| self.node(c));
            }
            return;
        }
        self.out.push('<');
        self.out.push_str(name);
        for (k, v) in attrs.iter().filter(|(k, _)| allowed(name, k)) {
            let v = if k == "class" {
                let kept: Vec<&str> = (v.split_whitespace())
                    .filter(|c| CLASSES.contains(c) || ["diagram-later", "diagram-off"].contains(c))
                    .collect();
                if kept.is_empty() {
                    continue;
                }
                kept.join(" ")
            } else {
                v.clone()
            };
            self.out.push_str(&format!(" {k}=\"{}\"", escape(&v, true)));
        }
        if !n.has_children() && name != "svg" {
            self.out.push_str("/>");
            return;
        }
        self.out.push('>');
        n.children().for_each(|c| self.node(c));
        self.out.push_str(&format!("</{name}>"));
    }

    /// upstream's `transformTags['*']`: an element's attributes as the app keeps them, in their order
    fn transform(&mut self, tag: &str, n: Node) -> Vec<(String, String)> {
        let local = |p: &str, v: &str| v.replacen('#', &format!("#{p}"), 1);
        let mut out: Vec<(String, String)> = Vec::new();
        let set = |out: &mut Vec<(String, String)>, k: &str, v: String| match out.iter_mut().find(|(n, _)| n == k) {
            Some(e) => e.1 = v,
            None => out.push((k.into(), v)),
        };
        for a in n.attributes() {
            if a.namespace().is_some() {
                continue;
            }
            let (name, value) = (a.name(), a.value());
            let trimmed = value.trim();
            if has_url(value) {
                if local_url(trimmed) {
                    set(&mut out, name, local(&self.prefix, trimmed));
                }
            } else if name == "fill" || name == "stroke" {
                if paint(trimmed) {
                    set(&mut out, name, trimmed.into());
                }
            } else if name == "href" {
                if value.strip_prefix('#').is_some_and(word_id) {
                    set(&mut out, name, local(&self.prefix, value));
                }
            } else if name == "id" {
                if word_id(value) {
                    set(&mut out, name, format!("{}{value}", self.prefix));
                }
            } else if name == "data-step" {
                if step_number(value) {
                    set(&mut out, name, value.into());
                    self.steps = self.steps.max(value.parse().unwrap_or(0));
                }
            } else if name == "data-state" {
                if value == "before" || value == "after" {
                    set(&mut out, name, value.into());
                    self.states = true;
                }
            } else if name == "data-group" || name == "data-key" {
                if word_id(value) && value.len() <= 40 {
                    set(&mut out, name, value.into());
                }
            } else if name == "data-ref" {
                if let Some(r) = sloppy_chat::parse_ref(value) {
                    // a part that opens lines is a button to the keyboard too
                    set(&mut out, name, value.into());
                    set(&mut out, "tabindex", "0".into());
                    set(&mut out, "role", "button".into());
                    set(
                        &mut out,
                        "data-name",
                        r.path.rsplit('/').next().unwrap_or_default().into(),
                    );
                }
            } else if !["tabindex", "role", "data-name"].contains(&name) {
                set(&mut out, name, value.into());
            }
        }
        let get = |out: &[(String, String)], k: &str| out.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        // the root comes first: whether it opens on the whole of it, every step shown
        if tag == "svg" {
            self.overview = get(&out, "data-overview").is_some();
        }
        // a step's parts past the first hidden until it's reached, unless it opens on the whole of it, the
        // before's until it's asked for
        let step: u32 = get(&out, "data-step").and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut hidden = Vec::new();
        if !self.overview && step > 1 {
            hidden.push("diagram-later");
        }
        if get(&out, "data-state").as_deref() == Some("before") {
            hidden.push("diagram-off");
        }
        if !hidden.is_empty() {
            let class = get(&out, "class")
                .into_iter()
                .chain(hidden.into_iter().map(str::to_string));
            set(
                &mut out,
                "class",
                class.filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" "),
            );
        }
        // the app's arrowhead, in the colour of its line
        if get(&out, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "arrow")) {
            set(&mut out, "marker-end", format!("url(#{}arrow)", self.prefix));
        }
        // it fills the answer's width, as high as its viewBox has it
        if tag == "svg" {
            out.retain(|(k, _)| k != "width" && k != "height");
            set(&mut out, "role", "img".into());
            let w =
                get(&out, "viewBox").and_then(|v| v.split([' ', ',']).filter(|s| !s.is_empty()).nth(2)?.parse().ok());
            self.width = w.filter(|w: &f32| *w != 0.0 && w.is_finite()).unwrap_or(self.width);
        }
        out
    }
}

/// sanitize-html's escaping: `&`, `<`, `>`, and `"` in an attribute.
fn escape(s: &str, attr: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests;
