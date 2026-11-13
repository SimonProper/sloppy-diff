//! owner: D1-WP7 — 10 §6.11 R108, §7.9: CommitList

use std::rc::Rc;

use rune::{El, Key, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use sloppy_core::types::Commit;

use super::{SMALL_10_5, ago, rule};
use crate::AppState;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{Icon, Look, Size, Variant, button, icon, t, ty};

/// One CommitList's state (filter, shift-click anchor).
#[derive(Default)]
pub struct CommitListState {
    /// the search field; `query.text` is the query
    pub(crate) query: TextEdit,
    pub(crate) anchor: Option<String>,
    /// what the last auto-reveal was for: (row sha, filter, commit count)
    pub(crate) revealed: Option<(String, String, usize)>,
}

pub struct CommitListProps {
    pub commits: Vec<Commit>,
    pub first: Option<String>,
    pub last: Option<String>,
    /// the branch named in the header (` on {name}`)
    pub name: Option<String>,
    /// default true
    pub can_show_all: bool,
    pub fill: bool,
    /// (first, last); (None, None) = show all
    pub on_select: Rc<dyn Fn(&mut AppState, &mut Tx, Option<String>, Option<String>)>,
}

type OnSelect = Rc<dyn Fn(&mut AppState, &mut Tx, Option<String>, Option<String>)>;

/// D1-R108: the original index of every commit matching the filter.
pub(crate) fn matching(commits: &[Commit], query: &str) -> Vec<usize> {
    let filter = query.trim().to_lowercase();
    (0..commits.len())
        .filter(|&i| {
            filter.is_empty()
                || format!("{} {}", commits[i].subject, commits[i].sha)
                    .to_lowercase()
                    .contains(&filter)
        })
        .collect()
}

/// D1-R108: the selected span's original indices `(first, last)`; Some = narrowed. A `last`
/// that isn't found is -1, so nothing is selected (findIndex).
pub(crate) fn span(commits: &[Commit], first: Option<&str>, last: Option<&str>) -> Option<(usize, isize)> {
    let at = |sha: Option<&str>| sha.and_then(|s| commits.iter().position(|c| c.sha == s));
    at(first).map(|f| (f, at(last).map_or(-1, |l| l as isize)))
}

/// D1-R108 click: the new anchor and what to select.
pub(crate) fn click(
    anchor: Option<&str>,
    first: Option<&str>,
    last: Option<&str>,
    sha: &str,
    shift: bool,
    can_show_all: bool,
) -> (Option<String>, (Option<String>, Option<String>)) {
    let current = anchor.filter(|a| Some(*a) == first || Some(*a) == last);
    let from = current.or(first);
    if let (true, Some(from)) = (shift, from) {
        return (anchor.map(str::to_owned), (Some(from.to_owned()), Some(sha.to_owned())));
    }
    if first == Some(sha) && last == Some(sha) && can_show_all {
        (None, (None, None))
    } else {
        (Some(sha.to_owned()), (Some(sha.to_owned()), Some(sha.to_owned())))
    }
}

fn state<'a>(s: &'a mut AppState, id: &str) -> &'a mut CommitListState {
    s.shell.pickers.commit_lists.entry(id.to_owned()).or_default()
}

pub fn commit_list(s: &AppState, id: &str, p: CommitListProps) -> El {
    let t = t();
    let fallback = CommitListState::default();
    let st = s.shell.pickers.commit_lists.get(id).unwrap_or(&fallback);
    let key = format!("commit-list/{id}");
    let list_key = format!("{key}/list");
    let filter = st.query.text.trim().to_lowercase();
    let shown = matching(&p.commits, &st.query.text);
    let selected_span = span(&p.commits, p.first.as_deref(), p.last.as_deref());
    let narrowed = selected_span.is_some();
    let eyebrow = |s: &str| text(s).font(ty::EYEBROW).color(t.faint);

    // gives way in a narrow sidebar (the old <p> wrapped): the branch name truncates
    let mut title = row()
        .shrink()
        .center_y()
        .gap(4.0)
        .child(eyebrow(&format!("COMMITS · {}", p.commits.len())));
    if let Some(name) = &p.name {
        title = title
            .child(
                text("on")
                    .font(TextStyle {
                        weight: 400.0,
                        ..ty::EYEBROW
                    })
                    .color(t.faint),
            )
            .child(
                text(name.clone())
                    .font(ty::EYEBROW.mono())
                    .color(t.faint)
                    .truncate()
                    .shrink(),
            );
    }
    let mut header = row().px(16.0).pt(4.0).pb(6.0).justify_between().center_y().child(title);
    if narrowed && p.can_show_all {
        let (id, on_select) = (id.to_owned(), p.on_select.clone());
        header = header.child(
            text("Show all")
                .font(ty::META)
                .color(t.accent)
                .key(format!("{key}/show-all"))
                .role("button")
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    state(s, &id).anchor = None;
                    on_select(s, tx, None, None);
                }),
        );
    }

    let search = search_box(id, &key, st);
    let mut search_col = col().px(12.0).pt(4.0).pb(8.0).child(search);
    if !filter.is_empty() {
        search_col = search_col.child(
            text(format!("Showing {} of {} commits", shown.len(), p.commits.len()))
                .font(SMALL_10_5)
                .color(t.faint)
                .role("status")
                .px(4.0)
                .pt(6.0),
        );
    }

    let mut list = col()
        .key(list_key.clone())
        .px(8.0)
        .scroll(ScrollSpec { stick_bottom: false });
    list = if p.fill {
        list.grow(1.0).min_h(0.0)
    } else {
        list.max_h(256.0)
    };
    if shown.is_empty() {
        let mut note = col().px(8.0).py(12.0);
        note = if filter.is_empty() {
            note.child(text("No commits on this branch yet").font(ty::UI).color(t.muted))
        } else {
            note.child(
                text(format!("No commits match “{}”.", st.query.text))
                    .font(ty::UI)
                    .color(t.muted)
                    .wrap_anywhere(),
            )
            .child(
                text("Try a commit subject or short SHA.")
                    .font(ty::META)
                    .color(t.faint)
                    .mt(4.0),
            )
        };
        list = list.child(note);
    }
    let target = p.last.clone().or(p.first.clone());
    let reveal = target.clone().map(|sha| (sha, filter.clone(), p.commits.len()));
    for i in shown {
        let c = &p.commits[i];
        let selected = selected_span.is_some_and(|(f, l)| f <= i && i as isize <= l);
        let mut r = commit_row(&list_key, i, c, selected, narrowed);
        let (press_id, sha, on_select, first, last) = (
            id.to_owned(),
            c.sha.clone(),
            p.on_select.clone(),
            p.first.clone(),
            p.last.clone(),
        );
        let can_show_all = p.can_show_all;
        r = r.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            let st = state(s, &press_id);
            let (anchor, (f, l)) = click(
                st.anchor.as_deref(),
                first.as_deref(),
                last.as_deref(),
                &sha,
                tx.mods().shift,
                can_show_all,
            );
            st.anchor = anchor;
            on_select(s, tx, f, l);
        });
        if target.as_deref() == Some(c.sha.as_str()) {
            // whenever the shown rows or the selection change, reveal the row in this list only
            let (id, list_key, row_key, reveal) = (
                id.to_owned(),
                list_key.clone(),
                format!("{list_key}/{i}"),
                reveal.clone(),
            );
            r = r.child(el().size(0.0, 0.0).absolute(0.0, 0.0).on_layout_tx(
                move |s: &mut AppState, _, tx: &mut Tx| {
                    let st = state(s, &id);
                    if st.revealed == reveal {
                        tx.live_only();
                    } else {
                        st.revealed = reveal.clone();
                        tx.scroll_into_view_in(list_key.clone(), row_key.clone());
                    }
                },
            ));
        }
        list = list.child(r);
    }

    let mut out = col().key(key).py(8.0);
    out = if p.fill { out.grow(1.0).min_h(0.0) } else { out };
    out = out.child(header).child(search_col).child(list);
    if p.commits.len() > 1 {
        out = out.child(
            text("Click to see one commit, shift-click to select a span")
                .font(SMALL_10_5)
                .color(t.faint)
                .px(16.0)
                .pt(6.0),
        );
    }
    if !p.fill {
        out = col().child(out).child(rule());
    }
    out
}

/// The search box: icon, field, clear button.
fn search_box(id: &str, key: &str, st: &CommitListState) -> El {
    let t = t();
    let focused = st.query.focused;
    let (edit_id, key_id) = (id.to_owned(), id.to_owned());
    let field = text_input(&st.query, ty::UI)
        .single_line()
        .key(format!("{key}/search#field"))
        .label("Find a commit by subject or SHA")
        .placeholder("Find commit…", t.faint)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(move |s: &mut AppState| &mut state(s, &edit_id).query)
        .on_input_key(move |s: &mut AppState, ev, _: &mut Tx| {
            let q = &mut state(s, &key_id).query;
            // Escape clears a query (not mid-composition) and goes no further
            if ev.key == Key::Escape && q.preedit.is_none() && !q.text.is_empty() {
                q.replace_text("");
                return true;
            }
            false
        });
    let mut b = row()
        .h(32.0)
        .radius(t.radius(Radius::Full))
        .border(1.0, if focused { t.muted } else { t.line })
        .fill(t.canvas)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .child(icon(Icon::Search, 12.0, t.faint))
        .child(field);
    if !st.query.text.is_empty() {
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Xs,
            icon: true,
            ..Look::default()
        };
        let id = id.to_owned();
        b = b.child(
            button(look)
                .key(format!("{key}/clear"))
                .label("Clear commit search")
                .child(look.icon(Icon::Close, 12.0))
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| {
                    let q = &mut state(s, &id).query;
                    q.replace_text("");
                    q.focused = true;
                }),
        );
    }
    b
}

fn commit_row(list_key: &str, i: usize, c: &Commit, selected: bool, narrowed: bool) -> El {
    let t = t();
    let num = SMALL_10_5.features(ty::TNUM);
    let mut r = row()
        .key(format!("{list_key}/{i}"))
        .role("button")
        .w_full()
        .gap(8.0)
        .px(8.0)
        .py(4.0)
        .radius(t.radius(Radius::Calc {
            base: Box::new(Radius::Xxl),
            minus: 8.0,
        }))
        .help(format!("{}\n{} · {}", c.subject, c.author, c.sha))
        .child(
            row()
                .w(16.0)
                .justify_end()
                .child(text((i + 1).to_string()).font(num).color(t.faint)),
        );
    let subject = if selected {
        col()
            .grow(1.0)
            .min_w(0.0)
            .child(
                text(c.subject.clone())
                    .font(ty::UI.lh(12.0 * 1.375))
                    .color(t.fg)
                    .max_lines(2),
            )
            .child(
                text(c.sha.chars().take(7).collect::<String>())
                    .font(SMALL_10_5.mono())
                    .color(t.faint)
                    .mt(2.0),
            )
    } else {
        col()
            .grow(1.0)
            .min_w(0.0)
            .child(text(c.subject.clone()).font(ty::UI).color(t.fg).truncate())
    };
    r = r.child(subject).child(text(ago(&c.date)).font(num).color(t.faint));
    if selected {
        r.items_start().fill(alpha(t.accent, 8.0)).child(
            el().absolute(0.0, 4.0)
                .w(2.0)
                .pin(None, Some(4.0), None, Some(4.0))
                .radius(t.radius(Radius::Full))
                .fill(t.accent),
        )
    } else {
        let r = r.center_y().hover(t.subtle);
        if narrowed { r.opacity(0.55) } else { r }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commits(n: usize) -> Vec<Commit> {
        (0..n)
            .map(|i| Commit {
                sha: format!("{i}{i}{i}{i}{i}{i}{i}aaa"),
                subject: format!("Subject {i}"),
                author: "Ann".into(),
                date: String::new(),
                refs: Vec::new(),
                parents: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn filter_keeps_original_indices() {
        let c = commits(4);
        assert_eq!(matching(&c, ""), [0, 1, 2, 3]);
        assert_eq!(matching(&c, " subject 2 "), [2]);
        assert_eq!(matching(&c, "3333"), [3]);
        assert!(matching(&c, "zzz").is_empty());
    }

    #[test]
    fn span_by_exact_sha() {
        let c = commits(4);
        assert_eq!(span(&c, None, None), None);
        assert_eq!(span(&c, Some(&c[1].sha), Some(&c[2].sha)), Some((1, 2)));
        // a prefix is not the sha
        assert_eq!(span(&c, Some("1111"), None), None);
        // a first without a found last selects nothing
        assert_eq!(span(&c, Some(&c[1].sha), Some("gone")), Some((1, -1)));
    }

    #[test]
    fn clicks() {
        // a plain click selects one commit and anchors there
        assert_eq!(
            click(None, None, None, "b", false, true),
            (Some("b".into()), (Some("b".into()), Some("b".into())))
        );
        // shift extends from the anchor when it is an end of the selection
        assert_eq!(
            click(Some("b"), Some("b"), Some("b"), "d", true, true).1,
            (Some("b".into()), Some("d".into()))
        );
        // a stale anchor: extend from first
        assert_eq!(
            click(Some("x"), Some("c"), Some("c"), "a", true, true).1,
            (Some("c".into()), Some("a".into()))
        );
        // clicking the one selected commit shows all again
        assert_eq!(
            click(Some("b"), Some("b"), Some("b"), "b", false, true),
            (None, (None, None))
        );
        assert_eq!(
            click(Some("b"), Some("b"), Some("b"), "b", false, false).1,
            (Some("b".into()), Some("b".into()))
        );
        // shift with nothing selected is a plain click
        assert_eq!(click(None, None, None, "b", true, true).0, Some("b".into()));
    }
}
