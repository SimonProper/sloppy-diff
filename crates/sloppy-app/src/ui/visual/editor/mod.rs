//! owner: D2-WP5 — 20 §6.10, §7.8: the /theme page (orb-theme: the light version)
//! The built-in and custom themes, a row picks one (persisted, every window redraws in it),
//! the System / Light / Dark mode, and the sample FileDiff drawn in what's picked.
//! GAP(orb-theme-editor): no tweaks, names, colour picker, sliders, CSS or LLM prompt yet.

pub mod color_picker;
pub mod prompt;
pub mod slider;

use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use rune::memo::layout_size;
use rune::{Cx, El, ScrollSpec, Tx, col, el, row, text};
use sloppy_core::types::theme::ThemeMode;
use sloppy_core::types::{ChangeMode, DiffFile};

use super::current::t;
use super::icon;
use super::icons::Icon;
use super::primitives::button::{Look, Size, button};
use super::primitives::depth;
use super::primitives::segmented::{Opt, Segmented, segmented};
use super::space;
use super::store::ThemeStore;
use super::theme::{Depth, Radius, TITLE_BAR_INSET_MAC};
use super::type_ as ty;
use crate::ui::diff::{DiffViewState, FileDiff, Lens};

/// The editor's own state, held in `ThemeStore::editor`.
#[derive(Default)]
pub struct ThemeEditorState {
    /// the sample FileDiff's viewer state (20 §7.8)
    pub sample: DiffViewState,
}

/// 20 §6.10: `assets/theme/sample.diff`, parsed, annotated and highlighted once.
static SAMPLE: LazyLock<Arc<Vec<DiffFile>>> = LazyLock::new(|| {
    let mut files = sloppy_diff::parse_diff(include_str!("../../../../assets/theme/sample.diff"));
    sloppy_diff::annotate_changes(&mut files, ChangeMode::Tokens);
    if let Some(f) = files.first_mut() {
        sloppy_diff::highlight_file(f, None);
    }
    Arc::new(files)
});

/// The /theme route body + header (20 §7.8). `sample` points at `ThemeStore::editor.sample`;
/// `back` goes to the previous route (D1).
pub fn theme_editor<S: 'static>(
    s: &S,
    cx: &mut Cx<S>,
    store: Lens<S, ThemeStore>,
    sample: Lens<S, DiffViewState>,
    back: Rc<dyn Fn(&mut S, &mut Tx)>,
) -> El {
    let t = t();
    let st = (store.0)(s);
    let win = layout_size("root").map_or(1440.0, |r| r[0]);
    let wide = win >= 1024.0;

    let header = depth(
        row()
            .key("theme-page/header")
            .w_full()
            .h(48.0)
            .items_center()
            .gap(12.0)
            .pl(TITLE_BAR_INSET_MAC)
            .pr(16.0)
            .fill(t.canvas)
            .window_drag()
            .child(
                button(Look {
                    size: Size::Lg,
                    icon: true,
                    ..Look::default()
                })
                .key("theme-page/back")
                .label("Back")
                .help("Back")
                .child(icon(Icon::ChevronLeft, 14.0, t.muted))
                .on_press_tx(move |s: &mut S, tx: &mut Tx| back(s, tx)),
            )
            .child(text("Customize theme").font(ty::TITLE_S).color(t.fg))
            .child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t.line)),
        Depth::Strip,
    );

    let left = col()
        .w(if wide { 288.0 } else { 0.0 })
        .gap(24.0)
        .child(mode(st, store))
        .child(list(st, cx.system_dark(), store));
    let left = if wide { left } else { left.w_full() };

    let column = if wide {
        (win.min(1152.0) - 32.0 - 288.0 - 32.0).max(320.0)
    } else {
        (win - 32.0).max(320.0)
    };
    let diff = FileDiff::new(SAMPLE.clone(), 0, 1, sample)
        .expanded(true)
        .sticky(false)
        .column(column)
        .build(s, cx);
    // GAP(orb-theme-editor): the CSS and CSS rules blocks go under the sample
    let right = col()
        .key("theme-page/sample")
        .gap(24.0)
        .min_w(0.0)
        .grow(1.0)
        .child(diff);

    let main = if wide { row().items_start() } else { col() }
        .key("theme-page/main")
        .w_full()
        .max_w(1152.0)
        .px(space::EDGE)
        .py(24.0)
        .gap(32.0)
        .child(left)
        .child(right);
    col()
        .key("theme-page")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(header)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .items_center()
                .scroll(ScrollSpec { stick_bottom: false })
                .child(main),
        )
}

fn eyebrow(label: &str) -> El {
    text(label.to_uppercase()).font(ty::EYEBROW).color(t().faint).mb(6.0)
}

/// System / Light / Dark (D2-R13).
fn mode<S: 'static>(st: &ThemeStore, store: Lens<S, ThemeStore>) -> El {
    let options = [
        (ThemeMode::System, "System"),
        (ThemeMode::Light, "Light"),
        (ThemeMode::Dark, "Dark"),
    ]
    .map(|(value, label)| Opt {
        value,
        label: label.into(),
        title: None,
    })
    .into();
    let mut seg = Segmented::new(
        options,
        st.mode(),
        Rc::new(move |s: &mut S, _: &mut Tx, m: ThemeMode| (store.1)(s).set_mode(m)),
    );
    seg.label = Some("Mode".into());
    col()
        .child(eyebrow("Mode"))
        .child(el().key("theme-page/mode").child(segmented(seg)))
}

/// 20 §7.8 left column 1: each side's themes; a row picks (D2-R14). "In use" marks the shown one.
fn list<S: 'static>(st: &ThemeStore, dark: bool, store: Lens<S, ThemeStore>) -> El {
    let t = t();
    let shown = st.shown(dark);
    let mut out = col().w_full();
    for (i, (side, label, items)) in st.sides().into_iter().enumerate() {
        out = out.child(eyebrow(label).mt(if i == 0 { 0.0 } else { 20.0 }));
        let picked = st.picked_for(side);
        let mut rows = col().w_full().gap(1.0);
        for c in items {
            let active = c.id == shown;
            let fg = if active { t.fg } else { t.muted };
            let note = if c.id == shown {
                "In use"
            } else if c.id == picked {
                "Picked"
            } else {
                ""
            };
            let id = c.id.clone();
            let name = if c.label.is_empty() {
                "Untitled".to_string()
            } else {
                c.label
            };
            let mut r = row()
                .key(format!("theme-page/theme/{}", c.id))
                .role("button")
                .focusable(true)
                .checked(active)
                .h(32.0)
                .w_full()
                .gap(8.0)
                .px(10.0)
                .items_center()
                .radius(t.radius(Radius::Lg))
                .hover(t.subtle)
                .hover_group()
                .child(
                    text(name)
                        .font(rune::TextStyle {
                            weight: if active { 500.0 } else { 400.0 },
                            ..ty::ROW
                        })
                        .color(fg)
                        .group_color(t.fg)
                        .truncate()
                        .min_w(0.0)
                        .grow(1.0),
                )
                .child(text(note).font(ty::META).color(t.faint))
                .on_press(move |s: &mut S| (store.1)(s).pick(&id, dark));
            if active {
                r = r.fill(t.subtle);
            }
            rows = rows.child(r);
        }
        out = out.child(rows);
    }
    // GAP(orb-theme-editor): "New theme", the name row, Shape and the colour groups mount here
    out
}
