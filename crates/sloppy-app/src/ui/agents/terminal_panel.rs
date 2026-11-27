//! owner: D8-WP9 — 80 §7.6 R106: TerminalPanel, a tenant of the page's right-hand panel on every view of a
//! worktree (⌘J), where R84 had it on the agents page only
// ponytail: no Run/Stop for the repo's run script yet (R106), and open isn't remembered across launches

use std::rc::Rc;

use rune::{Cx, El, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::TerminalInfo;

use super::Handler;
use super::page::bridge;
use super::terminal_view::terminal_view;
use crate::AppState;
use crate::actions::Action;
use crate::ui::chat::header::icon_button;
use crate::ui::shell::sidebar::Pane;
use crate::ui::visual::{Icon, Radius, t, ty};

/// around the cells
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 6.0;

/// The terminals of the worktree the panel last showed.
#[derive(Default)]
pub struct TerminalPanelState {
    /// "" until a worktree's are asked for
    cwd: String,
    list: Vec<TerminalInfo>,
    /// else the last one
    picked: Option<String>,
    error: String,
    /// the columns and rows the body holds, which a new shell starts at; (0, 0) before it's laid out
    size: (u16, u16),
}

/// ⌘J, from anywhere on a worktree's pages: the panel shows its terminals (or what it showed before) with the
/// keyboard in the terminal; with the keyboard there already, it hides and the keyboard goes back to the page.
pub fn toggle() -> Action {
    Action::new("terminal.toggle", "Terminal", |s, tx| {
        let inside = s.shell.pane == Pane::Terminal || tx.focused() == Some("terminal");
        if s.agents.terminal && inside {
            flip(s, tx);
            s.shell.pane = Pane::Main;
        } else {
            go_in(s, tx);
        }
    })
    .keys(&["mod+j"])
    .allow_in_inputs(true)
    .icon(Icon::Terminal)
}

/// ⌃J, as vim's window below, outside a field: the keyboard into the terminal, shown if it wasn't.
pub fn enter() -> Action {
    Action::new("terminal.enter", "Type in the terminal", go_in)
        .keys(&["ctrl+j"])
        // ⌃J is a line break in a field: Escape leaves it first
        .allow_in_inputs(false)
        .icon(Icon::Terminal)
}

fn go_in(s: &mut AppState, tx: &mut Tx) {
    if !s.agents.terminal {
        flip(s, tx);
    }
    s.shell.pane = Pane::Terminal;
    // a field would keep the keys
    tx.blur();
}

/// What closes the panel from inside it: its ×, or its last terminal closing.
pub fn hide() -> Handler {
    Rc::new(|s: &mut AppState, tx: &mut Tx| {
        if s.agents.terminal {
            flip(s, tx)
        }
    })
}

/// Shows or hides the panel, which slides; `flipped` says so to the session beside it, for a moment.
pub fn flip(s: &mut AppState, _: &mut Tx) {
    s.agents.terminal = !s.agents.terminal;
    s.agents.terminal_flipped = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
}

/// The panel was just shown or hidden: the session beside it lands at its new width at once and slides there
/// whole. Springing, a transcript whose lines wrap anew went blank, came back short of its end and slid to it.
pub fn flipped(s: &AppState) -> bool {
    s.agents
        .terminal_flipped
        .is_some_and(|until| std::time::Instant::now() < until)
}

/// R106: the worktree's terminals; `on_close` hides the panel, also after its last terminal closes.
pub fn terminal_panel(s: &AppState, cx: &mut Cx<AppState>, repo: &str, cwd: &str, on_close: Handler) -> El {
    let t = t();
    let v = &s.agents.terminal_panel;
    let shown = v.cwd == cwd;
    let list = if shown { v.list.as_slice() } else { &[] };
    let active = list.iter().find(|x| Some(&x.id) == v.picked.as_ref()).or(list.last());

    let tabs = list.iter().map(|x| {
        let on = active.is_some_and(|a| a.id == x.id);
        let (pick, shut, close) = (x.id.clone(), x.id.clone(), on_close.clone());
        let (r, c) = (repo.to_string(), cwd.to_string());
        let mut title = row().items_center().gap(6.0);
        if let Some(code) = x.exited {
            title = title.child(
                el().size(6.0, 6.0)
                    .radius(3.0)
                    .fill(t.faint)
                    .help(format!("Exited with {code}")),
            );
        }
        row()
            .key(format!("terminal-panel/tab/{}", x.id))
            .role("tab")
            .focusable(true)
            .h(28.0)
            .items_center()
            .radius(t.radius(Radius::Md))
            .pl(8.0)
            .pr(2.0)
            .gap(2.0)
            .fill(if on { t.subtle } else { t.subtle.alpha(0.0) })
            .child(title.child(text(&x.title).font(ty::UI).color(if on { t.fg } else { t.muted })))
            .on_press_tx(move |s: &mut AppState, _: &mut Tx| s.agents.terminal_panel.picked = Some(pick.clone()))
            .child(icon_button(
                format!("terminal-panel/close/{}", x.id),
                Icon::Close,
                1.5,
                "Close, stopping what it runs",
                &format!("Close {}", x.title),
                Some(Rc::new(move |s: &mut AppState, tx: &mut Tx| {
                    shut_terminal(s, tx, &r, &c, &shut, &close)
                })),
            ))
    });
    let (r, c) = (repo.to_string(), cwd.to_string());
    let add = icon_button(
        "terminal-panel/new".into(),
        Icon::Plus,
        1.5,
        "New terminal",
        "New terminal",
        Some(Rc::new(move |s: &mut AppState, _: &mut Tx| open_terminal(s, &r, &c))),
    );
    let wide = icon_button(
        "terminal-panel/wide".into(),
        Icon::Expand,
        1.75,
        if s.agents.terminal_wide {
            "Show it beside the page"
        } else {
            "Show it in the page's place"
        },
        if s.agents.terminal_wide {
            "Shrink the terminal"
        } else {
            "Expand the terminal"
        },
        Some(Rc::new(|s: &mut AppState, _: &mut Tx| {
            s.agents.terminal_wide = !s.agents.terminal_wide
        })),
    );
    let close = on_close.clone();
    let hide = icon_button(
        "terminal-panel/hide".into(),
        Icon::Close,
        1.75,
        "Hide the terminal (⌘J), leaving it running",
        "Hide the terminal",
        Some(Rc::new(move |s: &mut AppState, tx: &mut Tx| close(s, tx))),
    );
    let header = row()
        .key("terminal-panel/header")
        .h(44.0)
        .w_full()
        .items_center()
        .px(8.0)
        .gap(4.0)
        .child(row().role("tablist").min_w(0.0).shrink().gap(2.0).children(tabs))
        .child(add)
        .child(el().grow(1.0))
        .child(wide)
        .child(hide);

    let (r, c) = (repo.to_string(), cwd.to_string());
    // once per worktree shown: its terminals are asked for
    let mount = el()
        .key(format!("terminal-panel/mount/{cwd}"))
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .a11y_hidden()
        .on_layout_tx(move |s: &mut AppState, _, _: &mut Tx| load(s, &r, &c, true));

    let mut panel = col()
        .key("terminal-panel")
        .label("Terminal")
        .h_full()
        .w_full()
        .fill(t.sidebar)
        .child(mount)
        .child(header)
        .child(el().h(1.0).w_full().fill(t.line));
    if shown && !v.error.is_empty() {
        panel = panel.child(
            text(&v.error)
                .font(TextStyle { ..ty::UI })
                .color(t.del)
                .px(12.0)
                .pt(8.0)
                .wrap(),
        );
    }
    // every column down to the grid may shrink, so the grid is as tall as the panel leaves it
    let mut body = col()
        .key("terminal-panel/body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .py(PAD_Y)
        .pl(PAD_X)
        .on_layout_tx(|s: &mut AppState, [_, _, w, h], _: &mut Tx| {
            s.agents.terminal_panel.size = super::terminal_view::cells_in(w - PAD_X, h - 2.0 * PAD_Y);
        })
        .fill(super::terminal_view::background());
    if let Some(a) = active {
        let (r, c) = (repo.to_string(), cwd.to_string());
        let on_exit: Handler = Rc::new(move |s: &mut AppState, _: &mut Tx| load(s, &r, &c, false));
        body = body.child(terminal_view(s, cx, &a.id, on_exit));
    }
    // the keyboard is in it (⌘J, ⌃J): a ring over its edge, unfilled and last, so nothing in it paints over it
    let ring = (s.shell.pane == Pane::Terminal).then(|| {
        el().key("terminal-panel/focus")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(t.radius(Radius::Xxl))
            .border(1.0, t.accent)
            .inert()
    });
    panel.child(body).children(ring)
}

/// Asks for `cwd`'s terminals; one is opened when there are none and the panel was just shown for it (R106).
fn load(s: &mut AppState, repo: &str, cwd: &str, first: bool) {
    let v = &mut s.agents.terminal_panel;
    if first {
        if v.cwd == cwd {
            return;
        }
        *v = TerminalPanelState {
            cwd: cwd.to_string(),
            size: v.size,
            ..Default::default()
        };
    }
    let (r, c) = (repo.to_string(), cwd.to_string());
    let get = async move { sloppy_agents::get_terminals(&r, &c).await };
    let (r, c) = (repo.to_string(), cwd.to_string());
    bridge(s).command(get, move |s, _, got| {
        let v = &mut s.agents.terminal_panel;
        if v.cwd != c {
            return; // another worktree's by now
        }
        match got {
            Ok(list) if list.is_empty() && first => open_terminal(s, &r, &c),
            Ok(list) => v.list = list,
            Err(e) => v.error = e.to_string(),
        }
    });
}

fn open_terminal(s: &mut AppState, repo: &str, cwd: &str) {
    let (r, c, size) = (repo.to_string(), cwd.to_string(), s.agents.terminal_panel.size);
    let new = async move { sloppy_agents::new_terminal(&r, &c, false, size).await };
    let c = cwd.to_string();
    bridge(s).command(new, move |s, _, made| {
        let v = &mut s.agents.terminal_panel;
        if v.cwd != c {
            return;
        }
        match made {
            Ok(info) => {
                v.error.clear();
                v.picked = Some(info.id.clone());
                v.list.push(info);
            }
            Err(e) => v.error = e.to_string(),
        }
    });
}

fn shut_terminal(s: &mut AppState, tx: &mut Tx, repo: &str, cwd: &str, id: &str, on_close: &Handler) {
    let v = &mut s.agents.terminal_panel;
    v.list.retain(|x| x.id != id);
    if v.list.is_empty() {
        // shown again, it starts over with a shell of its own
        *v = TerminalPanelState {
            size: v.size,
            ..Default::default()
        };
        on_close(s, tx);
    }
    let (r, c, id) = (repo.to_string(), cwd.to_string(), id.to_string());
    let close = async move { sloppy_agents::close_terminal_in(&r, &c, &id).await };
    bridge(s).command(close, |s, _, closed| {
        if let Err(e) = closed {
            s.agents.terminal_panel.error = e.to_string();
        }
    });
}
