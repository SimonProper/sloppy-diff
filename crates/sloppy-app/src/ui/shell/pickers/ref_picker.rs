//! owner: D1-WP7 — 10 §6.11 R104–R106, §7.9: RefPicker

use std::rc::Rc;

use rune::memo::layout_size;
use rune::{El, Key, ScrollSpec, TextEdit, Tx, col, row, text, text_input};
use sloppy_core::types::{Branch, BranchKind, Commit, PrSummary, same_sha};

use super::{ago, badge, empty_note, press_enter, rule};
use crate::AppState;
use crate::ui::shell::list_nav::{ListNav, list_nav};
use crate::ui::visual::primitives::button::hover_border;
use crate::ui::visual::space;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{
    Icon, Look, Opt, PopoverProps, Segmented, Size, button, icon, popover, popover_panel, segmented, t, ty,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefTab {
    Branches,
    Tags,
    Commits,
    Prs,
}

impl RefTab {
    fn label(self) -> &'static str {
        match self {
            RefTab::Branches => "Branches",
            RefTab::Tags => "Tags",
            RefTab::Commits => "Commits",
            RefTab::Prs => "PRs",
        }
    }
}

/// One RefPicker's state (open, filter, active row, tab).
#[derive(Default)]
pub struct RefPickerState {
    pub(crate) open: bool,
    /// the filter field; `query.text` is the query
    pub(crate) query: TextEdit,
    pub(crate) active: usize,
    pub(crate) tab: Option<RefTab>,
}

pub struct RefPickerProps {
    pub label: String,
    pub compact: bool,
    pub value: String,
    pub fallback: String,
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
    pub more: Vec<Commit>,
    pub more_label: String,
    pub prs: Vec<PrSummary>,
    /// None = `[branches, commits, tags]`
    pub only: Option<Vec<RefTab>>,
    /// default `Filter, or type any revision`
    pub placeholder: String,
    /// called with the chosen value when it differs from `value`
    pub on_select: Rc<dyn Fn(&mut AppState, &mut Tx, String)>,
}

type OnSelect = Rc<dyn Fn(&mut AppState, &mut Tx, String)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Local,
    Remote,
    Tag,
    Commit,
    Pr,
}

/// D1-R104: one row of the list.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub value: String,
    pub title: String,
    pub detail: String,
    pub date: String,
    pub kind: ItemKind,
    pub current: bool,
    pub refs: Vec<String>,
    /// heading above this row (an empty one draws none)
    pub group: Option<String>,
}

/// The tabs offered: `only ?? [branches, commits, tags]`, tags only when there are tag refs.
pub(crate) fn tabs(p: &RefPickerProps) -> Vec<RefTab> {
    let has_tags = p.branches.iter().any(|b| b.kind == BranchKind::Tag);
    p.only
        .clone()
        .unwrap_or_else(|| vec![RefTab::Branches, RefTab::Commits, RefTab::Tags])
        .into_iter()
        .filter(|&t| t != RefTab::Tags || has_tags)
        .collect()
}

/// D1-R104: the tab's items, filtered by `query`.
pub(crate) fn items(p: &RefPickerProps, tab: RefTab, query: &str) -> Vec<Item> {
    let commit = |c: &Commit, group: Option<String>| Item {
        value: c.sha.clone(),
        title: c.subject.clone(),
        detail: format!("{} · {}", c.sha, c.author),
        date: c.date.clone(),
        kind: ItemKind::Commit,
        current: false,
        refs: c.refs.clone(),
        group,
    };
    let all: Vec<Item> = match tab {
        RefTab::Prs => p
            .prs
            .iter()
            .map(|pr| Item {
                value: pr.number.to_string(),
                title: pr.title.clone(),
                detail: format!(
                    "#{} · {} · {} ← {}{}",
                    pr.number,
                    pr.author,
                    pr.base_ref_name,
                    pr.head_ref_name,
                    if pr.is_draft { " · draft" } else { "" }
                ),
                date: pr.updated_at.clone(),
                kind: ItemKind::Pr,
                current: false,
                refs: Vec::new(),
                group: None,
            })
            .collect(),
        RefTab::Commits => p
            .commits
            .iter()
            .map(|c| commit(c, None))
            .chain(
                p.more
                    .iter()
                    .enumerate()
                    .map(|(i, c)| commit(c, (i == 0).then(|| p.more_label.clone()))),
            )
            .collect(),
        RefTab::Branches | RefTab::Tags => p
            .branches
            .iter()
            .filter(|b| (b.kind == BranchKind::Tag) == (tab == RefTab::Tags))
            .map(|b| Item {
                value: b.name.clone(),
                title: b.name.clone(),
                detail: format!("{} · {}", b.sha, b.subject),
                date: b.date.clone(),
                kind: match b.kind {
                    BranchKind::Local => ItemKind::Local,
                    BranchKind::Remote => ItemKind::Remote,
                    BranchKind::Tag => ItemKind::Tag,
                },
                current: b.current,
                refs: Vec::new(),
                group: None,
            })
            .collect(),
    };
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return all;
    }
    let mut found: Vec<Item> = all
        .into_iter()
        .filter(|i| {
            format!("{} {} {}", i.title, i.detail, i.value)
                .to_lowercase()
                .contains(&q)
        })
        .collect();
    // the heading moves to whichever of its items is still showing
    let first_more = found.iter().position(|i| p.more.iter().any(|c| c.sha == i.value));
    for (n, item) in found.iter_mut().enumerate() {
        item.group = (Some(n) == first_more).then(|| p.more_label.clone());
    }
    found
}

/// D1-R105: `(title, sha)` for the trigger.
pub(crate) fn display(p: &RefPickerProps) -> (String, String) {
    if p.value.is_empty() {
        return (p.fallback.clone(), String::new());
    }
    if let Some(pr) = p.prs.iter().find(|pr| pr.number.to_string() == p.value) {
        return (pr.title.clone(), format!("#{}", pr.number));
    }
    if let Some(c) = p.commits.iter().chain(&p.more).find(|c| same_sha(&c.sha, &p.value)) {
        return (c.subject.clone(), c.sha.clone());
    }
    (p.value.clone(), String::new())
}

/// `{label}: {sha · }{title}`
pub(crate) fn full_label(label: &str, (title, sha): &(String, String)) -> String {
    let sha = if sha.is_empty() {
        String::new()
    } else {
        format!("{sha} · ")
    };
    format!("{label}: {sha}{title}")
}

/// The first 7 chars of a full hex sha when `compact`.
pub(crate) fn shown_sha(compact: bool, sha: &str) -> String {
    let hex = (8..=64).contains(&sha.len()) && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if compact && hex {
        sha[..7].to_owned()
    } else {
        sha.to_owned()
    }
}

/// D1-R106: the tab that holds the current value, or the first offered.
pub(crate) fn guess_tab(p: &RefPickerProps, offered: &[RefTab]) -> RefTab {
    let guess = if p.prs.iter().any(|pr| pr.number.to_string() == p.value) {
        RefTab::Prs
    } else if p.commits.iter().chain(&p.more).any(|c| same_sha(&c.sha, &p.value)) {
        RefTab::Commits
    } else if p
        .branches
        .iter()
        .any(|b| b.kind == BranchKind::Tag && b.name == p.value)
    {
        RefTab::Tags
    } else {
        RefTab::Branches
    };
    if offered.contains(&guess) {
        guess
    } else {
        offered.first().copied().unwrap_or(RefTab::Branches)
    }
}

fn state<'a>(s: &'a mut AppState, id: &str) -> &'a mut RefPickerState {
    s.shell.pickers.refs.entry(id.to_owned()).or_default()
}

/// choose(v): close, then `on_select(v)` when it differs from the value.
fn choose(s: &mut AppState, tx: &mut Tx, id: &str, v: String, value: &str, on_select: &OnSelect) {
    state(s, id).open = false;
    if v != value {
        on_select(s, tx, v);
    }
}

pub fn ref_picker(s: &AppState, id: &str, p: RefPickerProps) -> El {
    picker(s, id, p, false)
}

/// The picker behind a trigger the size and look of a `pill_select`, to sit in a row of them.
pub fn ref_pill_picker(s: &AppState, id: &str, p: RefPickerProps) -> El {
    picker(s, id, p, true)
}

fn picker(s: &AppState, id: &str, p: RefPickerProps, pill: bool) -> El {
    let t = t();
    let fallback = RefPickerState::default();
    let st = s.shell.pickers.refs.get(id).unwrap_or(&fallback);
    let key = format!("ref-picker/{id}");
    let list_key = format!("{key}/list");
    let offered = tabs(&p);
    let tab = st
        .tab
        .filter(|t| offered.contains(t))
        .unwrap_or_else(|| guess_tab(&p, &offered));
    let shown = display(&p);
    let label = full_label(&p.label, &shown);
    let sha = shown_sha(p.compact, &shown.1);

    let set_open: Rc<dyn Fn(&mut AppState, &mut Tx, bool)> = {
        let (id, start) = (id.to_owned(), guess_tab(&p, &offered));
        Rc::new(move |s, _, open| {
            let st = state(s, &id);
            if open {
                *st = RefPickerState {
                    open: true,
                    tab: Some(start),
                    ..RefPickerState::default()
                };
                // the filter takes focus on open
                st.query.focused = true;
            } else {
                st.open = false;
            }
        })
    };

    let narrow = layout_size("root").is_some_and(|w| w[0] <= 1350.0);
    let look = Look {
        size: Size::Lg,
        pressed: st.open,
        ..Look::default()
    };
    let trigger = |_| {
        if pill {
            let r = t.radius(Radius::Full);
            return row()
                .role("button")
                .label(label.clone())
                .help(label.clone())
                .h(24.0)
                .max_w(240.0)
                .items_center()
                .gap(6.0)
                .pl(10.0)
                .pr(6.0)
                .radius(r)
                .border(1.0, t.line)
                .fill(t.control)
                .child(text(p.label.clone()).font(ty::SMALL).color(t.faint))
                .child(
                    text(shown.0.clone())
                        .font(ty::SMALL)
                        .color(t.muted)
                        .group_color(t.fg)
                        .truncate()
                        .min_w(0.0),
                )
                .child(icon(Icon::ChevronDown, 12.0, t.muted))
                .focusable(true)
                .hover_group()
                .child(hover_border(r, t.muted))
                .focus_ring(1.0, -1.0, t.accent);
        }
        let mut b = button(look).justify_start().help(label.clone()).label(label.clone());
        b = if p.compact {
            let b = b
                .w(176.0)
                .min_w(128.0)
                .max_w(if narrow { 176.0 } else { 224.0 })
                .grow(1.0)
                .shrink();
            if narrow { b.px(8.0) } else { b }
        } else {
            b.w(224.0)
        };
        b = b.child(text(p.label.clone()).font(ty::META).color(t.faint));
        if !shown.1.is_empty() {
            b = b.child(text(sha).font(ty::SMALL.mono()).color(t.accent));
        }
        let title = if shown.1.is_empty() { ty::UI.mono() } else { ty::UI };
        b.child(
            text(shown.0.clone())
                .font(title)
                .color(t.fg)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(icon(Icon::ChevronDown, 12.0, t.faint))
    };

    let mut props = PopoverProps::new(key.clone(), st.open, set_open);
    props.panel = popover_panel().w(448.0).clip_rounded(t.radius(Radius::Xxl));
    let body = || {
        let found = items(&p, tab, &st.query.text);
        let values: Rc<Vec<String>> = Rc::new(found.iter().map(|i| i.value.clone()).collect());
        let field = filter_field(id, &key, &list_key, st, &p, values);

        let mut header = row().w_full().padding(8.0).gap(8.0).center_y().child(field);
        if offered.len() > 1 {
            let tab_id = id.to_owned();
            let mut seg = Segmented::new(
                offered
                    .iter()
                    .map(|&v| Opt {
                        value: v,
                        label: v.label().to_owned(),
                        title: None,
                    })
                    .collect(),
                tab,
                Rc::new(move |s: &mut AppState, _: &mut Tx, v| {
                    let st = state(s, &tab_id);
                    st.tab = Some(v);
                    st.active = 0;
                }),
            );
            seg.text = Size::Sm;
            seg.label = Some("Show".into());
            seg.keep_focus = true;
            header = header.child(segmented(seg));
        }

        let mut list = col()
            .key(list_key.clone())
            .role("listbox")
            .label(p.label.clone())
            .w_full()
            .max_h(352.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .padding(4.0);
        if found.is_empty() {
            let q = st.query.text.trim();
            list = list.child(empty_note(if q.is_empty() {
                text("Nothing here").font(ty::UI).color(t.muted)
            } else {
                press_enter("use", q)
            }));
        }
        for (i, item) in found.into_iter().enumerate() {
            let selected = if item.kind == ItemKind::Commit {
                same_sha(&item.value, &p.value)
            } else {
                item.value == p.value
            };
            if let Some(g) = item.group.as_deref().filter(|g| !g.is_empty()) {
                list = list.child(
                    col().mt(4.0).child(rule()).child(
                        text(g.to_uppercase())
                            .font(ty::EYEBROW)
                            .color(t.faint)
                            .px(10.0)
                            .pt(10.0)
                            .pb(4.0),
                    ),
                );
            }
            let row = item_row(id, &list_key, i, item, selected, i == st.active);
            let (v, value, on_select, press_id) = (row.1, p.value.clone(), p.on_select.clone(), id.to_owned());
            list = list.child(row.0.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                choose(s, tx, &press_id, v.clone(), &value, &on_select)
            }));
        }

        // a press on anything but a button or the field keeps focus in the filter
        // as wide as the panel, whatever the widest row is
        col()
            .w_full()
            .preserve_focus_on_press(true)
            .child(header)
            .child(rule())
            .child(list)
    };
    popover(props, trigger, body)
}

/// The filter: arrows and Enter through `list_nav`, Escape closes.
fn filter_field(
    id: &str,
    key: &str,
    list_key: &str,
    st: &RefPickerState,
    p: &RefPickerProps,
    values: Rc<Vec<String>>,
) -> El {
    let t = t();
    let (id, list_key, value, on_select) = (id.to_owned(), list_key.to_owned(), p.value.clone(), p.on_select.clone());
    let (edit_id, change_id) = (id.clone(), id.clone());
    text_input(&st.query, ty::ROW)
        .single_line()
        .key(format!("{key}/filter#field"))
        .label(p.label.clone())
        .role("combobox")
        .placeholder(p.placeholder.clone(), t.faint)
        .py(space::centre_y(28.0, ty::ROW))
        .px(6.0)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(move |s: &mut AppState| &mut state(s, &edit_id).query)
        .on_input_change(move |s: &mut AppState, _: &mut Tx| state(s, &change_id).active = 0)
        .on_input_key(move |s: &mut AppState, ev, tx| match ev.key {
            // consumed, so a dialog around the picker stays open; focus returns to the trigger
            Key::Escape => {
                state(s, &id).open = false;
                true
            }
            // focus leaving the popover closes it
            Key::Tab => {
                state(s, &id).open = false;
                false
            }
            _ => {
                let st = state(s, &id);
                let (mut moved, mut entered) = (None, false);
                let used = list_nav(
                    ev,
                    ListNav {
                        active: st.active,
                        count: values.len(),
                        list_key: Some(&list_key),
                        on_move: &mut |i| moved = Some(i),
                        on_enter: &mut || entered = true,
                    },
                );
                if let Some(i) = moved {
                    st.active = i;
                    tx.scroll_into_view_in(list_key.clone(), format!("{list_key}/{i}"));
                }
                if entered {
                    // with nothing matching, whatever was typed is used as a revision
                    let typed = st.query.text.trim().to_owned();
                    let pick = values.get(st.active).cloned().or((!typed.is_empty()).then_some(typed));
                    if let Some(v) = pick {
                        choose(s, tx, &id, v, &value, &on_select);
                    }
                }
                used
            }
        })
}

/// A row (without its press handler) and its value.
fn item_row(id: &str, list_key: &str, i: usize, item: Item, selected: bool, active: bool) -> (El, String) {
    let t = t();
    let glyph = match item.kind {
        ItemKind::Commit => Icon::Commit,
        ItemKind::Pr => Icon::PullRequest,
        ItemKind::Tag => Icon::Tag,
        ItemKind::Local | ItemKind::Remote => Icon::Branch,
    };
    let mono = !matches!(item.kind, ItemKind::Commit | ItemKind::Pr);
    let mut title_line = row().gap(6.0).center_y().child(
        text(item.title)
            .font(if mono { ty::ROW.mono() } else { ty::ROW })
            .color(if item.kind == ItemKind::Remote { t.muted } else { t.fg })
            .truncate()
            .min_w(0.0),
    );
    if item.current {
        title_line = title_line.child(
            row()
                .radius(t.radius(Radius::Sm))
                .fill(alpha(t.accent, 12.0))
                .px(4.0)
                .child(text("HEAD").font(ty::TINY).color(t.accent)),
        );
    }
    for r in &item.refs {
        title_line = title_line.child(badge(r));
    }
    let mut right = row().mt(2.0).gap(8.0).center_y();
    if !item.date.is_empty() {
        right = right.child(text(ago(&item.date)).font(ty::META.features(ty::TNUM)).color(t.faint));
    }
    if selected {
        right = right.child(icon(Icon::Check, 14.0, t.accent));
    }
    let mut el = row()
        .key(format!("{list_key}/{i}"))
        .role("option")
        .checked(selected)
        .w_full()
        .items_start()
        .gap(10.0)
        .px(10.0)
        .py(6.0)
        .radius(t.radius(Radius::Xl))
        .child(icon(glyph, 14.0, t.faint).mt(2.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(title_line)
                .child(text(item.detail).font(ty::META).color(t.faint).truncate()),
        )
        .child(right);
    if active {
        el = el.fill(t.subtle);
    }
    let hover_id = id.to_owned();
    (
        el.on_hover(move |s: &mut AppState| state(s, &hover_id).active = i),
        item.value,
    )
}

#[cfg(test)]
mod tests;
