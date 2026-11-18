//! owner: D7-WP7 — 70 §7.5: PrActions

use std::rc::Rc;

use rune::{Color, Cx, El, Tx, row, text};
use sloppy_core::types::{PrChange, PrState, PullRequest};

use super::merge::MergeForm;
use super::state::{repo, write};
use crate::AppState;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::Icon;
use crate::ui::visual::primitives::button::{Look, Size, Variant, button};
use crate::ui::visual::primitives::popover::{PopoverAlign, PopoverProps, popover, popover_panel};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

#[derive(Default)]
pub struct ActionsUi {
    /// the More menu is open
    pub menu: bool,
    /// e.g. `Closing…`; replaces every button while set
    pub busy: Option<&'static str>,
    pub failure: String,
}

/// What a More item or the main button runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Change(PrChange),
    UpdateBranch,
}

/// `run(doing, task)`: close the menu, show `doing`, write, refresh; an error is kept as `failure`.
pub fn run(s: &mut AppState, pr: &PullRequest, doing: &'static str, task: Task) {
    let a = &mut s.pr.actions;
    a.menu = false;
    a.busy = Some(doing);
    a.failure.clear();
    let (root, n, id, head) = (repo(s), pr.number, pr.id.clone(), pr.head_ref_oid.clone());
    write(
        s,
        async move {
            match task {
                Task::Change(c) => sloppy_gh::change_pr(&root, n, &id, c).await,
                Task::UpdateBranch => sloppy_gh::update_pr_branch(&root, n, &id, &head).await,
            }
        },
        |s, _, r| {
            let a = &mut s.pr.actions;
            a.busy = None;
            if let Err(e) = r {
                a.failure = e;
            }
        },
    );
}

/// The More menu's items: `(label, busy text, task, hover colour is del)`, in order (§7.5 table).
pub fn more_items(pr: &PullRequest) -> Vec<(&'static str, &'static str, Task, bool)> {
    let open = pr.state == PrState::Open;
    let mut out = Vec::new();
    if updatable(pr) {
        out.push(("Update branch", "Updating…", Task::UpdateBranch, false));
    }
    if open && !pr.is_draft && pr.can_edit {
        out.push(("Convert to draft", "Converting…", Task::Change(PrChange::Draft), false));
    }
    if open && pr.can_edit {
        out.push(("Close pull request", "Closing…", Task::Change(PrChange::Close), true));
    } else if pr.state == PrState::Closed && pr.can_edit {
        out.push((
            "Reopen pull request",
            "Reopening…",
            Task::Change(PrChange::Reopen),
            false,
        ));
    }
    out
}

fn updatable(pr: &PullRequest) -> bool {
    pr.state == PrState::Open && pr.can_update_branch && pr.behind.is_some_and(|b| b > 0)
}

pub fn pr_actions(s: &AppState, _cx: &mut Cx<AppState>, pr: &PullRequest) -> El {
    let t = t();
    let a = &s.pr.actions;
    let mut out = row().key("pr-actions").min_w(0.0).gap(8.0).center_y();
    if !a.failure.is_empty() {
        out = out.child(
            text(a.failure.clone())
                .font(ty::SMALL)
                .color(t.del)
                .truncate()
                .min_w(0.0)
                .help(a.failure.clone()),
        );
    }
    if let Some(busy) = a.busy {
        return out.child(text(busy).font(ty::SMALL).color(t.faint));
    }
    let open = pr.state == PrState::Open;
    if open && pr.is_draft && pr.can_edit {
        let look = Look {
            variant: Variant::Solid,
            size: Size::Sm,
            ..Look::default()
        };
        let pr = pr.clone();
        out = out.child(
            button(look)
                .key("pr-ready")
                .child(look.label("Ready for review"))
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| {
                    run(s, &pr, "Marking ready…", Task::Change(PrChange::Ready))
                }),
        );
    } else if open && pr.can_merge && pr.stack.is_some() {
        // GitHub refuses the plain merge for a stacked pull request: a stack lands through its own merge, the
        // layers below going with it, and that isn't built here yet
        out = out.child(
            text("Merges with its stack, on GitHub")
                .key("pr-merge-stacked")
                .font(ty::SMALL)
                .color(t.muted)
                .help("A stacked pull request merges together with the layers below it: on GitHub, or with gh stack merge"),
        );
    } else if open && pr.can_merge && !pr.merge_methods.is_empty() {
        let merging = s.pr.merge.form.is_some();
        let look = Look {
            variant: if merging { Variant::Outline } else { Variant::Solid },
            size: Size::Sm,
            pressed: merging,
            ..Look::default()
        };
        let pr = pr.clone();
        out = out.child(
            button(look)
                .key("pr-merge")
                .expanded(merging)
                .child(look.label("Merge"))
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| {
                    let f = &mut s.pr.merge.form;
                    *f = if f.is_some() { None } else { Some(MergeForm::new(&pr)) };
                }),
        );
    }
    let items = more_items(pr);
    if (pr.can_edit && pr.state != PrState::Merged) || updatable(pr) {
        let mut p = PopoverProps::new(
            "pr-more",
            a.menu,
            Rc::new(|s: &mut AppState, _: &mut Tx, open: bool| s.pr.actions.menu = open),
        );
        p.align = PopoverAlign::End;
        p.offset = 6.0;
        p.panel = popover_panel().w(176.0).padding(4.0);
        let pr = pr.clone();
        let (surface, muted, fg, del) = (t.surface, t.muted, t.fg, t.del);
        out = out.child(popover(
            p,
            move |_| {
                rune::row()
                    .size(20.0, 20.0)
                    .center()
                    .radius(10.0)
                    .hover_group()
                    .hover(surface)
                    .role("button")
                    .focusable(true)
                    .label("More")
                    .child(crate::ui::visual::icons::icon(Icon::More, 12.0, muted).group_color(fg))
            },
            move || {
                let mut list = rune::col();
                for (label, doing, task, is_del) in items {
                    let pr = pr.clone();
                    list = list.child(
                        row_button(label, if is_del { del } else { fg })
                            .key(format!("pr-more/{label}"))
                            .on_press_tx(move |s: &mut AppState, _: &mut Tx| run(s, &pr, doing, task)),
                    );
                }
                list
            },
        ));
    }
    out
}

/// 70 §7.0 row button: full width, r-xl, px 10, py 6, 12px muted, hover fill subtle (and `hover` text).
fn row_button(label: &str, hover: Color) -> El {
    let t = t();
    row()
        .role("button")
        .focusable(true)
        .w_full()
        .radius(t.radius(Radius::Xl))
        .px(10.0)
        .py(6.0)
        .hover_group()
        .hover(t.subtle)
        .child(text(label.to_owned()).font(ty::UI).color(t.muted).group_color(hover))
}
