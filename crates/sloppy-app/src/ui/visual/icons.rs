//! owner: D2-WP3 — 20 §7.9: Icon, icon() rasteriser + cache; upstream bb9ec79 ($lib/icons.ts)
//! The app's icons, each drawn once on a 16 grid in strokes of the text colour, its ends and corners round (what's
//! filled says so itself), shown by name: copies that had drifted apart are one drawing. The Logo and the file
//! marks are drawings of their own ([`logo`], [`file_page`]); the map draws its own. Rune's mono icon path
//! rasterises a drawing at `px × scale` and caches the coverage per `&'static rune::Icon`; its colour comes from
//! the element (`currentColor`). Rune reads attributes per element only, so the root's `fill`/`stroke`/
//! `stroke-*` are copied onto each child once, here, and the result leaked (one per icon and stroke width).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use rune::{Color, El};

macro_rules! icons {
    ($($v:ident => $name:literal: $body:literal),* $(,)?) => {
        /// One of the app's icons (upstream `IconName`).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($v),*
        }

        impl Icon {
            /// Every icon, in the registry's order.
            pub const ALL: &[Icon] = &[$(Icon::$v),*];
            /// Its name in the registry (upstream's).
            pub fn name(self) -> &'static str {
                match self { $(Icon::$v => $name),* }
            }
            /// Its drawing on the 16 grid, inside the root `svg` gives every icon.
            fn body(self) -> &'static str {
                match self { $(Icon::$v => $body),* }
            }
        }
    };
}

icons! {
    Close => "close": r#"<path d="m4.5 4.5 7 7m0-7-7 7"/>"#,
    Check => "check": r#"<path d="m3.5 8.5 3 3 6-7"/>"#,
    Plus => "plus": r#"<path d="M8 3.5v9M3.5 8h9"/>"#,
    Minus => "minus": r#"<path d="M4.5 8h7"/>"#,
    ChevronDown => "chevron-down": r#"<path d="m4 6 4 4 4-4"/>"#,
    ChevronUp => "chevron-up": r#"<path d="m4 10 4-4 4 4"/>"#,
    ChevronRight => "chevron-right": r#"<path d="m6 4 4 4-4 4"/>"#,
    ChevronLeft => "chevron-left": r#"<path d="m10 4-4 4 4 4"/>"#,
    CaretRight => "caret-right": r#"<path d="M6 4l4 4-4 4z" fill="currentColor" stroke="none"/>"#,
    ArrowRight => "arrow-right": r#"<path d="M3 8h10M9.5 4.5 13 8l-3.5 3.5"/>"#,
    ArrowLeft => "arrow-left": r#"<path d="M13 8H3m3.5-3.5L3 8l3.5 3.5"/>"#,
    ArrowUp => "arrow-up": r#"<path d="M8 12.5v-9M4 7l4-4 4 4"/>"#,
    Swap => "swap": r#"<path d="M2.5 5.5h10l-3-3M13.5 10.5h-10l3 3"/>"#,
    Expand => "expand": r#"<path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9"/>"#,
    Fullscreen => "fullscreen": r#"<path d="M6 2H2v4m8-4h4v4M2 10v4h4m8-4v4h-4"/>"#,
    FullscreenExit => "fullscreen-exit": r#"<path d="M6 2v4H2m8-4v4h4M6 14v-4H2m8 4v-4h4"/>"#,
    Fold => "fold": r#"<path d="M3 8h10M8 1.5v4M5.5 3 8 5.5 10.5 3M8 14.5v-4M5.5 13 8 10.5 10.5 13"/>"#,
    Unfold => "unfold": r#"<path d="M3 8h10M8 5.5v-4M5.5 4 8 1.5 10.5 4M8 10.5v4M5.5 12 8 14.5 10.5 12"/>"#,
    File => "file": r#"<path d="M4 2h5l3 3v9H4z"/><path d="M9 2v3h3"/>"#,
    Terminal => "terminal": r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="m5 6.5 2 1.5-2 1.5M8.5 10h2.5"/>"#,
    Globe => "globe": r#"<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c1.7 1.8 2.5 3.8 2.5 6S9.7 12.2 8 14C6.3 12.2 5.5 10.2 5.5 8S6.3 3.8 8 2z"/>"#,
    Search => "search": r#"<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3 3"/>"#,
    Refresh => "refresh": r#"<path d="M13 8a5 5 0 1 1-1.5-3.5M13 2.5V5h-2.5"/>"#,
    History => "history": r#"<path d="M2.5 8a5.5 5.5 0 1 0 1.6-3.9M2.5 2.5V5H5M8 5.5V8l1.75 1.25"/>"#,
    Clock => "clock": r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 5.5V8l1.5 1.5"/>"#,
    Info => "info": r#"<circle cx="8" cy="8" r="6"/><path d="M8 7.5v3.5M8 5v.01"/>"#,
    Issue => "issue": r#"<circle cx="8" cy="8" r="5.5"/><path d="M8 7.5v1"/>"#,
    Comment => "comment": r#"<path d="M3 3.5h10v7H7.5L4.5 13v-2.5H3z"/>"#,
    Pencil => "pencil": r#"<path d="M10.5 2.75l2.75 2.75L5.5 13.25H2.75V10.5zM9 4.25l2.75 2.75"/>"#,
    Trash => "trash": r#"<path d="M2.75 4.25h10.5M6.25 4.25V2.75h3.5v1.5M4 4.25l.6 8.4c.05.6.55 1.1 1.15 1.1h4.5c.6 0 1.1-.5 1.15-1.1l.6-8.4"/>"#,
    More => "more": r#"<circle cx="3" cy="8" r="1.4" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none"/><circle cx="13" cy="8" r="1.4" fill="currentColor" stroke="none"/>"#,
    MoreVertical => "more-vertical": r#"<circle cx="8" cy="3" r="1.4" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none"/><circle cx="8" cy="13" r="1.4" fill="currentColor" stroke="none"/>"#,
    Stop => "stop": r#"<rect x="3" y="3" width="10" height="10" rx="1.5" fill="currentColor" stroke="none"/>"#,
    Sparkle => "sparkle": r#"<path d="M8 2.5 9.3 6.2 13 7.5 9.3 8.8 8 12.5 6.7 8.8 3 7.5l3.7-1.3zM12.5 11.5l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z"/>"#,
    Sliders => "sliders": r#"<path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/>"#,
    Checklist => "checklist": r#"<path d="M2 4.5l1.2 1.2L5.5 3.5M2 10l1.2 1.2L5.5 9M8 4.5h6M8 10h6"/>"#,
    Folder => "folder": r#"<path d="M2 4.5c0-.6.4-1 1-1h3.3l1.4 1.5H13c.6 0 1 .4 1 1V12c0 .6-.4 1-1 1H3c-.6 0-1-.4-1-1z"/>"#,
    Branch => "branch": r#"<circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5" r="1.5"/><path d="M4.5 5v6M11.5 6.5c0 3-7 2-7 4.5"/>"#,
    Commit => "commit": r#"<circle cx="8" cy="8" r="2.5"/><path d="M1 8h4.5M10.5 8H15"/>"#,
    PullRequest => "pull-request": r#"<circle cx="4" cy="3.5" r="1.5"/><circle cx="4" cy="12.5" r="1.5"/><circle cx="12" cy="12.5" r="1.5"/><path d="M4 5v6M12 11V6.5c0-1.5-1-2.5-2.5-2.5H7m1.5-1.5L7 4l1.5 1.5"/>"#,
    Tag => "tag": r#"<path d="M2 2h5.5L14 8.5 8.5 14 2 7.5z"/><circle cx="5" cy="5" r=".75" fill="currentColor"/>"#,
    Sidebar => "sidebar": r#"<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11"/>"#,
    SidebarFold => "sidebar-fold": r#"<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11m5-7.5-2 2 2 2"/>"#,
    SidebarKeep => "sidebar-keep": r#"<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11"/><path d="M4 5v6" stroke-width="2.5"/>"#,
    Split => "split": r#"<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M8 3v10"/>"#,
    Unified => "unified": r#"<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M4.5 6.5h7M4.5 9.5h7"/>"#,
    List => "list": r#"<path d="M3 4h10M3 8h10M3 12h10"/>"#,
    Tree => "tree": r#"<path d="M3 3.5h5M6 8h7M6 12.5h7M4.5 3.5v9H6M4.5 8H6"/>"#,
    Monitor => "monitor": r#"<rect x="2" y="3" width="12" height="8" rx="1.5"/><path d="M6 13.5h4"/>"#,
    Sun => "sun": r#"<circle cx="8" cy="8" r="2.75"/><path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.05 1.05M11.35 11.35l1.05 1.05M3.6 12.4l1.05-1.05M11.35 4.65l1.05-1.05"/>"#,
    Moon => "moon": r#"<path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5z"/>"#,
    Drop => "drop": r#"<path d="M8 2.25s-4 4.4-4 7.25a4 4 0 0 0 8 0c0-2.85-4-7.25-4-7.25z"/>"#,
    Palette => "palette": r#"<path d="M8 2a6 6 0 0 0 0 12c.8 0 1.2-.6 1.2-1.2 0-.9-.7-1.2-.7-2 0-.7.6-1.3 1.3-1.3H11a3 3 0 0 0 3-3C14 4.3 11.3 2 8 2z"/><circle cx="5.25" cy="7.5" r=".5"/><circle cx="7" cy="5" r=".5"/><circle cx="10" cy="5" r=".5"/>"#,
    Attach => "attach": r#"<path d="M13 7.5 8.25 12.25a3 3 0 0 1-4.25-4.25L9 3a2 2 0 0 1 2.85 2.85l-5 5a1 1 0 0 1-1.4-1.4L10 4.9"/>"#,
}

impl Icon {
    /// The drawing as an SVG: stroked in the text colour, 1.5 wide (a call site's `sw` replaces it), round.
    fn svg(self) -> String {
        format!(
            r#"<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
            self.body()
        )
    }
}

/// `name` at `px`, stroked/filled in `color`.
pub fn icon(name: Icon, px: f32, color: Color) -> El {
    rune::icon(rune_icon(name, None), px).color(color).a11y_hidden()
}

/// [`icon`] with the call site's stroke width `sw` (viewBox units, the §7.9 "sw" column).
pub fn icon_sw(name: Icon, px: f32, color: Color, sw: f32) -> El {
    rune::icon(rune_icon(name, Some(sw)), px).color(color).a11y_hidden()
}

/// The leaked Rune icon for `name` with stroke width `sw` (None = the asset's own).
pub fn rune_icon(name: Icon, sw: Option<f32>) -> &'static rune::Icon {
    static CACHE: LazyLock<Mutex<HashMap<(Icon, Option<u32>), &'static rune::Icon>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.entry((name, sw.map(f32::to_bits))).or_insert_with(|| {
        let (view, body) = flatten(&name.svg(), sw);
        Box::leak(Box::new(rune::Icon {
            name: name.name(),
            view,
            body: Box::leak(body.into_boxed_str()),
        }))
    })
}

/// The app's mark, `px` square, in `color`: a drawing of its own, not one of the icons.
pub fn logo(px: f32, color: Color) -> El {
    rune::icon(drawing("logo", include_str!("../../../assets/icons/logo.svg")), px)
        .color(color)
        .a11y_hidden()
}

/// The file marks' page (FileIcon's own drawing).
pub(crate) fn file_page() -> &'static rune::Icon {
    drawing("file-page", include_str!("../../../assets/icons/file-page.svg"))
}

/// A drawing of its own (not an icon), flattened and leaked once.
fn drawing(name: &'static str, svg: &'static str) -> &'static rune::Icon {
    static CACHE: LazyLock<Mutex<HashMap<&'static str, &'static rune::Icon>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.entry(name).or_insert_with(|| {
        let (view, body) = flatten(svg, None);
        Box::leak(Box::new(rune::Icon {
            name,
            view,
            body: Box::leak(body.into_boxed_str()),
        }))
    })
}

/// A Rune icon body made at runtime (spinners), leaked once per distinct body.
pub(crate) fn leak_icon(name: &'static str, view: f32, body: String) -> &'static rune::Icon {
    static CACHE: LazyLock<Mutex<HashMap<String, &'static rune::Icon>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.entry(body).or_insert_with_key(|body| {
        Box::leak(Box::new(rune::Icon {
            name,
            view,
            body: Box::leak(body.clone().into_boxed_str()),
        }))
    })
}

const INHERITED: [&str; 5] = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin"];

/// `(viewBox side, Rune body)`: the root's paint attributes copied onto each child that lacks
/// them, the stroke width replaced by `sw`, and a viewBox origin moved to 0 0.
fn flatten(svg: &str, sw: Option<f32>) -> (f32, String) {
    let open = &svg[..svg.find('>').expect("an <svg> root")];
    let vb: Vec<f32> = attr(open, "viewBox")
        .expect("a viewBox")
        .split_whitespace()
        .map(|n| n.parse().expect("a viewBox number"))
        .collect();
    let sw = sw.map(|w| format!("{w}"));
    let inherited: Vec<(&str, &str)> = INHERITED
        .iter()
        .filter_map(|&n| {
            let v = if n == "stroke-width" {
                sw.as_deref().or(attr(open, n))
            } else {
                attr(open, n)
            };
            v.map(|v| (n, v))
        })
        .collect();
    let inner = &svg[open.len() + 1..svg.rfind("</svg>").expect("</svg>")];
    let mut body = String::new();
    for el in inner.split('>').map(str::trim).filter(|e| !e.is_empty()) {
        let el = el.trim_end_matches('/').trim_end();
        let mut el = el.to_owned();
        if (vb[0], vb[1]) != (0.0, 0.0)
            && let Some(d) = attr(&el, "d")
        {
            el = el.replace(d, &shift_path(d, -vb[0], -vb[1]));
        }
        for (n, v) in &inherited {
            if attr(&el, n).is_none() {
                el.push_str(&format!(" {n}=\"{v}\""));
            }
        }
        body.push_str(&el);
        body.push_str("/>");
    }
    (vb[2], body)
}

/// The value of ` name="…"` in one tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!(" {name}=\"");
    let i = tag.find(&pat)? + pat.len();
    Some(&tag[i..i + tag[i..].find('"')?])
}

/// Path data with every absolute coordinate moved by (dx, dy); relative commands stay.
fn shift_path(d: &str, dx: f32, dy: f32) -> String {
    let mut out = String::new();
    let (mut cmd, mut i) = ('M', 0usize);
    let b = d.as_bytes();
    let mut p = 0;
    while p < b.len() {
        let c = b[p] as char;
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            cmd = c;
            i = 0;
            out.push(c);
            p += 1;
            continue;
        }
        if c == ' ' || c == ',' {
            p += 1;
            continue;
        }
        // a number: sign, digits, one dot, exponent
        let start = p;
        p += usize::from(c == '-' || c == '+');
        let mut dot = false;
        while p < b.len() {
            let ch = b[p] as char;
            if ch.is_ascii_digit() || (ch == '.' && !dot) {
                dot |= ch == '.';
                p += 1;
            } else if (ch == 'e' || ch == 'E') && p + 1 < b.len() {
                p += 1 + usize::from(b[p + 1] == b'-' || b[p + 1] == b'+');
            } else {
                break;
            }
        }
        let v: f32 = d[start..p].parse().unwrap_or(0.0);
        let shift = match cmd {
            'H' => dx,
            'V' => dy,
            'A' => [0.0, 0.0, 0.0, 0.0, 0.0, dx, dy][i % 7],
            'M' | 'L' | 'T' | 'C' | 'S' | 'Q' => [dx, dy][i % 2],
            _ => 0.0,
        };
        if !out.ends_with(|ch: char| ch.is_ascii_alphabetic()) {
            out.push(' ');
        }
        out.push_str(&format!("{}", ((v + shift) * 1000.0).round() / 1000.0));
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_flattens_into_a_drawable_body() {
        for &i in Icon::ALL {
            let ic = rune_icon(i, None);
            assert!(ic.view > 0.0, "{i:?}");
            let cov = rune::text::icon_coverage(ic, 32);
            assert!(cov.iter().any(|&c| c > 0), "{i:?} draws nothing");
        }
    }

    #[test]
    fn root_paint_moves_onto_children() {
        let (view, body) = flatten(&Icon::SidebarKeep.svg(), None);
        assert_eq!(view, 16.0);
        assert_eq!(
            body,
            "<rect x=\"2\" y=\"2.5\" width=\"12\" height=\"11\" rx=\"2\" fill=\"none\" stroke=\"currentColor\" \
             stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
             <path d=\"M6 2.5v11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\"/>\
             <path d=\"M4 5v6\" stroke-width=\"2.5\" fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" \
             stroke-linejoin=\"round\"/>"
        );
        // the call site's sw replaces the root's, not a child's own
        let (_, body) = flatten(&Icon::SidebarKeep.svg(), Some(2.0));
        assert!(body.contains("stroke-width=\"2\" stroke-linecap") && body.contains("M4 5v6\" stroke-width=\"2.5\""));
        // filled icons stay filled, without a stroke
        let (_, body) = flatten(&Icon::Stop.svg(), None);
        assert!(body.starts_with(
            "<rect x=\"3\" y=\"3\" width=\"10\" height=\"10\" rx=\"1.5\" fill=\"currentColor\" stroke=\"none\""
        ));
        assert!(!std::ptr::eq(
            rune_icon(Icon::Close, None),
            rune_icon(Icon::Close, Some(2.0))
        ));
        assert!(std::ptr::eq(
            rune_icon(Icon::Close, Some(2.0)),
            rune_icon(Icon::Close, Some(2.0))
        ));
    }

    #[test]
    fn the_logo_moves_to_a_zero_origin() {
        let (view, body) = flatten(include_str!("../../../assets/icons/logo.svg"), None);
        assert_eq!(view, 824.0);
        assert!(
            body.starts_with("<path d=\"M497.83 137.33A85.83 85.83 0 0 1 412 223.17A85.83 85.83 0 0 0 326.17 309A")
        );
        assert!(body.ends_with("326.17 652.33\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"103\"/>"));
        assert_eq!(shift_path("M1 2l3 4H5V-6e1z", 10.0, 20.0), "M11 22l3 4H15V-40z");
    }
}
