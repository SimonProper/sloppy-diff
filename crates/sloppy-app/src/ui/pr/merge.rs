//! owner: D7-WP7 — 70 §7.6: MergePanel

use std::rc::Rc;

use rune::{Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, text, text_input};
use sloppy_core::types::{MergeMethod, MergeOptions, MergeState, PullRequest};

use super::skeleton::card;
use super::state::{repo, write};
use crate::AppState;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{Icon, icon};
use crate::ui::visual::primitives::auto_grow;
use crate::ui::visual::primitives::button::{Look, Size, Variant, button, disabled};
use crate::ui::visual::primitives::segmented::{Opt, Segmented, segmented};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

/// Created when the panel opens; a background reload keeps it as typed.
pub struct MergeForm {
    pub method: MergeMethod,
    pub headline: TextEdit,
    pub body: TextEdit,
    pub delete_branch: bool,
    /// `Updating…` or `Merging…`; replaces the buttons while set
    pub busy: Option<&'static str>,
    pub failure: String,
}

impl MergeForm {
    pub fn new(pr: &PullRequest) -> Self {
        let method = pr.merge_methods.first().copied().unwrap_or(MergeMethod::Merge);
        let (headline, body) = defaults(pr, method);
        MergeForm {
            method,
            headline: TextEdit::new(headline),
            body: TextEdit::new(body),
            delete_branch: true,
            busy: None,
            failure: String::new(),
        }
    }
}

#[derive(Default)]
pub struct MergeUi {
    /// Some while the panel is open (`merging`)
    pub form: Option<MergeForm>,
}

/// A method's commit headline and body.
pub fn defaults(pr: &PullRequest, method: MergeMethod) -> (String, String) {
    match method {
        MergeMethod::Squash => (format!("{} (#{})", pr.title, pr.number), pr.body.clone()),
        MergeMethod::Merge | MergeMethod::Rebase => {
            let owner = if pr.head_owner.is_empty() {
                String::new()
            } else {
                format!("{}:", pr.head_owner)
            };
            (
                format!("Merge pull request #{} from {owner}{}", pr.number, pr.head_ref_name),
                pr.title.clone(),
            )
        }
    }
}

/// Why it can't merge yet, from `merge_state`.
pub fn blocked(state: MergeState) -> Option<&'static str> {
    Some(match state {
        MergeState::Behind => "The base has moved on, update the branch first",
        MergeState::Blocked => "Required reviews or checks aren’t met yet",
        MergeState::Dirty => "It conflicts with the base, resolve that first",
        MergeState::Draft => "It’s a draft",
        MergeState::Unknown => "GitHub is still working out whether it merges",
        _ => return None,
    })
}

fn label(m: MergeMethod) -> &'static str {
    match m {
        MergeMethod::Squash => "Squash",
        MergeMethod::Merge => "Merge commit",
        MergeMethod::Rebase => "Rebase",
    }
}

fn verb(m: MergeMethod) -> &'static str {
    match m {
        MergeMethod::Squash => "Squash and merge",
        MergeMethod::Merge => "Create merge commit",
        MergeMethod::Rebase => "Rebase and merge",
    }
}

fn form(s: &mut AppState) -> Option<&mut MergeForm> {
    s.pr.merge.form.as_mut()
}

/// The method shown: the form's while GitHub still allows it, else the first allowed one.
fn method(f: &MergeForm, pr: &PullRequest) -> MergeMethod {
    if pr.merge_methods.contains(&f.method) {
        f.method
    } else {
        pr.merge_methods.first().copied().unwrap_or(MergeMethod::Merge)
    }
}

/// Runs the merge (or the branch update); a merge closes the panel first on success, then refreshes.
fn submit(s: &mut AppState, pr: &PullRequest, merge: bool) {
    let Some(f) = form(s) else { return };
    let m = method(f, pr);
    f.busy = Some(if merge { "Merging…" } else { "Updating…" });
    f.failure.clear();
    let options = MergeOptions {
        method: m,
        head: pr.head_ref_oid.clone(),
        headline: (m != MergeMethod::Rebase).then(|| f.headline.text.clone()),
        body: (m != MergeMethod::Rebase).then(|| f.body.text.clone()),
        delete_branch: pr.branch_to_delete.clone().filter(|_| f.delete_branch),
    };
    let (root, n, id, head) = (repo(s), pr.number, pr.id.clone(), pr.head_ref_oid.clone());
    if merge {
        // on success the panel closes before the refresh, so close it from the write's own result
        let b = s.shell.bridge().clone();
        let b2 = b.clone();
        b.command(
            async move { sloppy_gh::merge_pr(&root, n, &id, options).await },
            move |s, _, r| match r {
                Ok(()) => {
                    s.pr.merge.form = None;
                    drop(super::fresh::refresh(s, &b2));
                }
                Err(e) => settle(s, Err(sloppy_core::error_message(&e))),
            },
        );
    } else {
        write(
            s,
            async move { sloppy_gh::update_pr_branch(&root, n, &id, &head).await },
            |s, _, r| settle(s, r),
        );
    }
}

fn settle(s: &mut AppState, r: Result<(), String>) {
    if let Some(f) = form(s) {
        f.busy = None;
        if let Err(e) = r {
            f.failure = e;
        }
    }
}

pub fn merge_panel(s: &AppState, _cx: &mut Cx<AppState>, pr: &PullRequest) -> El {
    let t = t();
    let Some(f) = s.pr.merge.form.as_ref() else {
        return rune::el();
    };
    let m = method(f, pr);

    let mut row1 = row().flex_wrap().gaps(8.0, 12.0).center_y().child(
        row()
            .gap(8.0)
            .center_y()
            .min_w(0.0)
            .child(
                text("Merge")
                    .font(TextStyle {
                        weight: 500.0,
                        ..ty::UI
                    })
                    .color(t.fg),
            )
            .child(
                text(format!("{} ← {}", pr.base_ref_name, pr.head_ref_name))
                    .font(ty::META.mono())
                    .color(t.faint)
                    .truncate()
                    .min_w(0.0),
            ),
    );
    if pr.merge_methods.len() > 1 {
        let options = pr
            .merge_methods
            .iter()
            .map(|&v| Opt {
                value: v,
                label: label(v).into(),
                title: None,
            })
            .collect();
        let p = pr.clone();
        let mut seg = Segmented::new(
            options,
            m,
            Rc::new(move |s: &mut AppState, _: &mut Tx, v: MergeMethod| {
                if let Some(f) = form(s) {
                    let (h, b) = defaults(&p, v);
                    f.method = v;
                    f.headline = TextEdit::new(h);
                    f.body = TextEdit::new(b);
                }
            }),
        );
        seg.size = Size::Sm;
        seg.text = Size::Sm;
        seg.label = Some("Merge method".into());
        row1 = row1.child(row().grow(1.0).justify_end().child(segmented(seg)));
    }

    let mut panel = card().key("pr-merge-panel").padding(20.0).child(row1);
    if m == MergeMethod::Rebase {
        panel = panel.child(
            text(format!(
                "Each commit goes onto {} as it is, without a merge commit.",
                pr.base_ref_name
            ))
            .font(TextStyle::new(13.0, 400.0).lh(13.0 * 1.5))
            .color(t.muted)
            .wrap()
            .mt(16.0),
        );
    } else {
        let headline = text_input(
            &f.headline,
            TextStyle::new(15.0, 600.0).tracking(-15.0 * 0.025).lh(15.0 * 1.375),
        )
        .key("pr-merge-headline#field")
        .label("Commit title")
        .placeholder("Commit title", t.faint)
        .w_full()
        .on_edit(|s: &mut AppState| &mut s.pr.merge.form.as_mut().expect("the panel is open").headline)
        // ↵ is swallowed: it stays one line that wraps
        .on_input_key(|_: &mut AppState, ev: &KeyEvent, _: &mut Tx| ev.key == Key::Enter);
        let body = text_input(&f.body, TextStyle::new(13.0, 400.0).lh(13.0 * 1.625))
            .key("pr-merge-body#field")
            .label("Commit description")
            .placeholder("Add a description…", t.faint)
            .w_full()
            .on_edit(|s: &mut AppState| &mut s.pr.merge.form.as_mut().expect("the panel is open").body);
        panel = panel
            .child(col().mt(16.0).child(auto_grow(
                "pr-merge-headline#field",
                headline,
                15.0 * 1.375,
                6.0 * 15.0 * 1.375,
            )))
            .child(col().mt(8.0).child(auto_grow(
                "pr-merge-body#field",
                body,
                13.0 * 1.625,
                20.0 * 13.0 * 1.625,
            )));
    }

    let mut foot = row().mt(16.0).min_h(24.0).flex_wrap().gaps(8.0, 12.0).center_y();
    if let Some(branch) = &pr.branch_to_delete {
        let on = f.delete_branch;
        let mut mark = row()
            .size(14.0, 14.0)
            .center()
            .radius(t.radius(Radius::Xs))
            .border(1.0, if on { t.accent } else { t.line })
            .fill(if on { t.accent } else { t.surface });
        if on {
            mark = mark.child(icon(Icon::Check, 12.0, t.surface));
        }
        let all = format!("Delete {branch}");
        foot = foot.child(
            row()
                .key("pr-merge-delete")
                .role("checkbox")
                .checked(on)
                .label(all.clone())
                .focusable(true)
                .gap(6.0)
                .center_y()
                .child(mark)
                .child(
                    rune::rich(
                        all,
                        vec![rune::Span::new(7, 7 + branch.len()).mono().size(11.0).color(t.fg)],
                    )
                    .font(ty::UI)
                    .color(t.muted),
                )
                .on_press(|s: &mut AppState| {
                    if let Some(f) = form(s) {
                        f.delete_branch = !f.delete_branch;
                    }
                }),
        );
    }
    let stop = blocked(pr.merge_state);
    let message = if !f.failure.is_empty() {
        Some((f.failure.clone(), t.del))
    } else if let Some(b) = stop {
        Some((b.to_owned(), t.r#mod))
    } else if pr.merge_state == MergeState::Unstable {
        Some(("Some checks are failing, none of them required".to_owned(), t.r#mod))
    } else {
        None
    };
    if let Some((m, c)) = message {
        foot = foot.child(text(m).font(ty::SMALL).color(c).wrap().min_w(0.0));
    }
    let mut right = row().grow(1.0).justify_end().gap(8.0).center_y();
    if let Some(busy) = f.busy {
        right = right.child(text(busy).font(ty::SMALL).color(t.faint));
    } else {
        right = right.child(
            row()
                .key("pr-merge-cancel")
                .role("button")
                .focusable(true)
                .px(4.0)
                .hover_group()
                .child(text("Cancel").font(ty::UI).color(t.muted).group_color(t.fg))
                .on_press(|s: &mut AppState| s.pr.merge.form = None),
        );
        if pr.merge_state == MergeState::Behind && (pr.can_update_branch || pr.can_merge) {
            let look = Look {
                size: Size::Sm,
                ..Look::default()
            };
            let p = pr.clone();
            right = right.child(
                button(look)
                    .key("pr-merge-update")
                    .child(look.label("Update branch"))
                    .on_press_tx(move |s: &mut AppState, _: &mut Tx| submit(s, &p, false)),
            );
        }
        let look = Look {
            variant: Variant::Solid,
            size: Size::Sm,
            ..Look::default()
        };
        let p = pr.clone();
        right = right.child(disabled(
            button(look).key("pr-merge-go").child(look.label(verb(m))).on_press_tx(
                move |s: &mut AppState, _: &mut Tx| {
                    // `disabled` only greys it out
                    if blocked(p.merge_state).is_none() {
                        submit(s, &p, true);
                    }
                },
            ),
            stop.is_some(),
        ));
    }
    panel.child(foot.child(right))
}
