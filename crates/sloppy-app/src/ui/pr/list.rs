//! owner: D7-WP6 — 70 §7.2: PrList

use std::cell::Cell;
use std::rc::Rc;

use rune::{
    Align, El, Link, LinkPaint, ScrollSpec, Span, TextEdit, TextStyle, Transition, Tx, col, el, rich, row, text,
    text_input,
};
use sloppy_core::types::{PR_VIEWS, PrSummary, PrView, ReviewDecision, time_ago};

use super::skeleton::{Tone, pill};
use crate::AppState;
use crate::nav::Location;
use crate::ui::shell::{ListNav, Nav, list_nav};
use crate::ui::visual::current::t;
use crate::ui::visual::motion::PULSE;
use crate::ui::visual::primitives::button::Size;
use crate::ui::visual::primitives::segmented::{Opt, Segmented, segmented};
use crate::ui::visual::search_field;
use crate::ui::visual::space;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

/// Which of the two lists: the main picker or the sidebar beside a PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSel {
    Main = 0,
    Sidebar = 1,
}

/// `filtering` is the filter's own focus (`query.focused`).
#[derive(Default)]
pub struct PrListState {
    pub query: TextEdit,
    pub active: usize,
    /// bound; the main list starts from the pref `prs`, the sidebar at All
    pub view: PrView,
    /// the main filter asked for the focus on mount
    autofocused: bool,
}

pub struct ListUi {
    /// indexed by `ListSel as usize`
    pub lists: [PrListState; 2],
}

impl Default for ListUi {
    fn default() -> Self {
        // D7-R24: an unknown value falls back to All
        let view = sloppy_core::prefs().get::<PrView>("prs").unwrap_or_default();
        ListUi {
            lists: [
                PrListState {
                    view,
                    ..Default::default()
                },
                PrListState::default(),
            ],
        }
    }
}

pub struct PrListProps<'a> {
    /// None while loading, Some(None) when gh can't list them
    pub prs: Option<Option<&'a [PrSummary]>>,
    /// where picking one goes
    pub href: Rc<dyn Fn(u64) -> Location>,
    /// in the sidebar beside a PR
    pub compact: bool,
    pub current: Option<u64>,
    pub worktree: Rc<dyn Fn(u64) -> Option<String>>,
}

fn st(s: &mut AppState, which: ListSel) -> &mut PrListState {
    &mut s.pr.list.lists[which as usize]
}

/// D7-R24.
pub fn in_view(p: &PrSummary, view: PrView) -> bool {
    match view {
        PrView::All => true,
        PrView::Review => p.requested,
        PrView::Mine => p.mine,
    }
}

/// A PR's layer in its gh stack: `(stack, position)`, 1 the bottom.
fn layer(p: &PrSummary) -> Option<(&sloppy_core::types::Stack, usize)> {
    let s = p.stack.as_ref()?;
    Some((s, s.position(p.number)?))
}

/// The view's PRs whose `"{title} #{number} {author} {base} {head}"` holds the trimmed query, any case; a
/// stacked one's ends in ` stack`, so `stack` finds them.
pub fn shown<'a>(prs: &'a [PrSummary], view: PrView, query: &str) -> Vec<&'a PrSummary> {
    let q = query.trim().to_lowercase();
    prs.iter()
        .filter(|p| in_view(p, view))
        .filter(|p| {
            q.is_empty()
                || format!(
                    "{} #{} {} {} {}{}",
                    p.title,
                    p.number,
                    p.author,
                    p.base_ref_name,
                    p.head_ref_name,
                    if p.stack.is_some() { " stack" } else { "" }
                )
                .to_lowercase()
                .contains(&q)
        })
        .collect()
}

pub(super) fn go(s: &mut AppState, tx: &mut Tx, to: Location) {
    let b = s.shell.bridge().clone();
    s.shell.navigate(to, Nav::default(), &b, tx);
}

const fn label(v: PrView) -> (&'static str, &'static str) {
    match v {
        PrView::All => ("All", "No open pull requests"),
        PrView::Review => ("To review", "Nothing waiting on your review"),
        PrView::Mine => ("Mine", "You have no open pull requests"),
    }
}

thread_local! {
    /// the counts the segmented control's `after` (a plain fn) shows, set just before it builds
    static COUNTS: Cell<[usize; 3]> = const { Cell::new([0; 3]) };
}

fn count_after(o: &Opt<PrView>) -> El {
    let n = COUNTS.get()[o.value as usize];
    text(n.to_string()).font(ty::UI.features(ty::TNUM)).color(t().faint)
}

pub fn pr_list(s: &AppState, _cx: &mut rune::Cx<AppState>, which: ListSel, props: PrListProps) -> El {
    let t = t();
    let compact = props.compact;
    let key = format!("pr-list/{}", which as usize);
    let caption = text("OPEN PULL REQUESTS")
        .font(ty::EYEBROW)
        .color(t.faint)
        .pb(8.0)
        .px(if compact { 12.0 } else { 4.0 });
    let root = if compact {
        col().key(key.clone()).grow(1.0).min_h(0.0)
    } else {
        // as tall as its rows, up to what the page leaves it: then the rows scroll under the toolbar, which stays
        // (every column down to the scrolling one may shrink, so the scroll viewport is bounded)
        col()
            .key(key.clone())
            .w_full()
            .max_w(1536.0)
            .self_center()
            .shrink()
            .min_h(0.0)
            .px(space::EDGE)
            .py(16.0)
    }
    .child(caption);
    let card = |inner: El| {
        if compact {
            inner
        } else {
            let r = t.radius(Radius::Xxl);
            col()
                .shrink()
                .min_h(0.0)
                .radius(r)
                .border(1.0, t.line)
                .fill(t.surface)
                .clip_rounded(r)
                .child(inner)
        }
    };
    let note = |s: &str| {
        text(s.to_owned())
            .font(ty::ROW)
            .color(t.muted)
            .align(Align::Center)
            .w_full()
    };

    let prs = match props.prs {
        None => {
            return root.child(card(
                col()
                    .px(16.0)
                    .py(24.0)
                    .child(note("Loading pull requests…").looping(PULSE)),
            ));
        }
        Some(None) => {
            let lead = "Couldn't list pull requests. They need ";
            let line = format!("{lead}gh, signed in with gh auth login, and a repository on GitHub.");
            let login = line.find("gh auth login").unwrap_or(0);
            let failed = rich(
                line,
                vec![
                    Span::new(lead.len(), lead.len() + 2).color(t.fg),
                    Span::new(login, login + 13).mono().color(t.fg),
                ],
            )
            .font(ty::ROW)
            .color(t.muted)
            .wrap()
            .link(
                Link::new(lead.len()..lead.len() + 2, "https://cli.github.com").hover(LinkPaint::new().underline(t.fg)),
            )
            .on_link(|_: &mut AppState, url: &str, tx: &mut Tx| drop(tx.open_url(url)));
            return root.child(card(col().px(16.0).py(14.0).child(failed)));
        }
        Some(Some([])) => {
            return root.child(card(col().px(16.0).py(24.0).child(note("No open pull requests"))));
        }
        Some(Some(prs)) => prs,
    };

    let ls = &s.pr.list.lists[which as usize];
    let filtering = ls.query.focused;
    let marking = !compact || filtering;
    let rows = shown(prs, ls.view, &ls.query.text);
    let list_key = format!("{key}/rows");
    let numbers: Rc<Vec<u64>> = Rc::new(rows.iter().map(|p| p.number).collect());

    let field = {
        let (list_key, numbers, href) = (list_key.clone(), numbers.clone(), props.href.clone());
        let mut f = text_input(&ls.query, ty::ROW)
            .single_line()
            .key(format!("{key}/filter#field"))
            .label("Filter pull requests")
            .role("combobox")
            .on_edit(move |s: &mut AppState| &mut st(s, which).query)
            .on_input_change(move |s: &mut AppState, _: &mut Tx| st(s, which).active = 0)
            .on_input_key(move |s: &mut AppState, ev, tx| {
                let l = st(s, which);
                let (mut moved, mut entered) = (None, false);
                let used = list_nav(
                    ev,
                    ListNav {
                        active: l.active,
                        count: numbers.len(),
                        list_key: Some(&list_key),
                        on_move: &mut |i| moved = Some(i),
                        on_enter: &mut || entered = true,
                    },
                );
                if let Some(i) = moved {
                    l.active = i;
                    reveal(tx, &list_key, i);
                }
                if entered && let Some(&n) = numbers.get(l.active) {
                    go(s, tx, href(n));
                }
                used
            });
        // 43.png: the Files panel's search field, not a box of its own
        if compact {
            search_field(filtering, f.placeholder("Filter pull requests", t.faint))
        } else {
            if !ls.autofocused {
                // auto-focused on mount, once
                f = f.on_layout(move |s: &mut AppState, _| {
                    let l = st(s, which);
                    if !l.autofocused {
                        l.autofocused = true;
                        l.query.focused = true;
                    }
                });
            }
            search_field(
                filtering,
                f.placeholder("Filter by title, number, author or branch", t.faint),
            )
            .grow(1.0)
        }
    };

    COUNTS.set(PR_VIEWS.map(|v| prs.iter().filter(|p| in_view(p, v)).count()));
    let options = PR_VIEWS
        .iter()
        .map(|&v| Opt {
            value: v,
            label: label(v).0.into(),
            title: None,
        })
        .collect();
    let mut seg = Segmented::new(
        options,
        ls.view,
        Rc::new(move |s: &mut AppState, _: &mut Tx, v: PrView| {
            let l = st(s, which);
            l.view = v;
            l.active = 0;
            if which == ListSel::Main {
                sloppy_core::prefs().set("prs", &v);
            }
        }),
    );
    seg.label = Some("Pull requests".into());
    seg.keep_focus = true;
    if !compact {
        // the PR list's page has no mode row: All, To review and Mine are its places (⌃⌘H/L, H/L, g a/r/m)
        s.actions.attach(seg.place_actions());
        s.actions.attach(seg.goto_actions());
    }
    seg.after = Some(count_after);
    if compact {
        seg.size = Size::Sm;
        seg.text = Size::Sm;
    }
    let toolbar = if compact {
        col().gap(8.0).px(12.0).pb(12.0).child(field).child(segmented(seg))
    } else {
        let r = t.radius(Radius::Xxl);
        // a border's width inside the card, whose border it would otherwise paint over (Rune's border takes no
        // room), its corners concentric with the card's
        let r = space::inner_radius(r, 1.0);
        row()
            .center_y()
            .gap(8.0)
            .mt(1.0)
            .mx(1.0)
            .padding(space::EDGE - 1.0)
            .fill(t.surface)
            .corners([r, r, 0.0, 0.0])
            .child(field)
            .child(segmented(seg))
    };

    let mut list = col()
        .key(list_key.clone())
        .role("listbox")
        .label("Pull requests")
        .padding(4.0);
    list = if compact {
        list.grow(1.0).min_h(0.0).pb(16.0)
    } else {
        // a border's width off the card's bottom, whose border a highlighted row would otherwise paint over
        list.shrink().min_h(0.0).mb(1.0)
    }
    .scroll(ScrollSpec { stick_bottom: false });
    if rows.is_empty() {
        let empty = if ls.query.text.trim().is_empty() {
            label(ls.view).1
        } else {
            "No pull requests match"
        };
        list = list.child(
            text(empty)
                .font(ty::UI)
                .color(t.muted)
                .align(Align::Center)
                .w_full()
                .px(12.0)
                .py(24.0),
        );
    }
    let worktree = props.worktree.as_ref();
    for (i, p) in rows.iter().enumerate() {
        let on = (marking && i == ls.active) || (!filtering && Some(p.number) == props.current);
        let mut r = pr_row(p, compact, worktree(p.number))
            .key(format!("{list_key}/{i}"))
            .role("option")
            .checked(on)
            // a filtered-out row goes at once, as the old list's did
            .transition(Transition::none());
        if on {
            r = r.fill(t.subtle);
        } else if compact {
            r = r.hover(t.subtle);
        }
        if marking {
            r = r.on_hover(move |s: &mut AppState| st(s, which).active = i);
        }
        let to = (props.href)(p.number);
        list = list.child(r.on_press_tx(move |s: &mut AppState, tx: &mut Tx| go(s, tx, to.clone())));
    }

    s.actions
        .attach(list_keys(which, compact, &list_key, &numbers, ls.active, &props));

    let body = col()
        .child(toolbar)
        .child(crate::ui::shell::pickers::rule())
        .child(list);
    let body = if compact {
        body.grow(1.0).min_h(0.0)
    } else {
        body.shrink().min_h(0.0)
    };
    root.child(card(body))
}

/// The list's keys. The page's own list: `j` / `k`, ↓ / ↑ and ⌃⌘J / ⌃⌘K move the highlighted row (wrapping), ↵
/// opens it, as the filter's ↑ ↓ ↵ do while it's typed in. Beside a pull request: ⌃⌘J / ⌃⌘K (and `j` / `k` with
/// the sidebar's keyboard, ⌃h) open the next or previous one, as sessions and files step.
fn list_keys(
    which: ListSel,
    compact: bool,
    list_key: &str,
    numbers: &Rc<Vec<u64>>,
    active: usize,
    props: &PrListProps,
) -> Vec<crate::actions::Action> {
    use crate::actions::{Action, Run, go as keys};
    let n = numbers.len();
    if compact {
        let at = props.current.and_then(|c| numbers.iter().position(|&x| x == c));
        let (numbers, href) = (numbers.clone(), props.href.clone());
        return Vec::from(keys::pair(
            (keys::ITEM_NEXT, keys::ITEM_PREVIOUS),
            "pull request",
            n,
            at,
            |i| {
                let to = href(numbers[i]);
                let run: Run = Rc::new(move |s: &mut AppState, tx: &mut Tx| go(s, tx, to.clone()));
                run
            },
        ));
    }
    if n == 0 {
        return Vec::new();
    }
    let highlight = |i: usize| -> Run {
        let lk = list_key.to_owned();
        Rc::new(move |s: &mut AppState, tx: &mut Tx| {
            st(s, which).active = i;
            reveal(tx, &lk, i);
        })
    };
    let [next, previous] = keys::pair(
        (keys::ITEM_NEXT, keys::ITEM_PREVIOUS),
        "pull request",
        n,
        Some(active.min(n - 1)),
        highlight,
    );
    let (numbers, href) = (numbers.clone(), props.href.clone());
    let open = Action::new("prs.open", "Open the pull request", move |s, tx| {
        let i = st(s, which).active;
        if let Some(&n) = numbers.get(i) {
            go(s, tx, href(n));
        }
    })
    .keys(&["enter"]);
    vec![next.keys(&["j", "down"]), previous.keys(&["k", "up"]), open]
}

/// The highlighted row into view in the list, which scrolls under its toolbar.
fn reveal(tx: &mut Tx, list_key: &str, i: usize) {
    tx.scroll_into_view(format!("{list_key}/{i}"));
}

fn pr_row(p: &PrSummary, compact: bool, worktree: Option<String>) -> El {
    let t = t();
    let meta = ty::META;
    let mut line1 = row().center_y().gap(6.0).min_w(0.0).child(
        // trimmed, as HTML collapsed a title's edge spaces: every row's title starts at one x
        text(p.title.trim().to_owned())
            .font(TextStyle {
                weight: 500.0,
                ..ty::ROW
            })
            .color(t.fg)
            .truncate()
            .min_w(0.0),
    );
    let badge = if p.is_draft {
        Some(("draft", Tone::Plain))
    } else {
        match p.review_decision {
            Some(ReviewDecision::Approved) => Some(("approved", Tone::Of(t.add))),
            Some(ReviewDecision::ChangesRequested) => Some(("changes requested", Tone::Of(t.del))),
            _ => None,
        }
    };
    if let Some((l, tone)) = badge {
        // `shrink-0`: the title gives way, the pill keeps its width
        line1 = line1.child(row().child(pill(l, tone, ty::TINY)));
    }
    if let Some((stack, at)) = layer(p) {
        let size = stack.layers.len();
        line1 = line1.child(
            row()
                .child(pill(&format!("stack {at}/{size}"), Tone::Plain, ty::TINY))
                .help(format!(
                    "Layer {at} of {size} in stack #{}, which lands on {}",
                    stack.number, stack.base_ref_name
                )),
        );
    }
    let dot = || el().size(6.0, 6.0).radius(3.0).fill(t.accent);
    let mut line2 = row().center_y().gap(6.0).mt(2.0).min_w(0.0);
    if compact && p.requested {
        line2 = line2.child(dot().help("Your review"));
    }
    let who = if p.mine { "you".to_owned() } else { p.author.clone() };
    let now = sloppy_core::json::now_ms();
    let tail = if compact {
        text(format!("{who} · {}", time_ago(&p.updated_at, now)))
    } else {
        let head = format!("{who} · ");
        let all = format!("{head}{} ← {}", p.base_ref_name, p.head_ref_name);
        let n = all.len();
        rich(all, vec![Span::new(head.len(), n).mono()])
    };
    line2 = line2.child(tail.font(meta).color(t.faint).truncate().min_w(0.0));

    // a column wide enough for four digits (`w-[5ch] shrink-0 -mr-1.5`), so the titles line up
    let num_font = ty::ROW.features(ty::TNUM);
    let number = text(format!("#{}", p.number))
        .font(num_font)
        .color(t.faint)
        .align(Align::End)
        .w(rune::text::advance("00000", num_font))
        .mr(-6.0);
    let mut r = row()
        .items_start()
        .gap(12.0)
        .radius(t.radius(Radius::Xl))
        .w_full()
        .child(number)
        .child(col().grow(1.0).min_w(0.0).child(line1).child(line2));
    r = if compact { r.px(8.0).py(6.0) } else { r.px(12.0).py(8.0) };
    if !compact {
        let mut right = row().mt(2.0).center_y().gap(8.0).shrink();
        if p.requested {
            right = right.child(
                row()
                    .center_y()
                    .gap(6.0)
                    .child(dot())
                    .child(text("your review").font(meta).color(t.accent)),
            );
        } else if let Some(r) = p.reviewed {
            use sloppy_core::types::MyReview::*;
            let said = match r {
                Approved => "you approved",
                ChangesRequested => "you requested changes",
                Commented => "you commented",
            };
            right = right.child(text(said).font(meta).color(t.faint));
        }
        right = right.child(
            text(time_ago(&p.updated_at, now))
                .font(meta.features(ty::TNUM))
                .color(t.faint)
                .help(format!(
                    "Updated {}",
                    sloppy_core::js::locale_date_string(&p.updated_at)
                )),
        );
        r = r.child(right);
    }
    if let Some(name) = worktree {
        r = r.child(
            text(format!("⎇ {name}"))
                .font(TextStyle::new(10.5, 400.0).mono())
                .color(t.muted)
                .border(1.0, t.line)
                .radius(t.radius(Radius::Sm))
                .px(4.0)
                .max_w(160.0)
                .mt(2.0)
                .truncate()
                .help(format!("Checked out in {name}, opens there")),
        );
    }
    r
}
