//! The window's command palette: every action the page has where you are, with its keys, to run one or to look a
//! key up. ⌘K or `:` opens it to run something, `?` or ⌘/ as the keys' cheat sheet (the same list). It lists
//! what the last view pass attached under the palette, so what it shows is what the keys do there.

use std::rc::Rc;

use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text, text_input};
use sloppy_agents::fuzzy::fzf;

use crate::AppState;
use crate::actions::Action;
use crate::ui::agents::palette::marked;
use crate::ui::visual::primitives::dialog;
use crate::ui::visual::{Radius, space, t, ty};

const LIST: &str = "palette/list";

/// Open while Some: what's typed and the picked row.
#[derive(Default)]
pub struct Palette {
    pub query: TextEdit,
    pub picked: usize,
}

/// The window's keys for it: ⌘K / `:` and `?` / ⌘/ open it (it closes on Escape, as a dialog does, and on ⌘K).
pub fn actions() -> [Action; 1] {
    [Action::new("palette.open", "Show the commands and their keys", |s, _| {
        let mut query = TextEdit::default();
        query.focused = true;
        s.shell.palette = Some(Palette { query, picked: 0 });
    })
    .keys(&["mod+k", "shift+;", "shift+/", "mod+/"])]
}

/// What's listed for `query`: the actions that can run, one row per label (actions that read the same do the same:
/// `g r` and ⌃⌘2 both "Go to To review"), with every key of theirs; fuzzy-matched on the label, best first, the
/// page's order kept among equals; with no query, all of them in the page's order. The palette's own are left out.
pub fn found(s: &AppState, all: &[Action], query: &str) -> Vec<(Action, String, Vec<usize>)> {
    let mut rows: Vec<(Action, Vec<String>)> = Vec::new();
    for a in all.iter().filter(|a| !a.id.starts_with("palette.") && a.available(s)) {
        let keys = a.aria_keys().unwrap_or_default();
        let keys = keys.split(' ').filter(|k| !k.is_empty()).map(String::from);
        match rows.iter_mut().find(|(r, _)| r.label == a.label) {
            Some((_, ks)) => ks.extend(keys.filter(|k| !ks.contains(k)).collect::<Vec<_>>()),
            None => rows.push((a.clone(), keys.collect())),
        }
    }
    let m = fzf(query);
    let mut hits: Vec<(i32, usize, Action, String, Vec<usize>)> = rows
        .into_iter()
        .enumerate()
        .filter_map(|(i, (a, keys))| {
            let hit = m(&a.label)?;
            Some((hit.score, i, a, keys.join(" "), hit.positions))
        })
        .collect();
    hits.sort_by_key(|h| (std::cmp::Reverse(h.0), h.1));
    hits.into_iter().map(|(_, _, a, k, p)| (a, k, p)).collect()
}

fn shut(s: &mut AppState) {
    s.shell.palette = None;
}

fn run(s: &mut AppState, tx: &mut Tx, a: &Action) {
    shut(s);
    a.run(s, tx);
}

/// The palette over the page, while open: the page's actions listed (`list`, read before the palette's layer
/// covers them).
pub fn palette(s: &AppState) -> Option<[El; 2]> {
    let p = s.shell.palette.as_ref()?;
    let t = t();
    // in the order the page attached them, its own before the title bar's tabs (`list` is newest first)
    let mut all = s.actions.list(s.actions.top_layer());
    all.reverse();
    let _layer = s.actions.push_layer();
    // ⌘K again closes it, as the page's own finder did
    s.actions
        .attach([Action::new("palette.close", "Close the palette", |s, _| shut(s)).keys(&["mod+k"])]);
    let hits = Rc::new(found(s, &all, &p.query.text));
    let n = hits.len();
    let picked = p.picked.min(n.saturating_sub(1));
    let keyed = hits.clone();
    let field = text_input(&p.query, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("palette#field")
        .role("combobox")
        .label("Find a command")
        .placeholder("Find a command", t.faint)
        .w_full()
        .py(space::centre_y(48.0, TextStyle::new(14.0, 400.0)))
        .px(16.0)
        .on_edit(|s: &mut AppState| &mut s.shell.palette.get_or_insert_with(Palette::default).query)
        .on_input_change(|s: &mut AppState, _: &mut Tx| {
            if let Some(p) = &mut s.shell.palette {
                p.picked = 0;
            }
        })
        .on_input_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
            let ctrl = ev.mods.ctrl && !ev.mods.cmd;
            let step = match &ev.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::Text(c) if ctrl && c == "n" => 1,
                Key::Text(c) if ctrl && c == "p" => -1,
                Key::Enter => {
                    let i = s
                        .shell
                        .palette
                        .as_ref()
                        .map_or(0, |p| p.picked.min(n.saturating_sub(1)));
                    if let Some((a, _, _)) = keyed.get(i) {
                        run(s, tx, a);
                    }
                    return true;
                }
                _ => return false,
            };
            if let (Some(p), true) = (&mut s.shell.palette, n > 0) {
                p.picked = (p.picked.min(n - 1) as i64 + step).rem_euclid(n as i64) as usize;
                tx.scroll_into_view(format!("{LIST}/{}", p.picked));
            }
            true
        });
    let rows: Vec<El> = hits
        .iter()
        .enumerate()
        .map(|(i, (a, keys, at))| {
            let on = i == picked;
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
                    marked(&a.label, at, ty::ROW)
                        .color(if on { t.fg } else { t.muted })
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    text(keys.clone())
                        .font(TextStyle::new(11.0, 400.0).mono())
                        .color(t.muted),
                );
            if on {
                r = r.fill(t.subtle);
            }
            let a = a.clone();
            r.on_hover(move |s: &mut AppState| {
                if let Some(p) = &mut s.shell.palette {
                    p.picked = i;
                }
            })
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| run(s, tx, &a))
        })
        .collect();
    let list = if rows.is_empty() {
        col().w_full().px(12.0).py(24.0).items_center().child(
            text("No command matches")
                .key("palette/empty")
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
        .children(["↑↓ to pick", "↵ to run", "esc to close"].map(|x| text(x).font(ty::META).color(t.muted)))
        .child(rune::el().grow(1.0))
        .child(text("what the keys do here").font(ty::META).color(t.muted));
    let rule = || rune::el().w_full().h(1.0).fill(t.line).a11y_hidden();
    let card = col()
        .label("Commands")
        .child(field)
        .child(rule())
        .child(list)
        .child(rule())
        .child(foot);
    Some(dialog("palette", Some(2.0 * 44.0 + space::GAP), 640.0, card, shut))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row per label, with every key that does it; what can't run, and the palette's own, aren't listed.
    #[test]
    fn rows_merge_by_label_and_leave_out_what_cant_run() {
        let s = AppState::default();
        let a = |id: &str, label: &str, keys: &[&str]| Action::new(id, label, |_, _| ()).keys(keys);
        let all = [
            a("place.2", "Go to To review", &["mod+ctrl+2"]),
            a("goto.r", "Go to To review", &["g r"]),
            a("off", "Close the sidebar", &["escape"]).when(|_| false),
            a("palette.open", "Show the commands and their keys", &["mod+k"]),
        ];
        let rows: Vec<(String, String)> = found(&s, &all, "").into_iter().map(|(a, k, _)| (a.label, k)).collect();
        let keys = Action::new("k", "K", |_, _| ()).keys(&["mod+ctrl+2"]).hint().unwrap();
        assert_eq!(rows, [("Go to To review".to_string(), format!("{keys} g r"))]);
    }
}
