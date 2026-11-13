//! owner: D1-WP6 — 10 §6.13 R119–R123, §7.8: ResizeHandle, stored_size

use std::rc::Rc;

use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Tx, el};
use serde_json::Value;
use sloppy_core::prefs::Prefs;

use crate::AppState;
use crate::ui::visual::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// resizes the height of the panel above
    #[default]
    Horizontal,
    Vertical,
}

/// D1-R119. The pref key is `resize_handle`'s `key`.
pub struct ResizeProps {
    /// element key of the panel whose laid-out size a drag starts from
    pub panel: String,
    pub label: String,
    pub orientation: Orientation,
    pub min: f32,
    pub max: Option<f32>,
    pub reserve: f32,
    pub reverse: bool,
    pub line: bool,
    /// bound `size`: the value now, and where changes go
    pub size: Option<f32>,
    pub bind_size: fn(&mut AppState) -> &mut Option<f32>,
    /// bound `dragging`
    pub dragging: bool,
    pub bind_dragging: Option<fn(&mut AppState) -> &mut bool>,
}

impl ResizeProps {
    pub fn new(
        panel: &str,
        label: &str,
        size: Option<f32>,
        bind_size: fn(&mut AppState) -> &mut Option<f32>,
    ) -> ResizeProps {
        ResizeProps {
            panel: panel.into(),
            label: label.into(),
            orientation: Orientation::Horizontal,
            min: 72.0,
            max: None,
            reserve: 96.0,
            reverse: false,
            line: true,
            size,
            bind_size,
            dragging: false,
            bind_dragging: None,
        }
    }
}

/// Where a handle writes its bound values (the sidebar binds state picked by its `size_key`).
pub(crate) struct Bind {
    pub size: Rc<dyn Fn(&mut AppState, Option<f32>)>,
    pub dragging: Rc<dyn Fn(&mut AppState, bool)>,
}

/// `key` is the pref the size persists to (D1-R123), e.g. D8's TERMINAL_KEY.
///
/// D1-R120's `max ?? parent_extent - reserve`: a handler can't read layout, so a caller bounded by its parent
/// passes `max` = the parent's extent less `reserve`, read with `rune::memo::layout_size` while its view builds.
/// With `max: None` the handle is unbounded above, and End keeps the size.
pub fn resize_handle(key: &str, p: ResizeProps) -> El {
    let (size, dragging) = (p.bind_size, p.bind_dragging);
    let bind = Bind {
        size: Rc::new(move |s, v| *size(s) = v),
        dragging: Rc::new(move |s, v| {
            if let Some(d) = dragging {
                *d(s) = v;
            }
        }),
    };
    handle(key, p, bind)
}

/// The pref parsed as a number if it is > 0, else None (old `Number(readText(key))`).
pub fn stored_size(key: &str) -> Option<f32> {
    let n = match store().get::<Value>(key)? {
        Value::String(s) => {
            let s = sloppy_core::js::js_trim(&s);
            if let Some((digits, radix)) = s
                .strip_prefix("0x")
                .or_else(|| s.strip_prefix("0X"))
                .map(|s| (s, 16))
                .or_else(|| s.strip_prefix("0o").or_else(|| s.strip_prefix("0O")).map(|s| (s, 8)))
                .or_else(|| s.strip_prefix("0b").or_else(|| s.strip_prefix("0B")).map(|s| (s, 2)))
            {
                if digits.is_empty() {
                    return None;
                }
                digits
                    .chars()
                    .try_fold(0.0, |n, c| c.to_digit(radix).map(|d| n * radix as f64 + d as f64))?
            } else {
                if s == "Infinity" || s == "+Infinity" {
                    return Some(f32::INFINITY);
                }
                // Rust also accepts case-insensitive `inf`/`infinity`; JS Number does not.
                if s.bytes().any(|b| b.is_ascii_alphabetic() && b != b'e' && b != b'E') {
                    return None;
                }
                s.parse::<f64>().ok()?
            }
        }
        Value::Number(n) => n.as_f64()?,
        _ => return None,
    };
    (n > 0.0).then_some(n as f32)
}

/// The app's prefs; unit tests get a file of their own per test thread, so a test running beside another doesn't
/// see the sidebar flags or widths it writes mid-frame (a view pass loads them until the sidebar has its state).
#[cfg(not(test))]
pub(crate) fn store() -> &'static Prefs {
    sloppy_core::prefs::prefs()
}

#[cfg(test)]
pub(crate) fn store() -> &'static Prefs {
    thread_local! {
        static TEST: &'static Prefs = Box::leak(Box::new(Prefs::open(std::env::temp_dir().join(format!(
            "d1-wp6-prefs-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        )))));
    }
    TEST.with(|p| *p)
}

/// D1-R123: a decimal string, or removed for None.
fn persist(key: &str, size: Option<f32>) {
    match size {
        _ if key.is_empty() => {}
        Some(v) => store().set_str(key, &v.to_string()),
        None => store().remove(key),
    }
}

/// D1-R120 `limit(px)`, with the parent's bound already in `max` (see `resize_handle`).
pub(crate) fn limit(px: f32, min: f32, max: Option<f32>) -> f32 {
    min.max(px.min(max.unwrap_or(f32::INFINITY))).round()
}

/// D1-R122: the size a key asks for, `Some(None)` to reset, `None` when the key isn't the handle's.
pub(crate) fn key_size(
    ev: &KeyEvent,
    current: f32,
    vertical: bool,
    reverse: bool,
    limit: impl Fn(f32) -> f32,
) -> Option<Option<f32>> {
    let step = if ev.mods.shift { 64.0 } else { 16.0 };
    let (mut less, mut more) = if vertical {
        (Key::Left, Key::Right)
    } else {
        (Key::Up, Key::Down)
    };
    if reverse {
        std::mem::swap(&mut less, &mut more);
    }
    Some(match &ev.key {
        k if *k == less => Some(limit(current - step)),
        k if *k == more => Some(limit(current + step)),
        Key::Home => Some(limit(f32::NEG_INFINITY)),
        Key::End => Some(limit(f32::INFINITY)),
        Key::Enter | Key::Escape => None,
        _ => return None,
    })
}

pub(crate) fn handle(key: &str, p: ResizeProps, bind: Bind) -> El {
    // Include caller-driven changes (for example restoring a natural size), as the old size effect did.
    // Prefs deduplicates unchanged writes and debounces disk IO.
    if !p.dragging {
        persist(key, p.size);
    }
    let vertical = p.orientation == Orientation::Vertical;
    let pick = |r: [f32; 2]| if vertical { r[0] } else { r[1] };
    // the panel's laid-out size, read as the view builds (D1-R121)
    let shown = rune::memo::layout_size(&p.panel).map(|r| pick(r).round());
    let (min, max, reverse) = (p.min, p.max, p.reverse);
    let current = shown.or(p.size).unwrap_or(min);
    // unbounded: End's limit(∞) keeps the size
    let lim = move |px: f32| Some(limit(px, min, max)).filter(|v| v.is_finite()).unwrap_or(current);
    let pref = key.to_owned();
    let original = p.size;

    let drag = {
        let (bind, pref) = (
            Bind {
                size: bind.size.clone(),
                dragging: bind.dragging.clone(),
            },
            pref.clone(),
        );
        move |s: &mut AppState, d: &mut Drag, _: &mut Tx| {
            let moved = if vertical { d.dx } else { d.dy };
            let to = |from: f32| lim(from + if reverse { -moved } else { moved });
            match d.phase {
                // a double-click resets (D1-R122); NaN keeps that press from dragging
                Phase::Down if d.clicks == 2 => {
                    d.data = f32::NAN;
                    (bind.size)(s, None);
                    persist(&pref, None);
                }
                Phase::Down => {
                    d.data = current;
                    (bind.dragging)(s, true);
                }
                _ if d.data.is_nan() => {}
                Phase::Move => (bind.size)(s, Some(to(d.data))),
                Phase::Up => {
                    // A press without movement leaves a naturally-sized panel natural (old pointerup).
                    let size = if moved == 0.0 { original } else { Some(to(d.data)) };
                    (bind.size)(s, size);
                    (bind.dragging)(s, false);
                    persist(&pref, size);
                }
            }
        }
    };
    let keys = move |s: &mut AppState, ev: &KeyEvent, _: &mut Tx| {
        let Some(size) = key_size(ev, current, vertical, reverse, lim) else {
            return false;
        };
        (bind.size)(s, size);
        persist(&pref, size);
        true
    };

    let t = t();
    let indicator = if p.dragging { (1.0, 1.0) } else { (0.0, 0.5) };
    let (line, mark) = (if p.line { el().fill(t.line) } else { el() }, el().fill(t.accent));
    let (line, mark) = if vertical {
        (
            line.pin(Some(4.0), Some(0.0), None, Some(0.0)).w(1.0),
            mark.pin(Some(3.0), Some(0.0), None, Some(0.0)).w(3.0),
        )
    } else {
        (
            line.pin(Some(0.0), Some(4.0), Some(0.0), None).h(1.0),
            mark.pin(Some(0.0), Some(3.0), Some(0.0), None).h(3.0),
        )
    };
    // 1 px in layout, a 4 px grab area each side of it
    let root = if vertical {
        el().w(9.0).h_full().mx(-4.0)
    } else {
        el().h(9.0).w_full().my(-4.0)
    };
    root.key(format!("resize/{}", if key.is_empty() { &p.panel } else { key }))
        .role("separator")
        .label(p.label)
        .help("Drag to resize, double-click to reset")
        .a11y_value(format!(
            "{} (min {}, max {})",
            p.size.or(shown).unwrap_or(min),
            min,
            max.map_or("none".into(), |m| m.to_string())
        ))
        .focusable(true)
        .focus_ring(2.0, 0.0, t.accent)
        .cursor(if vertical {
            Cursor::ResizeColumn
        } else {
            Cursor::ResizeRow
        })
        .hover_group()
        .on_drag(drag)
        .on_key(keys)
        .child(line)
        .child(mark.group_opacity(indicator.0, indicator.1))
}

#[cfg(test)]
mod tests;
