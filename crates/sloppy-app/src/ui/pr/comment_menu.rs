//! owner: D7-WP8 — 70 §7.10: CommentMenu, and its delete confirmation

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use rune::{El, Tx, col, el, row, text};
use sloppy_core::types::{CommentPlace, PrComment};

use super::comments::{edit, target, write};
use crate::AppState;
use crate::ui::visual::primitives::dialog;
use crate::ui::visual::{
    Icon, Look, PopoverAlign, PopoverProps, Radius, Variant, button, icon, popover, popover_panel, t, ty,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deleting {
    pub busy: bool,
    pub failure: String,
}

#[derive(Default)]
pub struct MenuUi {
    /// the comment whose menu is open
    pub menu_open: Option<String>,
    /// keyed by comment id
    pub deleting: HashMap<String, Deleting>,
    /// a posted comment waiting for "Delete this comment?" (the port of `window.confirm`)
    pub confirm: Option<(String, CommentPlace)>,
}

/// 70 §7.10: the right-aligned menu of a comment the viewer may edit or delete.
pub fn comment_menu(s: &AppState, c: &PrComment) -> El {
    let th = t();
    let out = row().gap(8.0);
    let st = s.pr.menu.deleting.get(&c.id).cloned().unwrap_or_default();
    if !st.failure.is_empty() {
        return out.child(text("Couldn't delete").font(ty::SMALL).color(th.del).help(st.failure));
    }
    if st.busy {
        return out.child(text("Deleting…").font(ty::SMALL).color(th.faint));
    }
    let open = s.pr.menu.menu_open.as_ref() == Some(&c.id);
    let id = c.id.clone();
    let mut p = PopoverProps::new(
        format!("cm/{}/menu", c.id),
        open,
        Rc::new(move |s: &mut AppState, _: &mut Tx, open: bool| {
            s.pr.menu.menu_open = open.then(|| id.clone());
        }),
    );
    p.align = PopoverAlign::End;
    p.offset = 4.0;
    p.panel = popover_panel().w(112.0).padding(4.0);
    let (editable, deletable) = (c.editable.is_some(), c.deletable);
    let (ec, dc) = (c.clone(), c.clone());
    out.child(popover(
        p,
        |_| {
            let trigger = el()
                .size(16.0, 16.0)
                .radius(8.0)
                .center()
                .role("button")
                .focusable(true)
                .label("More")
                .hover(th.subtle)
                .child(icon(Icon::MoreVertical, 12.0, th.muted));
            // shown while the comment is hovered, or while its menu is open
            // GAP(D7-WP8-4): not on keyboard focus (no focus-within group hook)
            if open { trigger } else { trigger.group_opacity(0.0, 1.0) }
        },
        move || {
            let th = t();
            let mut items = col().w_full();
            if editable {
                items = items.child(item(&ec.id, "edit", Icon::Pencil, "Edit", th.fg).on_press(
                    move |s: &mut AppState| {
                        s.pr.menu.menu_open = None;
                        edit(s, &ec);
                    },
                ));
            }
            if let Some(kind) = deletable {
                items = items.child(item(&dc.id, "delete", Icon::Trash, "Delete", th.del).on_press(
                    move |s: &mut AppState| {
                        s.pr.menu.menu_open = None;
                        if dc.pending {
                            // a draft only you have seen goes without asking
                            delete(s, &dc.id, kind);
                        } else {
                            s.pr.menu.confirm = Some((dc.id.clone(), kind));
                        }
                    },
                ));
            }
            items
        },
    ))
}

/// A row button with a 14 px icon; `hover` is the hover colour.
fn item(id: &str, what: &str, glyph: Icon, label: &str, hover: rune::Color) -> El {
    let th = t();
    row()
        .key(format!("cm/{id}/{what}"))
        .role("menuitem")
        .focusable(true)
        .label(label)
        .w_full()
        .gap(8.0)
        .items_center()
        .radius(th.radius(Radius::Xl))
        .px(10.0)
        .py(6.0)
        .hover_group()
        .hover(th.subtle)
        .child(icon(glyph, 14.0, th.muted).group_color(hover))
        .child(text(label.to_string()).font(ty::UI).color(th.muted).group_color(hover))
}

/// The confirmation over the page while a posted comment waits for it (mounted with the ReviewCard).
pub fn confirm_dialog(s: &AppState) -> Option<[El; 2]> {
    let (id, kind) = s.pr.menu.confirm.clone()?;
    let th = t();
    let look = Look::default();
    let ok = Look {
        variant: Variant::Solid,
        ..look
    };
    let card = col()
        .padding(16.0)
        .child(
            text("Delete this comment? This can't be undone.")
                .font(ty::ROW)
                .color(th.fg)
                .wrap(),
        )
        .child(
            row()
                .mt(16.0)
                .justify_end()
                .gap(8.0)
                .child(
                    button(look)
                        .key("cm-confirm/cancel")
                        .child(look.label("Cancel"))
                        .on_press(|s: &mut AppState| s.pr.menu.confirm = None),
                )
                .child(
                    button(ok)
                        .key("cm-confirm/ok")
                        .child(ok.label("OK"))
                        .on_press(move |s: &mut AppState| {
                            s.pr.menu.confirm = None;
                            delete(s, &id, kind);
                        }),
                ),
        );
    Some(dialog("cm-confirm", None, 320.0, card, |s| s.pr.menu.confirm = None))
}

/// §7.10 step 3.
fn delete(s: &mut AppState, id: &str, kind: CommentPlace) {
    let Some((repo, number)) = target(s) else { return };
    s.pr.menu.deleting.insert(
        id.to_string(),
        Deleting {
            busy: true,
            failure: String::new(),
        },
    );
    let b = s.shell.bridge().clone();
    let (gh_id, key) = (id.to_string(), id.to_string());
    write(
        &b,
        async move { sloppy_gh::remove_comment(Path::new(&repo), number, &gh_id, kind).await },
        move |s, _, r| {
            let st = s.pr.menu.deleting.entry(key).or_default();
            st.busy = false;
            if let Err(e) = r {
                st.failure = e;
            }
        },
    );
}
