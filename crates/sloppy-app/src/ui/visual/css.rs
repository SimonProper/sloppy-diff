//! owner: D2-WP1 — 20 §6.1–6.6: CSS value subset
//! Declaration lists with `cssText` semantics, a cascade with textual `var()`, and the §6.2 value evaluators
//! (colours incl. `color-mix(in oklab, …)`, lengths, box-shadow lists, font stacks), plus the §6.8 rules subset.

use rune::Color;
use rune::color::srgb_decode;

use super::theme::{Shadow, mix_oklab};

/// One declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub name: String,
    pub value: String,
}

/// Declarations as `CSSStyleDeclaration.cssText` holds them; only `--*` names are kept (G4).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeclList(pub Vec<Decl>);

impl DeclList {
    /// Split on `;` at paren depth 0; `name: value`, both trimmed; drops pieces with no `:`, an empty name or
    /// value, and non-custom names. A duplicate keeps its first position and takes the last value.
    pub fn parse(text: &str) -> DeclList {
        let mut out = DeclList::default();
        for piece in split_top(text, ';') {
            let Some((name, value)) = piece.split_once(':') else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            if name.is_empty() || value.is_empty() || !name.starts_with("--") {
                continue;
            }
            out.set(name, value);
        }
        out
    }

    /// `name: value;` joined by one space: `"--a: 1; --b: 2;"`.
    pub fn serialize(&self) -> String {
        self.0
            .iter()
            .map(|d| format!("{}: {};", d.name, d.value))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Replaces the value in place, or appends.
    pub fn set(&mut self, name: &str, value: &str) {
        match self.0.iter_mut().find(|d| d.name == name) {
            Some(d) => d.value = value.to_string(),
            None => self.0.push(Decl {
                name: name.to_string(),
                value: value.to_string(),
            }),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.0.retain(|d| d.name != name);
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|d| d.name == name).map(|d| d.value.as_str())
    }
}

/// An ordered stack of layers, later wins (20 §6.1). Every `var()` resolves against the final values.
#[derive(Debug, Clone, Default)]
pub struct Cascade(pub Vec<DeclList>);

impl Cascade {
    pub fn push(&mut self, layer: DeclList) {
        self.0.push(layer);
    }

    fn raw(&self, name: &str) -> Option<&str> {
        self.0.iter().rev().find_map(|l| l.get(name))
    }

    /// The winning value with every `var(--x[, fallback])` substituted, recursively: what
    /// `getComputedStyle().getPropertyValue()` gives for an unregistered custom property.
    /// A cycle, or a missing variable with no fallback, gives `None`.
    pub fn computed_text(&self, name: &str) -> Option<String> {
        self.lookup(name, &mut Vec::new())
    }

    /// `text` with its `var()`s substituted against this cascade (a rule's property value, 20 §6.8).
    pub fn substitute(&self, text: &str) -> Option<String> {
        self.subst(text, &mut Vec::new())
    }

    fn lookup(&self, name: &str, seen: &mut Vec<String>) -> Option<String> {
        if seen.iter().any(|s| s == name) {
            return None;
        }
        let raw = self.raw(name)?;
        seen.push(name.to_string());
        let out = self.subst(raw, seen);
        seen.pop();
        out
    }

    fn subst(&self, text: &str, seen: &mut Vec<String>) -> Option<String> {
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find("var(") {
            out.push_str(&rest[..i]);
            let inner_start = i + 4;
            let close = inner_start + matching_paren(&rest[inner_start..])?;
            let inner = &rest[inner_start..close];
            let (name, fallback) = match inner.split_once(',') {
                None => (inner.trim(), None),
                Some((n, f)) => (n.trim(), Some(f.trim())),
            };
            let value = match self.lookup(name, seen) {
                Some(v) => v,
                None => self.subst(fallback?, seen)?,
            };
            out.push_str(&value);
            rest = &rest[close + 1..];
        }
        out.push_str(rest);
        Some(out.trim().to_string())
    }
}

/// Byte offset of the `)` closing an already-opened paren in `s`.
fn matching_paren(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Split on `sep` at paren depth 0.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c == sep && depth <= 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// Split on whitespace at paren depth 0.
fn words(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, None);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c.is_whitespace() && depth <= 0 => {
                if let Some(st) = start.take() {
                    out.push(&s[st..i]);
                }
                continue;
            }
            _ => {}
        }
        start.get_or_insert(i);
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

/// A CSS colour (20 §6.2): csscolorparser's syntaxes plus `color-mix(in oklab, A [p%], B [q%])`.
pub fn color(text: &str) -> Option<Color> {
    let text = text.trim();
    if let Some(inner) = text.strip_prefix("color-mix(").and_then(|s| s.strip_suffix(')')) {
        return color_mix(inner);
    }
    let c = csscolorparser::parse(text).ok()?;
    Some(Color {
        r: srgb_decode(c.r),
        g: srgb_decode(c.g),
        b: srgb_decode(c.b),
        a: c.a,
    })
}

fn color_mix(inner: &str) -> Option<Color> {
    let parts = split_top(inner, ',');
    let [space, a, b] = parts.as_slice() else { return None };
    if words(space) != ["in", "oklab"] {
        return None;
    }
    let side = |s: &str| -> Option<(Color, Option<f32>)> {
        let w = words(s);
        let pct = |t: &str| t.strip_suffix('%').and_then(|n| n.parse::<f32>().ok());
        match w.as_slice() {
            [c] => Some((color(c)?, None)),
            [x, y] => match pct(y) {
                Some(p) => Some((color(x)?, Some(p))),
                None => Some((color(y)?, Some(pct(x)?))),
            },
            _ => None,
        }
    };
    let ((ca, pa), (cb, pb)) = (side(a)?, side(b)?);
    let (pa, pb) = match (pa, pb) {
        (None, None) => (50.0, 50.0),
        (Some(p), None) => (p, 100.0 - p),
        (None, Some(q)) => (100.0 - q, q),
        (Some(p), Some(q)) => (p, q),
    };
    let sum = pa + pb;
    if !(0.0..=100.0).contains(&pa) || !(0.0..=100.0).contains(&pb) || sum <= 0.0 {
        return None;
    }
    let mixed = mix_oklab(ca, pa * 100.0 / sum, cb);
    // CSS: a sum under 100% scales the alpha; over 100% only normalises.
    Some(mixed.alpha(mixed.a * (sum / 100.0).min(1.0)))
}

/// `Npx`, `Nrem` (×16) or a bare `0`.
pub fn length_px(text: &str) -> Option<f32> {
    let t = text.trim();
    if t == "0" {
        return Some(0.0);
    }
    let num = |s: &str| s.parse::<f32>().ok().filter(|n| n.is_finite());
    if let Some(n) = t.strip_suffix("rem") {
        return num(n).map(|n| n * 16.0);
    }
    num(t.strip_suffix("px")?)
}

/// A box-shadow list (20 §6.2). `none` and transparent items (`0 0 #0000`) give nothing.
pub fn shadows(text: &str) -> Option<Vec<Shadow>> {
    let text = text.trim();
    if text == "none" {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for item in split_top(text, ',') {
        let (mut inset, mut lens, mut col, mut fill) = (false, Vec::new(), None, false);
        for w in words(item) {
            if w == "inset" {
                inset = true;
            } else if let Some(n) = w.strip_suffix("vmax").and_then(|n| n.parse::<f32>().ok()) {
                // only as the spread: an inset one this wide paints the whole box
                fill = lens.len() == 3 && n >= 100.0;
                lens.push(0.0);
            } else if let Some(n) = length_px(w) {
                lens.push(n);
            } else if col.is_none() {
                col = Some(color(w)?);
            } else {
                return None;
            }
        }
        if !(2..=4).contains(&lens.len()) {
            return None;
        }
        let color = col?;
        if color.a == 0.0 {
            continue;
        }
        let at = |i: usize| lens.get(i).copied().unwrap_or(0.0);
        out.push(Shadow {
            inset,
            x: at(0),
            y: at(1),
            blur: at(2),
            spread: at(3),
            color,
            fill: fill && inset,
        });
    }
    Some(out)
}

/// Families split on depth-0 commas, trimmed and unquoted.
pub fn font_stack(text: &str) -> Option<Vec<String>> {
    let out: Vec<String> = split_top(text, ',')
        .into_iter()
        .map(|f| {
            let f = f.trim();
            let unq = f.strip_prefix('\'').and_then(|s| s.strip_suffix('\''));
            unq.or_else(|| f.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
                .unwrap_or(f)
                .to_string()
        })
        .collect();
    out.iter().all(|f| !f.is_empty()).then_some(out)
}

/// What a rule in the §6.8 subset styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleTarget {
    /// `::-webkit-scrollbar`
    Scrollbar,
    /// `::-webkit-scrollbar-thumb`
    Thumb,
    /// `::-webkit-scrollbar-thumb:hover`
    ThumbHover,
    /// `::-webkit-scrollbar-corner`
    Corner,
    /// `::selection`
    Selection,
}

/// One recognised declaration of a rules text, in source order (20 §6.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDecl {
    /// `:root.<id>` prefix: applies only when the theme's `from` is `<id>`
    pub class: Option<String>,
    /// `html::-webkit-scrollbar*`: only the page's own scrollbar
    pub page_only: bool,
    pub target: RuleTarget,
    pub property: String,
    pub value: String,
}

/// The §6.8 subset: comments removed, `@layer x;` and `@supports {}` ignored, `@layer x { }` unwrapped,
/// then `selector { decls }` blocks for the recognised targets. Everything else is ignored.
pub fn parse_rules(css: &str) -> Vec<RuleDecl> {
    let mut text = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        text.push_str(&rest[..i]);
        rest = rest[i + 2..].find("*/").map_or("", |j| &rest[i + 2 + j + 2..]);
    }
    text.push_str(rest);
    let mut out = Vec::new();
    blocks(&text, &mut out);
    out
}

fn blocks(mut s: &str, out: &mut Vec<RuleDecl>) {
    loop {
        let (open, semi) = (s.find('{'), s.find(';'));
        let Some(open) = open else { return };
        // a statement before the next block (`@layer a, b;`, stray junk)
        if let Some(semi) = semi.filter(|&x| x < open) {
            s = &s[semi + 1..];
            continue;
        }
        let head = s[..open].trim();
        let Some(len) = matching_brace(&s[open + 1..]) else {
            return;
        };
        let body = &s[open + 1..open + 1 + len];
        s = &s[open + 1 + len + 1..];
        if head.starts_with("@layer") {
            blocks(body, out);
        } else if head.starts_with('@') {
            // @supports, @media, …: ignored
        } else {
            for sel in head.split(',') {
                if let Some((class, page_only, target)) = selector(sel.trim()) {
                    for d in split_top(body, ';') {
                        let Some((p, v)) = d.split_once(':') else { continue };
                        let (p, v) = (p.trim(), v.trim());
                        if !p.is_empty() && !v.is_empty() {
                            out.push(RuleDecl {
                                class: class.clone(),
                                page_only,
                                target,
                                property: p.to_ascii_lowercase(),
                                value: v.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
}

fn matching_brace(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return Some(i),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn selector(sel: &str) -> Option<(Option<String>, bool, RuleTarget)> {
    let (mut class, mut page_only, mut rest) = (None, false, sel);
    if let Some(r) = rest.strip_prefix(":root.") {
        let end = r
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(r.len());
        class = Some(r[..end].to_string());
        rest = &r[end..];
    } else if let Some(r) = rest.strip_prefix(":where(html)").or_else(|| rest.strip_prefix("html")) {
        page_only = true;
        rest = r;
    } else {
        for p in [":where(*)", ":root", "*"] {
            if let Some(r) = rest.strip_prefix(p) {
                rest = r;
                break;
            }
        }
    }
    let target = match rest.trim() {
        "::-webkit-scrollbar" => RuleTarget::Scrollbar,
        "::-webkit-scrollbar-thumb" => RuleTarget::Thumb,
        "::-webkit-scrollbar-thumb:hover" => RuleTarget::ThumbHover,
        "::-webkit-scrollbar-corner" => RuleTarget::Corner,
        "::selection" => RuleTarget::Selection,
        _ => return None,
    };
    // the page-only prefix is `html::-webkit-scrollbar*`; `html ::selection` styles every selection
    Some((class, page_only && target != RuleTarget::Selection, target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::color::hex;

    #[test]
    fn decl_list_goldens() {
        assert_eq!(DeclList::parse("--a: 1; --b:2;--a: 3").serialize(), "--a: 3; --b: 2;");
        assert_eq!(
            DeclList::parse("color: red; --x: ; junk; --y: v").serialize(),
            "--y: v;"
        );
        let mut l = DeclList::parse("--a: color-mix(in oklab, red 5%, var(--x, 1;2))");
        assert_eq!(l.get("--a"), Some("color-mix(in oklab, red 5%, var(--x, 1;2))"));
        l.set("--b", "2");
        l.remove("--a");
        assert_eq!(l.serialize(), "--b: 2;");
    }

    #[test]
    fn computed_text_substitutes_and_detects_cycles() {
        let mut c = Cascade::default();
        c.push(DeclList::parse(
            "--a: 1px; --b: var(--a) var(--zz, var(--a)); --c: var(--d); --d: var(--c)",
        ));
        assert_eq!(c.computed_text("--b").as_deref(), Some("1px 1px"));
        assert_eq!(c.computed_text("--c"), None);
        assert_eq!(c.computed_text("--nope"), None);
        c.push(DeclList::parse("--a: 2px"));
        assert_eq!(c.computed_text("--b").as_deref(), Some("2px 2px"));
    }

    #[test]
    fn values() {
        assert_eq!(color("rgb(0 0 0 / 0.25)"), Some(Color::BLACK.alpha(0.25)));
        assert_eq!(color("#aaaaaa"), hex("#aaaaaa"));
        let ink = color("color-mix(in oklab, #0a0a0a 45%, transparent)").unwrap();
        assert_eq!((ink.hex(), (ink.a * 100.0).round()), ("#0a0a0a73".into(), 45.0));
        let tint = color("color-mix(in oklab, #1a7f37 5%, #ffffff)").unwrap();
        assert_eq!(&tint.hex()[..7], "#f4f9f5");
        assert_eq!(color("color-mix(in oklab, #000 30%, #fff 30%)").unwrap().a, 0.6);
        assert_eq!(length_px("0.625rem"), Some(10.0));
        assert_eq!(length_px("-12px"), Some(-12.0));
        assert_eq!(length_px("0"), Some(0.0));
        assert_eq!(length_px("1em"), None);
        assert_eq!(shadows("0 0 #0000"), Some(vec![]));
        let s = shadows("inset 0 1px 0 #ffffff, inset 0 0 0 100vmax #aaaaaa").unwrap();
        assert_eq!(
            (s.len(), s[0].inset, s[0].y, s[0].fill, s[1].fill),
            (2, true, 1.0, false, true)
        );
        let f = shadows("0 8px 30px -12px rgb(0 0 0 / 0.25)").unwrap();
        assert_eq!((f[0].blur, f[0].spread, f[0].color.a), (30.0, -12.0, 0.25));
        assert_eq!(shadows("1px nonsense"), None);
        assert_eq!(
            font_stack("'DM Sans', ui-sans-serif, \"Segoe UI\"").unwrap(),
            ["DM Sans", "ui-sans-serif", "Segoe UI"]
        );
    }

    #[test]
    fn rules_subset_parser() {
        let r = parse_rules(include_str!("../../../assets/themes/nextstep.custom.css"));
        assert_eq!(r.len(), 6);
        assert!(r.iter().all(|d| d.class.as_deref() == Some("nextstep") && !d.page_only));
        assert_eq!(
            (r[0].target, r[0].property.as_str(), r[0].value.as_str()),
            (RuleTarget::Scrollbar, "width", "13px")
        );
        assert_eq!(
            r[4].value,
            "inset 1px 1px 0 var(--surface),\n\t\t\tinset -1px -1px 0 var(--fg)"
        );
        let r = parse_rules("html::-webkit-scrollbar { width: 3px } .foo { color: red } ::selection { color: red }");
        assert_eq!(r.len(), 2);
        assert!(r[0].page_only && !r[1].page_only);
    }
}
