//! owner: D8-WP7 — 80 §7.6 R107: terminal widget, on libghostty-vt (`sloppy-term`)
// ponytail: a first cut — no selection or copy, no paste, no mouse reporting, no cursor blink, no IME
// composition; of the 16 colours only red and green are the theme's (R107 has each)

use futures::StreamExt;
use rune::color::{srgb_decode, srgb_encode};
use rune::{Cx, El, Family, Key, KeyEvent, TextStyle, Tx, col, el, row, text};
use sloppy_core::Result;
use sloppy_core::types::TerminalEvent;
use sloppy_term::{CursorShape, Mods, Rgb, Run, Screen, Terminal};

use super::Handler;
use super::page::bridge;
use super::terminal_look::{Look, ghostty};
use crate::AppState;
use crate::bridge::LiveHandle;
use crate::ui::visual::t;

const SIZE: f32 = 12.0;
/// R107
const SCROLLBACK: usize = 10_000;

/// The one terminal on screen: its emulator, what it last drew and the stream feeding it.
#[derive(Default)]
pub struct TerminalViewState {
    id: String,
    term: Option<Terminal>,
    screen: Option<Screen>,
    feed: Option<LiveHandle>,
    on_exit: Option<Handler>,
}

/// What a cell is drawn with: the app's mono font, or the Ghostty config's font and size.
#[derive(Clone, Copy)]
struct Cells {
    font: TextStyle,
    w: f32,
    h: f32,
}

fn cells(look: &Look) -> Cells {
    let size = look.size.unwrap_or(SIZE);
    let h = (size * 4.0 / 3.0).ceil();
    let mono = TextStyle::new(size, 400.0).mono().lh(h);
    let wide = |f: TextStyle| rune::text::advance("W", f);
    // a family that isn't installed falls back to the sans font, which makes no grid
    let font = look
        .font
        .map(|name| mono.family(Family::Named(name)))
        .filter(|f| rune::text::advance("i", *f) == wide(*f))
        .unwrap_or(mono);
    Cells { font, w: wide(font), h }
}

/// The columns and rows a widget `w` by `h` holds, for starting a shell at the size it'll be shown in.
pub fn cells_in(w: f32, h: f32) -> (u16, u16) {
    let c = cells(ghostty(t().dark));
    ((w / c.w) as u16, (h / c.h) as u16)
}

/// What's behind the cells, for whoever frames the widget.
pub fn background() -> rune::Color {
    let t = t();
    ghostty(t.dark).bg.map_or(t.sidebar, color)
}

/// R107: the terminal `id`, fed by `watch_terminal(id)`; `on_exit` runs when it ends.
pub fn terminal_view(s: &AppState, cx: &mut Cx<AppState>, id: &str, on_exit: Handler) -> El {
    let t = t();
    let v = &s.agents.terminal_view;
    let look = ghostty(t.dark);
    let c = cells(look);
    let mut grid = col().key("terminal/grid");
    if let Some(screen) = v.screen.as_ref().filter(|_| v.id == id) {
        if let Some(at) = screen.cursor {
            let ink = look.cursor.or(look.fg).map_or(t.fg, color);
            let (x, y) = (f32::from(at.x) * c.w, f32::from(at.y) * c.h);
            let cursor = el().key("terminal/cursor");
            // a block is under the text, so the character it's on still reads
            grid = grid.child(match at.shape {
                CursorShape::Block => cursor.absolute(x, y).size(c.w, c.h).fill(ink.alpha(0.4)),
                CursorShape::Bar => cursor.absolute(x, y).size(2.0, c.h).fill(ink),
                CursorShape::Underline => cursor.absolute(x, y + c.h - 2.0).size(c.w, 2.0).fill(ink),
                CursorShape::Hollow => cursor.absolute(x, y).size(c.w, c.h).border(1.0, ink),
            });
        }
        for line in &screen.lines {
            grid = grid.child(row().h(c.h).children(line.iter().map(|run| run_el(run, c))));
        }
    }
    // keyed by the terminal: layout is only reported when it changes, so another terminal in the same place
    // would never start; under a new parent the widget is built again
    let slot = col().key(format!("terminal/of/{id}")).w_full().grow(1.0).min_h(0.0);
    let id = id.to_string();
    // a column: a row would stretch the grid to the panel's height
    let view = col()
        .key("terminal")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_rounded(0.0)
        // a screen is replaced, not moved: no fades or springs between two of them
        .instant_changes()
        .focusable(true)
        .on_key(key)
        .on_layout_tx(move |s: &mut AppState, [_, _, w, h], _: &mut Tx| {
            fit(s, &id, &on_exit, c, (w / c.w) as u16, (h / c.h) as u16)
        })
        .child(grid);
    slot.child(view)
}

fn run_el(run: &Run, c: Cells) -> El {
    let w = f32::from(run.cells) * c.w;
    if run.bg.is_none() && !run.underline && !run.strike && run.text.trim().is_empty() {
        return el().w(w);
    }
    let mut fg = color(run.fg);
    if run.faint {
        fg = fg.alpha(0.6);
    }
    let mut cell = el().w(w).h(c.h);
    let drawn = run
        .text
        .chars()
        .next()
        .and_then(|ch| super::terminal_shapes::shape(ch, w, c.h, fg));
    cell = if let Some(shape) = drawn {
        // lines, blocks and powerline shapes fill their cell, where a font's would leave seams
        cell.child(rune::canvas(shape).size(w, c.h).absolute(0.0, 0.0))
    } else if run.text.starts_with(sloppy_term::is_icon) {
        // an icon or a powerline shape, which the text fonts don't have: from the embedded symbols font, in
        // the middle of its cell
        let symbols = c.font.family(Family::Named(sloppy_term::SYMBOLS_FAMILY));
        cell.justify_center().child(text(&run.text).font(symbols).color(fg))
    } else {
        let font = TextStyle {
            weight: if run.bold { 700.0 } else { 400.0 },
            italic: run.italic,
            ..c.font
        };
        cell.child(text(&run.text).font(font).color(fg))
    };
    let rule = |y: f32| el().absolute(0.0, y).size(w, 1.0).fill(fg);
    if run.underline {
        cell = cell.child(rule(c.h - 2.0));
    }
    if run.strike {
        cell = cell.child(rule((c.h / 2.0).floor()));
    }
    match run.bg {
        Some(bg) => cell.fill(color(bg)),
        None => cell,
    }
}

fn color(c: Rgb) -> rune::Color {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| srgb_decode(f32::from(v) / 255.0));
    rune::Color { r, g, b, a: 1.0 }
}

fn rgb(c: rune::Color) -> Rgb {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (srgb_encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8);
    Rgb { r, g, b }
}

/// Runs when the widget is laid out: starts the terminal `id` if it isn't the one running, and keeps the
/// emulator and the shell as many cells as fit.
fn fit(s: &mut AppState, id: &str, on_exit: &Handler, c: Cells, cols: u16, rows: u16) {
    if cols == 0 || rows == 0 {
        return;
    }
    let t = t();
    let look = ghostty(t.dark);
    let (fg, bg) = (look.fg.unwrap_or(rgb(t.fg)), look.bg.unwrap_or(rgb(t.sidebar)));
    // on the app's own background red and green are the theme's, which are made to read on it
    let (del, add) = (rgb(t.del), rgb(t.add));
    let own = [(1, del), (9, del), (2, add), (10, add)];
    let palette = if look.bg.is_none() && look.palette.is_empty() {
        &own[..]
    } else {
        &look.palette[..]
    };
    let b = bridge(s);
    let v = &mut s.agents.terminal_view;
    if v.id != id || v.term.is_none() {
        // a remount starts from a fresh emulator: the stream replays the shell's buffer
        let watched = id.to_string();
        *v = TerminalViewState {
            id: id.to_string(),
            term: Some(Terminal::new(cols, rows, SCROLLBACK)),
            screen: None,
            on_exit: Some(on_exit.clone()),
            feed: Some(b.every(
                move |_| match sloppy_agents::watch_terminal(&watched) {
                    Ok(events) => events.map(Ok).boxed(),
                    Err(e) => futures::stream::once(async { Err(e) }).boxed(),
                },
                land,
            )),
        };
    }
    let Some(term) = v.term.as_mut() else { return };
    term.set_colors(fg, bg, palette);
    if v.screen.as_ref().is_none_or(|x| (x.cols, x.rows) != (cols, rows)) {
        term.resize(cols, rows, c.w as u32, c.h as u32);
        let _ = sloppy_agents::size_terminal(id, cols, rows);
        v.screen = Some(term.screen());
    }
}

/// The shell's output, in order; its exit ends the stream and tells the panel.
fn land(s: &mut AppState, tx: &mut Tx, events: Vec<Result<TerminalEvent>>) {
    tx.instant();
    let v = &mut s.agents.terminal_view;
    let Some(term) = v.term.as_mut() else { return };
    let mut exited = false;
    for event in events {
        match event {
            Ok(TerminalEvent::Data(bytes)) => {
                let replies = term.feed(&bytes);
                if !replies.is_empty() {
                    let _ = sloppy_agents::type_in_terminal(&v.id, &replies);
                }
            }
            Ok(TerminalEvent::Exit(_)) | Err(_) => exited = true,
        }
    }
    v.screen = Some(term.screen());
    if exited {
        v.feed = None;
        if let Some(on_exit) = v.on_exit.clone() {
            on_exit(s, tx);
        }
    }
}

/// Every key but a ⌘ chord is the shell's, Tab and Escape included.
/// A key typed while the keyboard is in the terminal pane (⌘J, ⌃J) though nothing has the focus: the shell's, as if
/// the terminal had it. Rune can focus only a text field from code, not the terminal.
pub fn type_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    key(s, ev, tx)
}

fn key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let v = &mut s.agents.terminal_view;
    let Some(term) = v.term.as_mut() else { return false };
    if ev.mods.cmd {
        return false;
    }
    use sloppy_term::Key as K;
    let (key, typed) = match &ev.key {
        Key::Text(typed) => match typed.chars().next() {
            Some(c) => (K::Char(c), typed.as_str()),
            None => return false,
        },
        Key::Enter => (K::Enter, ""),
        Key::Backspace => (K::Backspace, ""),
        Key::Delete => (K::Delete, ""),
        Key::Tab => (K::Tab, ""),
        Key::Escape => (K::Escape, ""),
        Key::Left => (K::Left, ""),
        Key::Right => (K::Right, ""),
        Key::Up => (K::Up, ""),
        Key::Down => (K::Down, ""),
        Key::Home => (K::Home, ""),
        Key::End => (K::End, ""),
        Key::PageUp => (K::PageUp, ""),
        Key::PageDown => (K::PageDown, ""),
        Key::Insert => (K::Insert, ""),
        Key::Function(n) => (K::F(*n), ""),
        _ => return false,
    };
    let mods = Mods {
        shift: ev.mods.shift,
        ctrl: ev.mods.ctrl,
        alt: ev.mods.alt,
        cmd: false,
    };
    // with Ctrl the key is a control code, not what it would have typed
    let bytes = term.encode_key(key, mods, if ev.mods.ctrl { "" } else { typed });
    if bytes.is_empty() {
        return false;
    }
    // only for a key that's the shell's: a ⌘ chord passed on keeps its own motion
    tx.instant();
    term.scroll_to_bottom();
    let _ = sloppy_agents::type_in_terminal(&v.id, &bytes);
    true
}
