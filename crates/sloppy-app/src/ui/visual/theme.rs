//! owner: D2-WP1 — 20 §5.1, §6.1, §6.4–6.6, §6.8–6.9: Theme, resolve(), themes.json loader, TokenStyle

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rune::Color;
use rune::color::{srgb_decode, srgb_encode};
use serde::Deserialize;
use sloppy_core::types::highlight::TokenType;
use sloppy_core::types::theme::{Roles, ThemeDef};

use super::css::{self, Cascade, DeclList, RuleTarget};

/// html.desktop .title-bar padding-left (20 §6.9).
pub const TITLE_BAR_INSET_MAC: f32 = 92.0;

/// The resolved token set. Field names = CSS variable names in snake_case (20 §5.1).
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// the theme drawn (built-in id or custom-xxxxxxxx)
    pub id: String,
    /// built-in it draws as (its class): light|dark|<THEMES id>
    pub from: String,
    /// the .dark class; also color-scheme
    pub dark: bool,
    // base colours (layout.css :root)
    pub canvas: Color,
    pub surface: Color,
    pub subtle: Color,
    pub line: Color,
    pub fg: Color,
    pub muted: Color,
    pub faint: Color,
    /// var(--surface) unless set
    pub sidebar: Color,
    /// var(--surface) unless set: a raised button's face
    pub control: Color,
    /// var(--fg)
    pub accent: Color,
    pub add: Color,
    pub del: Color,
    pub r#mod: Color,
    pub r#move: Color,
    // diff tints (color-mix in oklab over --surface)
    pub add_bg: Color,
    pub add_gutter: Color,
    pub add_quiet: Color,
    pub add_number: Color,
    pub add_novel: Color,
    pub del_bg: Color,
    pub del_gutter: Color,
    pub del_quiet: Color,
    pub del_number: Color,
    pub del_novel: Color,
    // chat ink
    pub ink: Color,
    pub ink_soft: Color,
    pub ink_wash: Color,
    pub ink_mark: Color,
    pub ink_mark_seen: Color,
    // depth: lists of box-shadows, empty = flat
    pub float: Vec<Shadow>,
    pub raised: Vec<Shadow>,
    pub pressed: Vec<Shadow>,
    pub sunken: Vec<Shadow>,
    pub strip: Vec<Shadow>,
    pub card: Vec<Shadow>,
    // shape
    /// px (0.625rem = 10)
    pub radius: f32,
    pub font_sans: FontStack,
    pub font_mono: FontStack,
    /// --twp-<token> per TokenType, indexed by `TokenType as usize` (None = inherit), 20 §6.6
    pub syntax: [Option<Color>; TokenType::COUNT],
    /// every scroller
    pub scrollbar: ScrollbarStyle,
    /// the page's own (html::-webkit-scrollbar)
    pub page_scrollbar: ScrollbarStyle,
    /// ::selection background
    pub selection: Color,
    /// ::selection color, from rules only
    pub selection_fg: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub inset: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    /// inset spread ≥ 100vmax: paints the whole box
    pub fill: bool,
}

/// Family names, unquoted; generic names kept as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontStack(pub Vec<String>);

#[derive(Debug, Clone, PartialEq)]
pub struct ScrollbarStyle {
    pub width: f32,
    pub track: Option<Color>,
    pub corner: Option<Color>,
    pub thumb: Color,
    pub thumb_hover: Color,
    /// 3
    pub thumb_inset: f32,
    /// 999
    pub thumb_radius: f32,
    pub thumb_shadow: Vec<Shadow>,
}

/// Syntax colour + style. `color` None = inherit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TokenStyle {
    pub color: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

/// The Tailwind radius scale (20 §6.3).
#[derive(Debug, Clone, PartialEq)]
pub enum Radius {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
    Full,
    Px(f32),
    /// Tailwind bare `rounded` = 4 px, not theme-scaled
    Fixed4,
    /// max(0, base − minus)
    Calc {
        base: Box<Radius>,
        minus: f32,
    },
}

/// The six depth tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Depth {
    Float,
    Raised,
    Pressed,
    Sunken,
    Strip,
    Card,
}

impl Theme {
    pub fn token(&self, ty: TokenType) -> TokenStyle {
        TokenStyle {
            color: self.syntax[ty as usize],
            ..data().styles[ty as usize]
        }
    }

    /// px, 20 §6.3.
    pub fn radius(&self, r: Radius) -> f32 {
        let k = self.radius;
        match r {
            Radius::Xs => k * 0.25,
            Radius::Sm => k * 0.5,
            Radius::Md => k * 0.75,
            Radius::Lg => k,
            Radius::Xl => k * 1.5,
            Radius::Xxl => k * 2.0,
            Radius::Full => k * 999.0,
            Radius::Px(px) => px,
            Radius::Fixed4 => 4.0,
            Radius::Calc { base, minus } => (self.radius(*base) - minus).max(0.0),
        }
    }

    pub fn shadow(&self, s: Depth) -> &[Shadow] {
        match s {
            Depth::Float => &self.float,
            Depth::Raised => &self.raised,
            Depth::Pressed => &self.pressed,
            Depth::Sunken => &self.sunken,
            Depth::Strip => &self.strip,
            Depth::Card => &self.card,
        }
    }

    /// Sloppy Light, fully resolved (20 §6.5.2): `t()` before the first `begin_frame`.
    pub fn light() -> Theme {
        resolve("light", "light", None, None, None)
    }
}

/// One of the 16 built-ins, in `BUILT_INS` order (20 §6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltIn {
    pub id: &'static str,
    pub label: &'static str,
    pub dark: bool,
}

/// themes.json (20 §8), borrowed from the embedded text.
#[derive(Deserialize)]
struct Json<'a> {
    #[serde(borrow)]
    ui: Vec<&'a str>,
    #[serde(borrow)]
    tokens: Vec<(&'a str, &'a str)>,
    #[serde(borrow)]
    github: Github<'a>,
    #[serde(borrow)]
    themes: Vec<JsonDef<'a>>,
}

#[derive(Deserialize)]
struct Github<'a> {
    #[serde(borrow)]
    light: BTreeMap<&'a str, &'a str>,
    #[serde(borrow)]
    dark: BTreeMap<&'a str, &'a str>,
    #[serde(borrow)]
    styles: BTreeMap<&'a str, Vec<&'a str>>,
}

#[derive(Deserialize)]
struct JsonDef<'a> {
    id: &'a str,
    label: &'a str,
    dark: bool,
    about: &'a str,
    credit: Option<&'a str>,
    #[serde(borrow)]
    roles: BTreeMap<&'a str, &'a str>,
    #[serde(borrow)]
    shape: Vec<(&'a str, &'a str)>,
}

struct Data {
    ui: Vec<&'static str>,
    /// (token, role) in TOKENS order
    tokens: Vec<(&'static str, &'static str)>,
    defs: Vec<ThemeDef>,
    built_ins: Vec<BuiltIn>,
    copied: Vec<String>,
    styles: [TokenStyle; TokenType::COUNT],
    /// layers 1–5 (20 §6.1), [light, dark]
    base: [Cascade; 2],
}

/// layout.css `:root` (20 §6.4.1), verbatim.
const ROOT: &str = "--radius: 0.625rem;
--sans-stack: ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif;
--mono-stack: ui-monospace, 'SF Mono', 'JetBrains Mono', Menlo, Consolas, monospace;
--canvas: #fafafa; --surface: #ffffff; --subtle: #f4f4f4; --line: #e6e6e6;
--fg: #0a0a0a; --muted: #6e6e6e; --faint: #a6a6a6;
--sidebar: var(--surface);
--accent: var(--fg);
--add: #1a7f37; --del: #cf222e; --mod: #9a6700; --move: #8250df;
--add-bg: color-mix(in oklab, var(--add) 5%, var(--surface));
--add-gutter: color-mix(in oklab, var(--add) 16%, var(--surface));
--add-quiet: color-mix(in oklab, var(--add) 7%, var(--surface));
--add-number: color-mix(in oklab, var(--add) 80%, var(--fg));
--del-bg: color-mix(in oklab, var(--del) 5%, var(--surface));
--del-gutter: color-mix(in oklab, var(--del) 15%, var(--surface));
--del-quiet: color-mix(in oklab, var(--del) 7%, var(--surface));
--del-number: color-mix(in oklab, var(--del) 80%, var(--fg));
--add-novel: color-mix(in oklab, var(--add) 26%, var(--surface));
--del-novel: color-mix(in oklab, var(--del) 24%, var(--surface));
--ink: var(--fg);
--ink-soft: color-mix(in oklab, var(--fg) 45%, transparent);
--ink-wash: color-mix(in oklab, var(--fg) 6%, transparent);
--ink-mark: color-mix(in oklab, var(--fg) 62%, transparent);
--ink-mark-seen: color-mix(in oklab, var(--fg) 34%, transparent);
--float: 0 8px 30px -12px rgb(0 0 0 / 0.25);
--raised: 0 0 #0000;
--pressed: var(--raised);
--sunken: 0 0 #0000;
--strip: 0 0 #0000;
--card: 0 0 #0000;
--control: var(--surface)";

/// layout.css `:root.dark` (20 §6.4.2), verbatim.
const ROOT_DARK: &str = "--canvas: #080808; --surface: #0d0d0d; --subtle: #1a1a1a; --line: #1a1a1a;
--fg: #ececec; --muted: #8c8c8c; --faint: #555555;
--add: #3fb950; --del: #f85149; --mod: #d29922; --move: #ab7df8;
--add-bg: color-mix(in oklab, var(--add) 7%, var(--surface));
--add-gutter: color-mix(in oklab, var(--add) 20%, var(--surface));
--add-quiet: color-mix(in oklab, var(--add) 9%, var(--surface));
--del-bg: color-mix(in oklab, var(--del) 7%, var(--surface));
--del-gutter: color-mix(in oklab, var(--del) 19%, var(--surface));
--del-quiet: color-mix(in oklab, var(--del) 9%, var(--surface));
--add-novel: color-mix(in oklab, var(--add) 32%, var(--surface));
--del-novel: color-mix(in oklab, var(--del) 30%, var(--surface));
--float: 0 8px 30px -12px rgb(0 0 0 / 0.8)";

/// Tailwind `@layer theme` (20 §6.1 layer 1).
const TAILWIND: &str = "--spacing: 0.25rem; --font-sans: var(--sans-stack); --font-mono: var(--mono-stack)";

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let json: Json<'static> =
            serde_json::from_str(include_str!("../../../assets/themes/themes.json")).expect("themes.json parses");
        let github = |m: &BTreeMap<&str, &str>| {
            let mut l = DeclList::default();
            for (k, v) in m {
                let k = if *k == "background_color" { "background" } else { k };
                l.set(&format!("--twp-{k}"), v);
            }
            l
        };
        let base = |dark: bool| {
            let mut c = Cascade::default();
            c.push(DeclList::parse(TAILWIND));
            c.push(github(&json.github.light));
            if dark {
                c.push(github(&json.github.dark));
            }
            c.push(DeclList::parse(ROOT));
            if dark {
                c.push(DeclList::parse(ROOT_DARK));
            }
            c
        };
        let mut styles = [TokenStyle::default(); TokenType::COUNT];
        for (token, flags) in &json.github.styles {
            let Some(ty) = TokenType::from_name(token) else {
                continue;
            };
            let s = &mut styles[ty as usize];
            for f in flags {
                match *f {
                    "bold" => s.bold = true,
                    "italic" => s.italic = true,
                    "underline" => s.underline = true,
                    "strikethrough" => s.strike = true,
                    _ => {}
                }
            }
        }
        let defs: Vec<ThemeDef> = json
            .themes
            .iter()
            .map(|t| ThemeDef {
                id: t.id,
                label: t.label,
                dark: t.dark,
                about: t.about,
                credit: t.credit,
                roles: roles(&t.roles),
                shape: Box::leak(t.shape.clone().into_boxed_slice()),
            })
            .collect();
        let built_ins = [
            BuiltIn {
                id: "light",
                label: "Sloppy Light",
                dark: false,
            },
            BuiltIn {
                id: "dark",
                label: "Sloppy Dark",
                dark: true,
            },
        ]
        .into_iter()
        .chain(defs.iter().map(|d| BuiltIn {
            id: d.id,
            label: d.label,
            dark: d.dark,
        }))
        .collect();
        let copied = (json.ui.iter().filter(|k| **k != "sidebar").map(|k| format!("--{k}")))
            .chain(["--radius".to_string(), "--float".to_string()])
            .chain(json.tokens.iter().map(|(t, _)| format!("--twp-{t}")))
            .collect();
        Data {
            ui: json.ui,
            tokens: json.tokens,
            defs,
            built_ins,
            copied,
            styles,
            base: [base(false), base(true)],
        }
    })
}

/// themes.ts `Roles` from the JSON map; every required role is present in the shipped data.
fn roles(m: &BTreeMap<&'static str, &'static str>) -> Roles {
    let g = |k: &str| *m.get(k).unwrap_or_else(|| panic!("themes.json: role {k} missing"));
    Roles {
        canvas: g("canvas"),
        surface: g("surface"),
        subtle: g("subtle"),
        line: g("line"),
        fg: g("fg"),
        muted: g("muted"),
        faint: g("faint"),
        add: g("add"),
        del: g("del"),
        r#mod: g("mod"),
        r#move: m.get("move").copied(),
        sidebar: m.get("sidebar").copied(),
        boolean: g("boolean"),
        comment: g("comment"),
        variable: g("variable"),
        keyword: g("keyword"),
        number: g("number"),
        operator: g("operator"),
        punct: g("punct"),
        regex: g("regex"),
        string: g("string"),
        attribute: g("attribute"),
        builtin: g("builtin"),
        r#type: g("type"),
        constant: g("constant"),
        decorator: g("decorator"),
        namespace: g("namespace"),
        parameter: g("parameter"),
        property: g("property"),
        function: g("function"),
        escape: g("escape"),
        tag: g("tag"),
        heading: g("heading"),
    }
}

/// `roles[name]`, for UI keys and TOKENS roles alike.
fn role(r: &Roles, name: &str) -> Option<&'static str> {
    Some(match name {
        "canvas" => r.canvas,
        "surface" => r.surface,
        "subtle" => r.subtle,
        "line" => r.line,
        "fg" => r.fg,
        "muted" => r.muted,
        "faint" => r.faint,
        "add" => r.add,
        "del" => r.del,
        "mod" => r.r#mod,
        "move" => return r.r#move,
        "sidebar" => return r.sidebar,
        "boolean" => r.boolean,
        "comment" => r.comment,
        "variable" => r.variable,
        "keyword" => r.keyword,
        "number" => r.number,
        "operator" => r.operator,
        "punct" => r.punct,
        "regex" => r.regex,
        "string" => r.string,
        "attribute" => r.attribute,
        "builtin" => r.builtin,
        "type" => r.r#type,
        "constant" => r.constant,
        "decorator" => r.decorator,
        "namespace" => r.namespace,
        "parameter" => r.parameter,
        "property" => r.property,
        "function" => r.function,
        "escape" => r.escape,
        "tag" => r.tag,
        "heading" => r.heading,
        _ => return None,
    })
}

/// `light`, `dark`, then the 14 THEMES (20 §6.5).
pub fn built_ins() -> &'static [BuiltIn] {
    &data().built_ins
}

/// The built-in with that id, or else `light` (20 D2-R9 `built_in`).
pub fn built_in(id: &str) -> &'static BuiltIn {
    let all = built_ins();
    all.iter().find(|b| b.id == id).unwrap_or(&all[0])
}

/// The 14 THEMES, in order.
pub fn theme_defs() -> &'static [ThemeDef] {
    &data().defs
}

pub fn theme_def(id: &str) -> Option<&'static ThemeDef> {
    theme_defs().iter().find(|d| d.id == id)
}

/// themes.ts themeVars(): the declarations a theme sets, joined by `"; "` (20 §6.5.1).
pub fn theme_vars(def: &ThemeDef) -> String {
    let d = data();
    let lower = |name: &str| role(&def.roles, name).map(str::to_ascii_lowercase);
    let ui = d.ui.iter().filter_map(|k| lower(k).map(|v| format!("--{k}: {v}")));
    let shape = def.shape.iter().map(|(k, v)| format!("--{k}: {v}"));
    let tokens = d
        .tokens
        .iter()
        .map(|(t, r)| format!("--twp-{t}: {}", lower(r).unwrap_or_default()));
    ui.chain(shape).chain(tokens).collect::<Vec<_>>().join("; ")
}

/// What a copy of `light` or `dark` keeps, in order (20 §6.5.1 COPIED).
pub fn copied() -> &'static [String] {
    &data().copied
}

/// The cascade drawing a theme of class `from` (20 §6.1): layers 1–5, then DEF, VARS and TWEAKS.
/// `vars` is the custom theme's own; `tweaks` is prefs `theme-css:<id>`.
pub fn cascade(from: &str, vars: Option<&str>, tweaks: Option<&str>) -> Cascade {
    let b = built_in(from);
    let mut c = data().base[b.dark as usize].clone();
    if let Some(def) = theme_def(b.id) {
        c.push(DeclList::parse(&theme_vars(def)));
    }
    for layer in [vars, tweaks].into_iter().flatten() {
        c.push(DeclList::parse(layer));
    }
    c
}

/// The theme `id` of class `from`, fully resolved (20 §6.1, §6.8). `rules` is prefs `theme-rules:<id>`.
pub fn resolve(id: &str, from: &str, vars: Option<&str>, tweaks: Option<&str>, rules: Option<&str>) -> Theme {
    let b = built_in(from);
    let full = cascade(b.id, vars, tweaks);
    let base = &data().base[b.dark as usize];
    // a field that fails takes the built-in default of its side (G6)
    let field = |name: &str, ok: &dyn Fn(&str) -> bool| -> String {
        [&full, base]
            .into_iter()
            .find_map(|c| c.computed_text(name).filter(|t| ok(t)))
            .unwrap_or_else(|| panic!("the base layers define {name}"))
    };
    let col = |name: &str| css::color(&field(name, &|t| css::color(t).is_some())).expect("checked");
    let sh = |name: &str| css::shadows(&field(name, &|t| css::shadows(t).is_some())).expect("checked");
    let font =
        |name: &str| FontStack(css::font_stack(&field(name, &|t| css::font_stack(t).is_some())).expect("checked"));
    let mut syntax = [None; TokenType::COUNT];
    for ty in TokenType::ALL {
        let text = field(&format!("--twp-{}", ty.as_str()), &|t| {
            t == "inherit" || css::color(t).is_some()
        });
        syntax[ty as usize] = css::color(&text);
    }
    let fg = col("--fg");
    let accent = col("--accent");
    let bar = |width| ScrollbarStyle {
        width,
        track: None,
        corner: None,
        thumb: alpha(fg, 22.0),
        thumb_hover: alpha(fg, 40.0),
        thumb_inset: 3.0,
        thumb_radius: 999.0,
        thumb_shadow: Vec::new(),
    };
    let mut theme = Theme {
        id: id.to_string(),
        from: b.id.to_string(),
        dark: b.dark,
        canvas: col("--canvas"),
        surface: col("--surface"),
        subtle: col("--subtle"),
        line: col("--line"),
        fg,
        muted: col("--muted"),
        faint: col("--faint"),
        sidebar: col("--sidebar"),
        control: col("--control"),
        accent,
        add: col("--add"),
        del: col("--del"),
        r#mod: col("--mod"),
        r#move: col("--move"),
        add_bg: col("--add-bg"),
        add_gutter: col("--add-gutter"),
        add_quiet: col("--add-quiet"),
        add_number: col("--add-number"),
        add_novel: col("--add-novel"),
        del_bg: col("--del-bg"),
        del_gutter: col("--del-gutter"),
        del_quiet: col("--del-quiet"),
        del_number: col("--del-number"),
        del_novel: col("--del-novel"),
        ink: col("--ink"),
        ink_soft: col("--ink-soft"),
        ink_wash: col("--ink-wash"),
        ink_mark: col("--ink-mark"),
        ink_mark_seen: col("--ink-mark-seen"),
        float: sh("--float"),
        raised: sh("--raised"),
        pressed: sh("--pressed"),
        sunken: sh("--sunken"),
        strip: sh("--strip"),
        card: sh("--card"),
        radius: css::length_px(&field("--radius", &|t| css::length_px(t).is_some())).expect("checked"),
        font_sans: font("--font-sans"),
        font_mono: font("--font-mono"),
        syntax,
        scrollbar: bar(10.0),
        page_scrollbar: bar(12.0),
        selection: alpha(accent, 22.0),
        selection_fg: None,
    };
    apply_rules(&mut theme, &full, rules);
    theme
}

/// The §6.8 subset: the shipped `<from>.custom.css`, then the user's rules; later wins per (target, property).
fn apply_rules(t: &mut Theme, cascade: &Cascade, user: Option<&str>) {
    let shipped = match t.from.as_str() {
        "nextstep" => include_str!("../../../assets/themes/nextstep.custom.css"),
        "solaris-cde" => include_str!("../../../assets/themes/solaris-cde.custom.css"),
        _ => "",
    };
    let decls = css::parse_rules(shipped)
        .into_iter()
        .chain(css::parse_rules(user.unwrap_or("")));
    for d in decls {
        if d.class.as_ref().is_some_and(|c| *c != t.from) {
            continue;
        }
        let Some(value) = cascade.substitute(&d.value) else {
            continue;
        };
        let background = matches!(d.property.as_str(), "background" | "background-color");
        let color = css::color(&value);
        if d.target == RuleTarget::Selection {
            match d.property.as_str() {
                _ if background => t.selection = color.unwrap_or(t.selection),
                "color" => t.selection_fg = color.or(t.selection_fg),
                _ => {}
            }
            continue;
        }
        let mut bars = vec![&mut t.page_scrollbar];
        if !d.page_only {
            bars.push(&mut t.scrollbar);
        }
        for bar in bars {
            match (d.target, d.property.as_str()) {
                (RuleTarget::Scrollbar, "width") => bar.width = css::length_px(&value).unwrap_or(bar.width),
                (RuleTarget::Scrollbar, _) if background => bar.track = color.or(bar.track),
                (RuleTarget::Corner, _) if background => bar.corner = color.or(bar.corner),
                // a theme's thumb rule outranks layout.css's `:hover` one (specificity), so it sets both
                (RuleTarget::Thumb, _) if background => {
                    if let Some(c) = color {
                        (bar.thumb, bar.thumb_hover) = (c, c);
                    }
                }
                (RuleTarget::Thumb, "box-shadow") => {
                    if let Some(s) = css::shadows(&value) {
                        bar.thumb_shadow = s;
                    }
                }
                (RuleTarget::ThumbHover, _) if background => bar.thumb_hover = color.unwrap_or(bar.thumb_hover),
                _ => {}
            }
        }
    }
}

/// Tailwind `x/NN` = color-mix(in oklab, x NN%, transparent).
pub fn alpha(c: Color, pct: f32) -> Color {
    c.alpha(c.a * pct / 100.0)
}

/// CSS color-mix(in oklab, a p%, b), premultiplied; channels rounded to 8 bits (20 §6.2).
pub fn mix_oklab(a: Color, pct_a: f32, b: Color) -> Color {
    let (p, q) = (pct_a / 100.0, 1.0 - pct_a / 100.0);
    let (x, y) = (a.to_oklab(), b.to_oklab());
    let al = x[3] * p + y[3] * q;
    if al <= 0.0 {
        return Color::TRANSPARENT;
    }
    let ch = |i: usize| (x[i] * x[3] * p + y[i] * y[3] * q) / al;
    let c = Color::from_oklab([ch(0), ch(1), ch(2), al]);
    let q8 = |v: f32| srgb_decode((srgb_encode(v) * 255.0).round() / 255.0);
    Color {
        r: q8(c.r),
        g: q8(c.g),
        b: q8(c.b),
        a: c.a,
    }
}

/// themes.ts mix(): sRGB a·t + b·(1−t) per 8-bit channel, round-half-even.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let ch = |x: f32, y: f32| {
        let (x, y) = ((srgb_encode(x) * 255.0).round(), (srgb_encode(y) * 255.0).round());
        srgb_decode((x * t + y * (1.0 - t)).round_ties_even() / 255.0)
    };
    Color {
        r: ch(a.r, b.r),
        g: ch(a.g, b.g),
        b: ch(a.b, b.b),
        a: 1.0,
    }
}
