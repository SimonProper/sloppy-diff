//! owner: D4-WP6 — 40 §7.4: SavedGuides
//! The age and the delete button share one grid cell: hovering the row swaps them. Rune's group styles
//! follow hover only, so focusing a row doesn't swap them, and the button losing focus doesn't disarm it
//! (no focus-out hook; pointer leave still disarms).

use rune::{Color, El, Span, TextStyle, Tx, col, el, rich, row, text};
use sloppy_core::types::{GuideListing, repo_name};

use super::job::Action;
use crate::AppState;
use crate::bridge::Bridge;
use crate::nav::{Location, Route};
use crate::ui::shell::pickers::ago;
use crate::ui::shell::{Nav, invalidate_all};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{Icon, icon, t, ty};

pub struct SavedGuidesProps<'a> {
    pub guides: &'a [GuideListing],
    /// this repo's guides come first
    pub repo: &'a str,
    pub on_navigate: Action,
}

/// `AppState.guide.saved`: deleting, confirming (armed row), failure (40 §7.4).
#[derive(Default)]
pub struct SavedState {
    /// the row being deleted (`repo\0start\0stop`)
    pub deleting: Option<String>,
    /// the armed row
    pub confirming: Option<String>,
    pub failure: String,
}

fn id(g: &GuideListing) -> String {
    format!("{}\0{}\0{}", g.repo, g.start, g.stop)
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

pub fn saved_guides(s: &AppState, b: &Bridge<AppState>, p: SavedGuidesProps) -> El {
    let t = t();
    let st = &s.guide.saved;
    let (here, there): (Vec<&GuideListing>, Vec<_>) = p.guides.iter().partition(|g| g.repo == p.repo);
    let mut list = col().role("list");
    for g in here.into_iter().chain(there) {
        list = list.child(guide_row(b, &p, st, g));
    }
    if !st.failure.is_empty() {
        list = list.child(
            row()
                .gap(6.0)
                .items_center()
                .px(8.0)
                .pt(6.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(t.del).a11y_hidden())
                .child(text(st.failure.clone()).font(ty::SMALL).color(t.del).wrap_anywhere()),
        );
    }
    list
}

fn guide_row(b: &Bridge<AppState>, p: &SavedGuidesProps, st: &SavedState, g: &GuideListing) -> El {
    let t = t();
    let key = id(g);
    let el_key = format!("saved-guide/{}/{}..{}", g.repo, g.start, g.stop);
    let armed = st.confirming.as_deref() == Some(key.as_str());

    // the meta line: `<repo> · ` (muted, other repos only), mono range, sections
    let repo = if g.repo == p.repo {
        String::new()
    } else {
        format!("{} · ", repo_name(&g.repo))
    };
    let range = format!("{}..{}", short(&g.start), short(&g.stop));
    let meta = format!("{repo}{range} · {} sections", g.sections);
    let spans = vec![
        Span::new(0, repo.len()).color(t.muted),
        Span::new(repo.len(), repo.len() + range.len()).mono(),
    ];
    let link = {
        let (b, on_navigate, g) = (b.clone(), p.on_navigate.clone(), g.clone());
        row()
            .key(format!("{el_key}/link"))
            .role("link")
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .gap(10.0)
            .items_center()
            .pl(8.0)
            .pr(8.0)
            .py(6.0)
            .help(format!(
                "{}\nCreated {}",
                g.title,
                sloppy_core::js::locale_date_string(&g.created_at)
            ))
            .child(icon(Icon::Sparkle, 14.0, t.accent))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(text(g.title.clone()).font(ty::ROW).color(t.fg).truncate())
                    .child(rich(meta, spans).font(ty::META).color(t.faint).truncate()),
            )
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                let mut to = Location::new(Route::Diff);
                for (k, v) in [("repo", &g.repo), ("from", &g.start), ("to", &g.stop)] {
                    to.set(k, v);
                }
                to.set("view", "guide");
                s.shell.navigate(to, Nav::default(), &b, tx);
                on_navigate(s, tx);
            })
    };

    let age = text(ago(&g.created_at))
        .font(ty::META.features(ty::TNUM))
        .color(t.faint)
        .pr(4.0)
        .grid_cell(0);
    let age = if armed {
        age.opacity(0.0)
    } else {
        age.group_opacity(1.0, 0.0)
    };

    let busy = st.deleting.is_some();
    let mut delete = row()
        .key(format!("{el_key}/delete"))
        .role("button")
        .focusable(!busy)
        .h(24.0)
        .center()
        .radius(t.radius(Radius::Md))
        .grid_cell(0);
    delete = if armed {
        delete
            .px(8.0)
            .fill(t.del)
            .help("Click again to delete")
            .label(format!("Confirm deleting {}", g.title))
            .child(
                text("Delete")
                    .font(TextStyle {
                        weight: 500.0,
                        ..ty::META
                    })
                    .color(Color::WHITE),
            )
    } else {
        delete
            .w(24.0)
            .hover_group()
            .help("Delete guide")
            .label(format!("Delete {}", g.title))
            .child(icon(Icon::Trash, 14.0, t.faint).group_color(t.del))
    };
    if busy {
        delete = delete.disabled(true);
    } else {
        let (b, key, g) = (b.clone(), key.clone(), g.clone());
        delete = delete.on_press(move |s: &mut AppState| remove(s, &b, &key, &g));
    }
    // unarmed, the button shows only while the row is hovered
    let delete = if armed {
        delete
    } else {
        el().grid_cell(0).group_opacity(0.0, 1.0).child(delete)
    };

    let mut out = row()
        .key(el_key)
        .role("listitem")
        .items_center()
        .radius(t.radius(Radius::Lg))
        .hover(t.subtle)
        .hover_group()
        .child(link)
        .child(el().equal_columns(1).mr(4.0).child(age).child(delete));
    if st.deleting.as_deref() == Some(key.as_str()) {
        out = out.opacity(0.5);
    }
    // leaving disarms
    out.on_hover_change(move |s: &mut AppState, hovered, _: &mut Tx| {
        if !hovered && s.guide.saved.confirming.as_deref() == Some(key.as_str()) {
            s.guide.saved.confirming = None;
        }
    })
}

/// The first press arms the row; the second deletes, then waits for `invalidate_all`.
fn remove(s: &mut AppState, b: &Bridge<AppState>, key: &str, g: &GuideListing) {
    let st = &mut s.guide.saved;
    if st.confirming.as_deref() != Some(key) {
        st.confirming = Some(key.to_owned());
        return;
    }
    st.deleting = Some(key.to_owned());
    st.failure.clear();
    let (repo, start, stop, reload) = (g.repo.clone(), g.start.clone(), g.stop.clone(), b.clone());
    b.command(
        async move { sloppy_ai::delete_saved_guide(&repo, &start, &stop).await },
        move |s, _, r| {
            let done = match r {
                Ok(()) => Some(invalidate_all(s, &reload)),
                Err(e) => {
                    s.guide.saved.failure = e.to_string();
                    None
                }
            };
            reload.command(
                async move {
                    if let Some(done) = done {
                        let _ = done.await;
                    }
                    Ok(())
                },
                |s, _, _: sloppy_core::Result<()>| {
                    let st = &mut s.guide.saved;
                    (st.deleting, st.confirming) = (None, None);
                },
            );
        },
    );
}
