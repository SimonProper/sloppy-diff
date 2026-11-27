//! owner: D4-WP7a — 40 §7.5: GuideView row host, item 6 (jumps, j/k) and the host's accessors

use super::*;

/// Host item 6: lands a section's lead row at the viewport's top, gliding when it's on screen.
pub(crate) fn go_to(s: &mut AppState, tx: &mut Tx, id: &str, smooth: bool) {
    adopt(s);
    let r = &mut s.guide.rows;
    r.jumped = Some(id.to_owned());
    let key = lead_key(id);
    match r.rects.get(&key).filter(|_| smooth) {
        Some(at) => {
            let [x, y] = r.offset.get();
            tx.scroll_to(ROWS, x, y + at[1] - r.view[0]);
        }
        None => {
            tx.instant();
            tx.scroll_into_view_in(ROWS, key.clone());
            tx.scroll_key_to(key, 0.0);
        }
    }
}

/// j (down) / k: the first section whose lead row is below the viewport's top, or the last one above it.
pub(crate) fn step_target(s: &mut AppState, down: bool) -> Option<String> {
    adopt(s);
    let r = &s.guide.rows;
    let tops = r.built.lead_tops(r);
    let line = r.view[0];
    let i = match down {
        true => tops.iter().position(|&t| t > line + 4.0),
        false => tops.iter().rposition(|&t| t < line - 4.0),
    }?;
    Some(r.built.sections[i].id.clone())
}

/// The section's lead row has scrolled above the viewport's top (toggle-reviewed's `into`).
pub(crate) fn read_into(s: &AppState, id: &str) -> bool {
    let r = &s.guide.rows;
    let b = &r.built;
    b.sections
        .iter()
        .position(|x| x.id == id)
        .is_some_and(|si| b.edge(r, b.leads[si], false) < r.view[0])
}

/// Host item 6: a file anchor (file rows, step chips) lands its FileDiff's header row per D3b-R31.
pub(crate) fn go_to_file(s: &AppState, tx: &mut Tx, anchor: &str) {
    let key = header_key(anchor);
    tx.scroll_into_view_in(ROWS, key.clone());
    tx.scroll_key_to(
        key,
        if s.guide.rows.built.wide {
            JUMP_WIDE
        } else {
            JUMP_NARROW
        },
    );
}

impl GuideRows {
    /// The section owning the first row below the viewport's top.
    pub fn top_section(&self) -> Option<&str> {
        self.top_section.map(|i| self.built.sections[i].id.as_str())
    }
    /// D3b-R30: the FileDiff (by key) whose header is drawn over the rows.
    pub fn top_file(&self) -> Option<&str> {
        self.top_file.map(|g| self.built.groups[g].anchor.as_str())
    }
    /// D3b-R24: the list's `min_w`.
    pub fn content_width(&self) -> f32 {
        self.built.content_width
    }
    /// A tracked row's reported rect, else a visible row's drawn one.
    pub(super) fn rect_of(&self, key: &str) -> Option<Rect> {
        if let Some(r) = self.rects.get(key) {
            return Some(*r);
        }
        let drawn = self.drawn.borrow();
        let r = drawn.get(key).filter(|(i, _)| self.visible.contains(i))?.1.get();
        (!r[0].is_nan()).then_some(r)
    }
}

impl DiffHost for GuideRows {
    fn column(&self) -> (f32, f32) {
        self.built.column
    }
    fn files(&self) -> &[FileKey] {
        &self.built.anchors
    }
    fn rect(&self, row_key: &str) -> Option<Rect> {
        self.rect_of(row_key)
    }
}

/// j / k step through the sections, as ⌃⌘J / ⌃⌘K (the page's items) do from anywhere; Escape closes an open
/// description (in a field too).
pub(crate) fn guide_actions() -> [crate::actions::Action; 5] {
    use crate::actions::{Action, go};
    // the sidebar's while it has the keyboard (⌃h)
    let on_page = |s: &AppState| s.shell.pane == crate::ui::shell::sidebar::Pane::Main;
    let step = |down: bool| {
        move |s: &mut AppState, tx: &mut Tx| {
            if let Some(id) = step_target(s, down) {
                go_to(s, tx, &id, true);
            }
        }
    };
    [
        Action::new("guide.next", "Next section", step(true))
            .keys(&["j"])
            .when(on_page),
        Action::new("guide.previous", "Previous section", step(false))
            .keys(&["k"])
            .when(on_page),
        Action::new(go::ITEM_NEXT, "Next section", step(true)).keys(&[go::chord(go::ITEM_NEXT)]),
        Action::new(go::ITEM_PREVIOUS, "Previous section", step(false)).keys(&[go::chord(go::ITEM_PREVIOUS)]),
        Action::new("guide.close-description", "Close the description", |s, _| {
            s.guide.view.described = None
        })
        .keys(&["escape"])
        .allow_in_inputs(true)
        .when(|s| s.guide.view.described.is_some()),
    ]
}
