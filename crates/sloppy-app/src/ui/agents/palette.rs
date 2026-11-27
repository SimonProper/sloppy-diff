//! owner: D8-WP9 — 80 §7.5 R105: the session finder (⌘O; it was ⌘K, now the window's command palette)

use std::rc::Rc;

use rune::{El, Key, KeyEvent, ScrollSpec, Span, TextStyle, Tx, col, rich, row, text, text_input};
use sloppy_agents::fuzzy::fzf;
use sloppy_core::json::now_ms;
use sloppy_core::types::{SessionSummary, WorktreeStatus};

use super::page::{Page, label, new_session, show};
use super::sidebar::age;
use crate::AppState;
use crate::ui::visual::primitives::dialog;
use crate::ui::visual::{Radius, space, t, ty};

const TIP: &str = "fzf's syntax: 'exact, 'word', ^start, end$, !not, a | b";
const LIST: &str = "agents-page/palette/list";

/// A palette entry: a session in a worktree, or a new session there.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    Session(SessionSummary),
    New { path: String },
}

/// An entry that matched, with its title and branch and the matched char positions in each.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub entry: Entry,
    pub title: String,
    pub branch: String,
    pub in_title: Vec<usize>,
    pub in_branch: Vec<usize>,
}

/// R105: every session (newest first), then a new session for each worktree; matched by fzf on
/// `"<title> <branch>"`, by score then entry order, at most 50.
pub fn found(trees: &[&WorktreeStatus], query: &str) -> Vec<Found> {
    let mut sessions: Vec<(SessionSummary, String)> = trees
        .iter()
        .flat_map(|t| t.tree.sessions.iter().map(move |x| (x.clone(), label(t))))
        .collect();
    sessions.sort_by(|a, b| b.0.updated_at.total_cmp(&a.0.updated_at));
    let entries = sessions
        .into_iter()
        .map(|(x, b)| (x.title.clone(), b, Entry::Session(x)))
        .chain(trees.iter().map(|t| {
            let path = t.tree.path.clone();
            ("New session".to_string(), label(t), Entry::New { path })
        }));
    let m = fzf(query);
    let mut hits: Vec<(i32, Found)> = entries
        .filter_map(|(title, branch, entry)| {
            let n = title.chars().count();
            let hit = m(&format!("{title} {branch}"))?;
            let in_title = hit.positions.iter().copied().filter(|p| *p < n).collect();
            let in_branch = hit.positions.iter().filter(|p| **p > n).map(|p| p - n - 1).collect();
            Some((
                hit.score,
                Found {
                    entry,
                    title,
                    branch,
                    in_title,
                    in_branch,
                },
            ))
        })
        .collect();
    // stable: equal scores keep the entry order
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits.into_iter().take(50).map(|(_, f)| f).collect()
}

/// `text` with the chars at `positions` semibold in `fg` (upstream: `mark` in `text-fg`).
pub(crate) fn marked(s: &str, positions: &[usize], font: TextStyle) -> El {
    let t = t();
    let spans = s
        .char_indices()
        .enumerate()
        .filter(|(i, _)| positions.contains(i))
        .map(|(_, (b, c))| Span::new(b, b + c.len_utf8()).weight(600.0).color(t.fg))
        .collect();
    rich(s.to_string(), spans).font(font).truncate()
}

fn choose(s: &mut AppState, tx: &mut Tx, repo: &str, f: &Found) {
    match &f.entry {
        Entry::Session(x) => show(s, tx, repo, x),
        Entry::New { path } => {
            s.agents.finding = false;
            new_session(s, tx, repo, path);
        }
    }
}

fn shut(s: &mut AppState) {
    s.agents.finding = false;
}

/// R105: shown while `s.agents.finding`.
pub fn command_palette(s: &AppState, _cx: &mut rune::Cx<AppState>, p: &Page) -> [El; 2] {
    let t = t();
    let hits = Rc::new(found(&p.trees, &s.agents.query.text));
    let n = hits.len();
    let picked = s.agents.picked.min(n.saturating_sub(1));
    let (repo, all) = (p.repo.clone(), hits.clone());
    let field = text_input(&s.agents.query, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("agents-page/palette#field")
        .role("combobox")
        .label("Find a session")
        .help(TIP)
        .placeholder("Find a session, by its title or branch", t.faint)
        .w_full()
        .py(space::centre_y(48.0, TextStyle::new(14.0, 400.0)))
        .px(16.0)
        .on_edit(|s: &mut AppState| &mut s.agents.query)
        .on_input_change(|s: &mut AppState, _: &mut Tx| s.agents.picked = 0)
        .on_input_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
            let ctrl = ev.mods.ctrl && !ev.mods.cmd;
            let step = match &ev.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::Text(c) if ctrl && c == "n" => 1,
                Key::Text(c) if ctrl && c == "p" => -1,
                Key::Enter => {
                    let i = s.agents.picked.min(n.saturating_sub(1));
                    if let Some(f) = all.get(i) {
                        choose(s, tx, &repo, f);
                    }
                    return true;
                }
                _ => return false,
            };
            if n > 0 {
                let i = (s.agents.picked.min(n - 1) as i64 + step).rem_euclid(n as i64) as usize;
                s.agents.picked = i;
                // unscoped: the scope is matched against one path segment, and LIST has slashes; the row key is unique
                tx.scroll_into_view(format!("{LIST}/{i}"));
            }
            true
        });

    let now = now_ms();
    let rows: Vec<El> = hits
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let on = i == picked;
            let (mark, mark_tip, mark_color) = match &f.entry {
                Entry::Session(x) if x.claude => ("›", "From a terminal", t.muted),
                Entry::Session(x) if x.open => ("●", "Open", t.fg),
                Entry::Session(_) => ("○", "Closed", t.muted),
                Entry::New { .. } => ("+", "", t.muted),
            };
            let ink = if on { t.fg } else { t.muted };
            let mut r = row()
                .key(format!("{LIST}/{i}"))
                .role("option")
                .w_full()
                .gap(10.0)
                .items_center()
                .px(10.0)
                .py(6.0)
                .radius(t.radius(Radius::Lg))
                .child(
                    text(mark)
                        .font(TextStyle::new(10.0, 400.0).mono())
                        .color(mark_color)
                        .w(8.0)
                        .help(mark_tip),
                )
                .child(marked(&f.title, &f.in_title, ty::ROW).color(ink).grow(1.0).min_w(0.0))
                .child(
                    marked(&f.branch, &f.in_branch, TextStyle::new(11.0, 400.0).mono())
                        .color(t.muted)
                        .max_w(240.0)
                        .min_w(0.0),
                );
            if let Entry::Session(x) = &f.entry {
                r = r.child(
                    text(age(now, x.updated_at))
                        .font(ty::META.features(ty::TNUM))
                        .color(t.muted)
                        .w(28.0)
                        .align(rune::Align::End),
                );
            }
            if on {
                r = r.fill(t.subtle);
            }
            let (repo, f) = (p.repo.clone(), f.clone());
            r.on_hover(move |s: &mut AppState| s.agents.picked = i)
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| choose(s, tx, &repo, &f))
        })
        .collect();
    let list = if rows.is_empty() {
        col().w_full().px(12.0).py(24.0).items_center().child(
            text("No session matches")
                .key("agents-page/palette/empty")
                .font(ty::ROW)
                .color(t.muted),
        )
    } else {
        col()
            .key(LIST)
            .role("listbox")
            .w_full()
            .max_h(448.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .padding(6.0)
            .children(rows)
    };
    let foot = row()
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .children(["↑↓ to pick", "↵ to open", "esc to close"].map(|x| text(x).font(ty::META).color(t.muted)))
        .child(rune::el().grow(1.0))
        .child(text("fzf syntax").font(ty::META).color(t.muted).help(TIP));
    let rule = || rune::el().w_full().h(1.0).fill(t.line).a11y_hidden();
    let card = col()
        .label("Find a session")
        .child(field)
        .child(rule())
        .child(list)
        .child(rule())
        .child(foot);
    // below the page's bar and the band, so no title sits right above its edge (41.png)
    dialog("agents-page/palette", Some(2.0 * 44.0 + space::GAP), 768.0, card, shut)
}
