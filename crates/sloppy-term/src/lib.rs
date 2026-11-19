//! A terminal emulator's state, with no drawing and no process: bytes from a shell go in, a screen of
//! styled runs comes out, and keys are encoded to the bytes the shell expects. It's libghostty-vt,
//! the official static library (`scripts/fetch-ghostty.sh`), behind the few calls the app needs.
//!
//! A [`Terminal`] is `!Send`: the library keeps a terminal on the thread that made it.

mod ffi;

use std::ffi::{c_int, c_void};
use std::ptr::null;

use ffi::Handle;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(C)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// Symbols Nerd Font Mono (MIT), which has the icons and powerline shapes shell prompts use and text fonts
/// don't; Ghostty embeds the same font. Whoever draws registers it and draws [`is_icon`] runs in its family.
pub const SYMBOLS_FONT: &[u8] = include_bytes!(env!("NERD_SYMBOLS"));
pub const SYMBOLS_FAMILY: &str = "Symbols Nerd Font Mono";

/// A Private Use Area character: an icon or a powerline shape of a Nerd Font.
pub fn is_icon(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..)
}

/// A character that's a [`Run`] of its own, so whoever draws can keep it in its cell: an icon, from a symbols
/// font, or a box-drawing or block character, which terminals draw themselves so that cells join.
pub fn own_cell(c: char) -> bool {
    is_icon(c) || matches!(c, '\u{2500}'..='\u{259f}')
}

/// Cells next to each other on a row that are drawn alike.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    /// The column it starts at; a wide character takes two.
    pub col: u16,
    pub cells: u16,
    pub text: String,
    /// Resolved: the default, the palette, inverse and invisible are applied.
    pub fg: Rgb,
    /// `None` is the screen's background.
    pub bg: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub underline: bool,
    pub strike: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorShape {
    Bar,
    Block,
    Underline,
    Hollow,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cursor {
    pub x: u16,
    pub y: u16,
    pub shape: CursorShape,
    pub blinking: bool,
}

/// What to draw: the viewport, top row first.
#[derive(Clone, PartialEq, Debug)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    pub fg: Rgb,
    pub bg: Rgb,
    /// `None` while the program hides it or it's scrolled out of view.
    pub cursor: Option<Cursor>,
    pub lines: Vec<Vec<Run>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// A key that types: the character without modifiers' effect where known (`c` for Ctrl+C).
    Char(char),
    Enter,
    Backspace,
    Delete,
    Tab,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    /// F1 to F25.
    F(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
}

pub struct Terminal {
    term: Handle,
    render: Handle,
    rows: Handle,
    cells: Handle,
    encoder: Handle,
    event: Handle,
    /// What the terminal answers a program's queries with, filled by `on_write_pty` during `feed`.
    /// A raw `Box`: the library holds this pointer as the callback's userdata.
    replies: *mut Vec<u8>,
}

extern "C" fn on_write_pty(_terminal: Handle, userdata: *mut c_void, data: *const u8, len: usize) {
    // SAFETY: userdata is `Terminal::replies`, alive until `Drop`; the library calls this only inside
    // `ghostty_terminal_vt_write`, with `len` readable bytes at `data`.
    unsafe { (*userdata.cast::<Vec<u8>>()).extend_from_slice(std::slice::from_raw_parts(data, len)) }
}

fn new_handle(make: unsafe extern "C" fn(*const c_void, *mut Handle) -> c_int) -> Handle {
    let mut handle = std::ptr::null_mut();
    // SAFETY: every `_new` takes a NULL allocator (the default) and writes one handle.
    let result = unsafe { make(null(), &mut handle) };
    assert!(
        result == ffi::SUCCESS && !handle.is_null(),
        "libghostty-vt: out of memory"
    );
    handle
}

impl Terminal {
    /// `scrollback` is in lines.
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Self {
        let mut term = std::ptr::null_mut();
        let replies = Box::into_raw(Box::<Vec<u8>>::default());
        // SAFETY: plain constructor calls; option values are read during the call, except the
        // userdata pointer and the callback, which outlive the terminal (freed after it in `Drop`).
        unsafe {
            let result = ffi::ghostty_terminal_new(null(), &mut term, cols.max(1), rows.max(1));
            assert!(
                result == ffi::SUCCESS && !term.is_null(),
                "libghostty-vt: out of memory"
            );
            ffi::ghostty_terminal_set(term, ffi::TERMINAL_OPT_USERDATA, replies.cast());
            ffi::ghostty_terminal_set(
                term,
                ffi::TERMINAL_OPT_WRITE_PTY,
                on_write_pty as ffi::WritePtyFn as *const c_void,
            );
            ffi::ghostty_terminal_set(
                term,
                ffi::TERMINAL_OPT_SCROLLBACK_MAX_LINES,
                (&raw const scrollback).cast(),
            );
        }
        Self {
            term,
            render: new_handle(ffi::ghostty_render_state_new),
            rows: new_handle(ffi::ghostty_render_state_row_iterator_new),
            cells: new_handle(ffi::ghostty_render_state_row_cells_new),
            encoder: new_handle(ffi::ghostty_key_encoder_new),
            event: new_handle(ffi::ghostty_key_event_new),
            replies,
        }
    }

    /// The shell's output. Returns what to write back to the shell: answers to its queries (cursor
    /// position, device attributes…), mostly empty.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        // SAFETY: a live terminal and a readable slice; `replies` is only touched by the callback
        // inside this call, and taken after it returns.
        unsafe {
            ffi::ghostty_terminal_vt_write(self.term, bytes.as_ptr(), bytes.len());
            std::mem::take(&mut *self.replies)
        }
    }

    /// The cell size in pixels is what programs asking for the window's size are told.
    pub fn resize(&mut self, cols: u16, rows: u16, cell_w: u32, cell_h: u32) {
        // SAFETY: a live terminal.
        unsafe { ffi::ghostty_terminal_resize(self.term, cols.max(1), rows.max(1), cell_w, cell_h) };
    }

    /// The colours of unstyled text, and `palette`'s entries of the 256 colours over the library's own.
    pub fn set_colors(&mut self, fg: Rgb, bg: Rgb, palette: &[(u8, Rgb)]) {
        let mut all = [Rgb::default(); 256];
        // SAFETY: each value is copied during its call; `all` is the 256 colours the getter writes.
        unsafe {
            ffi::ghostty_terminal_set(self.term, ffi::TERMINAL_OPT_COLOR_FOREGROUND, (&raw const fg).cast());
            ffi::ghostty_terminal_set(self.term, ffi::TERMINAL_OPT_COLOR_BACKGROUND, (&raw const bg).cast());
            // back to the built-in ones first, so an entry no longer given isn't kept
            ffi::ghostty_terminal_set(self.term, ffi::TERMINAL_OPT_COLOR_PALETTE, null());
            if palette.is_empty() {
                return;
            }
            let got = ffi::ghostty_terminal_get(
                self.term,
                ffi::TERMINAL_DATA_COLOR_PALETTE_DEFAULT,
                all.as_mut_ptr().cast(),
            );
            if got != ffi::SUCCESS {
                return;
            }
            for (i, c) in palette {
                all[usize::from(*i)] = *c;
            }
            ffi::ghostty_terminal_set(self.term, ffi::TERMINAL_OPT_COLOR_PALETTE, all.as_ptr().cast());
        }
    }

    /// Scrolls the viewport through the scrollback: negative is up, toward older lines.
    pub fn scroll(&mut self, lines: isize) {
        self.scroll_viewport(ffi::SCROLL_VIEWPORT_DELTA, lines);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll_viewport(ffi::SCROLL_VIEWPORT_BOTTOM, 0);
    }

    fn scroll_viewport(&mut self, tag: c_int, delta: isize) {
        // SAFETY: a live terminal; the struct is passed by value.
        unsafe { ffi::ghostty_terminal_scroll_viewport(self.term, ffi::ScrollViewport { tag, value: [delta, 0] }) };
    }

    pub fn screen(&mut self) -> Screen {
        // SAFETY: a live render state and terminal.
        unsafe { ffi::ghostty_render_state_update(self.render, self.term) };
        let (fg, bg): (Rgb, Rgb) = (
            self.get(ffi::RENDER_COLOR_FOREGROUND),
            self.get(ffi::RENDER_COLOR_BACKGROUND),
        );
        let cursor = (self.get::<bool>(ffi::RENDER_CURSOR_VISIBLE)
            && self.get::<bool>(ffi::RENDER_CURSOR_VIEWPORT_HAS_VALUE))
        .then(|| Cursor {
            x: self.get(ffi::RENDER_CURSOR_VIEWPORT_X),
            y: self.get(ffi::RENDER_CURSOR_VIEWPORT_Y),
            shape: match self.get::<c_int>(ffi::RENDER_CURSOR_VISUAL_STYLE) {
                0 => CursorShape::Bar,
                2 => CursorShape::Underline,
                3 => CursorShape::Hollow,
                _ => CursorShape::Block,
            },
            blinking: self.get(ffi::RENDER_CURSOR_BLINKING),
        });
        let mut lines = Vec::new();
        // SAFETY: the iterator and the cells are this terminal's own, filled from the render state
        // just updated and read before the next update; each `out` is the type its key documents.
        unsafe {
            ffi::ghostty_render_state_get(self.render, ffi::RENDER_ROW_ITERATOR, (&raw mut self.rows).cast());
            while ffi::ghostty_render_state_row_iterator_next(self.rows) {
                ffi::ghostty_render_state_row_get(self.rows, ffi::ROW_CELLS, (&raw mut self.cells).cast());
                lines.push(self.row(fg, bg));
            }
        }
        Screen {
            cols: self.get(ffi::RENDER_COLS),
            rows: self.get(ffi::RENDER_ROWS),
            fg,
            bg,
            cursor,
            lines,
        }
    }

    /// One value of the render state; `T` is the type the key documents.
    fn get<T: Default>(&self, key: c_int) -> T {
        let mut out = T::default();
        // SAFETY: callers pair each key with its documented type; on failure `out` stays the default.
        unsafe { ffi::ghostty_render_state_get(self.render, key, (&raw mut out).cast()) };
        out
    }

    /// The runs of the row `self.cells` was just filled with.
    ///
    /// # Safety
    /// `self.cells` holds a row of the current render state.
    unsafe fn row(&self, default_fg: Rgb, default_bg: Rgb) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut col = 0u16;
        // SAFETY: as the function's contract; each `out` is the type its key documents.
        unsafe {
            while ffi::ghostty_render_state_row_cells_next(self.cells) {
                let at = col;
                col += 1;
                let (mut raw, mut wide) = (0u64, 0 as c_int);
                ffi::ghostty_render_state_row_cells_get(self.cells, ffi::CELLS_RAW, (&raw mut raw).cast());
                ffi::ghostty_cell_get(raw, ffi::CELL_WIDE, (&raw mut wide).cast());
                if wide == ffi::WIDE_SPACER_TAIL {
                    continue; // the second column of the wide character before it
                }
                let mut style = ffi::Style::default();
                ffi::ghostty_render_state_row_cells_get(self.cells, ffi::CELLS_STYLE, (&raw mut style).cast());
                let color = |key| {
                    let mut rgb = Rgb::default();
                    let result = ffi::ghostty_render_state_row_cells_get(self.cells, key, (&raw mut rgb).cast());
                    (result == ffi::SUCCESS).then_some(rgb)
                };
                let (mut fg, mut bg) = (
                    color(ffi::CELLS_FG_COLOR).unwrap_or(default_fg),
                    color(ffi::CELLS_BG_COLOR),
                );
                if style.flags & ffi::STYLE_INVERSE != 0 {
                    (fg, bg) = (bg.unwrap_or(default_bg), Some(fg));
                }
                // ponytail: a cluster over 64 bytes draws as U+FFFD; ask again with the length it reports if one shows up
                let mut bytes = [0u8; 64];
                let mut buffer = ffi::Buffer {
                    ptr: bytes.as_mut_ptr(),
                    cap: bytes.len(),
                    len: 0,
                };
                let result = ffi::ghostty_render_state_row_cells_get(
                    self.cells,
                    ffi::CELLS_GRAPHEMES_UTF8,
                    (&raw mut buffer).cast(),
                );
                let text = match std::str::from_utf8(&bytes[..buffer.len.min(bytes.len())]) {
                    _ if style.flags & ffi::STYLE_INVISIBLE != 0 => " ",
                    Ok(text) if result == ffi::SUCCESS && !text.is_empty() => text,
                    _ if result == ffi::SUCCESS => " ",
                    _ => "\u{fffd}",
                };
                let run = Run {
                    col: at,
                    cells: if wide == ffi::WIDE_WIDE { 2 } else { 1 },
                    text: text.to_owned(),
                    fg,
                    bg,
                    bold: style.flags & ffi::STYLE_BOLD != 0,
                    italic: style.flags & ffi::STYLE_ITALIC != 0,
                    faint: style.flags & ffi::STYLE_FAINT != 0,
                    underline: style.flags & ffi::STYLE_UNDERLINE_MASK != 0,
                    strike: style.flags & ffi::STYLE_STRIKETHROUGH != 0,
                };
                match runs.last_mut() {
                    Some(last)
                        if last.col + last.cells == at
                            && last.same_look(&run)
                            && !last.text.starts_with(own_cell)
                            && !run.text.starts_with(own_cell) =>
                    {
                        last.cells += run.cells;
                        last.text.push_str(&run.text);
                    }
                    _ => runs.push(run),
                }
            }
        }
        runs
    }

    /// The bytes to write to the shell for a key press, following the modes the program has set
    /// (application cursor keys, the Kitty keyboard protocol…). `text` is what the key typed, empty for
    /// a key that types nothing or a chord that doesn't insert. Empty when the key sends nothing.
    pub fn encode_key(&mut self, key: Key, mods: Mods, text: &str) -> Vec<u8> {
        let (code, unshifted) = key_code(key);
        let bits = [
            (mods.shift, ffi::MODS_SHIFT),
            (mods.ctrl, ffi::MODS_CTRL),
            (mods.alt, ffi::MODS_ALT),
            (mods.cmd, ffi::MODS_SUPER),
        ]
        .iter()
        .fold(0, |bits, (on, bit)| if *on { bits | bit } else { bits });
        let mut out = vec![0u8; 64];
        let mut written = 0usize;
        // SAFETY: live handles; the event borrows `text` only until its text is cleared below.
        unsafe {
            ffi::ghostty_key_encoder_set_from_terminal(self.encoder, self.term);
            ffi::ghostty_key_event_set_action(self.event, ffi::KEY_ACTION_PRESS);
            ffi::ghostty_key_event_set_key(self.event, code);
            ffi::ghostty_key_event_set_mods(self.event, bits);
            ffi::ghostty_key_event_set_unshifted_codepoint(self.event, unshifted);
            ffi::ghostty_key_event_set_utf8(
                self.event,
                ffi::Str {
                    ptr: text.as_ptr(),
                    len: text.len(),
                },
            );
            let mut result =
                ffi::ghostty_key_encoder_encode(self.encoder, self.event, out.as_mut_ptr(), out.len(), &mut written);
            if result == ffi::OUT_OF_SPACE {
                out.resize(written, 0);
                result = ffi::ghostty_key_encoder_encode(
                    self.encoder,
                    self.event,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                );
            }
            ffi::ghostty_key_event_set_utf8(self.event, ffi::Str { ptr: null(), len: 0 });
            out.truncate(if result == ffi::SUCCESS { written } else { 0 });
        }
        out
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: each handle was made by its `_new` and is freed once; `replies` after the terminal
        // that calls back into it.
        unsafe {
            ffi::ghostty_key_event_free(self.event);
            ffi::ghostty_key_encoder_free(self.encoder);
            ffi::ghostty_render_state_row_cells_free(self.cells);
            ffi::ghostty_render_state_row_iterator_free(self.rows);
            ffi::ghostty_render_state_free(self.render);
            ffi::ghostty_terminal_free(self.term);
            drop(Box::from_raw(self.replies));
        }
    }
}

impl Run {
    fn same_look(&self, other: &Run) -> bool {
        (
            self.fg,
            self.bg,
            self.bold,
            self.italic,
            self.faint,
            self.underline,
            self.strike,
        ) == (
            other.fg,
            other.bg,
            other.bold,
            other.italic,
            other.faint,
            other.underline,
            other.strike,
        )
    }
}

/// `GhosttyKey` (the physical key, by its US position) and the codepoint it types unshifted.
fn key_code(key: Key) -> (c_int, u32) {
    let named = |code| (code, 0);
    match key {
        Key::Char(c) => {
            let c = c.to_ascii_lowercase();
            let code = match c {
                'a'..='z' => 20 + (c as u8 - b'a') as c_int,
                '0'..='9' => 6 + (c as u8 - b'0') as c_int,
                '`' => 1,
                '\\' => 2,
                '[' => 3,
                ']' => 4,
                ',' => 5,
                '=' => 16,
                '-' => 46,
                '.' => 47,
                '\'' => 48,
                ';' => 49,
                '/' => 50,
                ' ' => 63,
                _ => 0, // unidentified: the text carries it
            };
            (code, c as u32)
        }
        Key::Backspace => named(53),
        Key::Enter => named(58),
        Key::Tab => named(64),
        Key::Delete => named(68),
        Key::End => named(69),
        Key::Home => named(71),
        Key::Insert => named(72),
        Key::PageDown => named(73),
        Key::PageUp => named(74),
        Key::Down => named(75),
        Key::Left => named(76),
        Key::Right => named(77),
        Key::Up => named(78),
        Key::Escape => named(120),
        Key::F(n) => named(120 + n.clamp(1, 25) as c_int),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &[Run]) -> String {
        line.iter()
            .map(|r| r.text.as_str())
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    #[test]
    fn styled_text_comes_out_as_runs() {
        let mut t = Terminal::new(80, 24, 100);
        t.feed("\u{e0b0}\u{f113}x\r\n".as_bytes());
        let icons: Vec<_> = t.screen().lines[0].iter().map(|r| (r.col, r.cells)).take(3).collect();
        assert_eq!(icons, [(0, 1), (1, 1), (2, 78)], "an icon is a run of its own");
        t.feed(b"\x1b[2J\x1b[H");
        assert!(t.feed(b"Hello, \x1b[1;32mworld\x1b[0m!").is_empty());
        let s = t.screen();
        assert_eq!((s.cols, s.rows, s.lines.len()), (80, 24, 24));
        assert_eq!(text(&s.lines[0]), "Hello, world!");
        let world = s.lines[0].iter().find(|r| r.text == "world").expect("its own run");
        assert!(world.bold && world.col == 7 && world.cells == 5);
        assert_ne!(world.fg, s.fg, "green from the palette");
        assert!(!s.lines[0][0].bold && s.lines[0][0].fg == s.fg && s.lines[0][0].bg.is_none());
        assert_eq!(s.cursor.map(|c| (c.x, c.y)), Some((13, 0)));
        assert_eq!(s.lines[0].iter().map(|r| r.cells).sum::<u16>(), 80);
    }

    #[test]
    fn colors_inverse_and_wide_characters() {
        let mut t = Terminal::new(20, 4, 100);
        let (fg, bg) = (Rgb { r: 1, g: 2, b: 3 }, Rgb { r: 250, g: 251, b: 252 });
        t.set_colors(fg, bg, &[(2, Rgb { r: 9, g: 8, b: 7 })]);
        t.feed("a\u{4f60}b \x1b[7minv\x1b[0m \x1b[42mbg\x1b[0m \x1b[?25l".as_bytes());
        let s = t.screen();
        assert_eq!((s.fg, s.bg), (fg, bg));
        let line = &s.lines[0];
        assert_eq!(text(line), "a\u{4f60}b inv bg");
        assert_eq!(
            line.iter().map(|r| r.cells).sum::<u16>(),
            20,
            "the wide character counts two"
        );
        let inv = line.iter().find(|r| r.text == "inv").unwrap();
        assert_eq!((inv.col, inv.fg, inv.bg), (5, bg, Some(fg)));
        assert_eq!(
            line.iter().find(|r| r.text == "bg").unwrap().bg,
            Some(Rgb { r: 9, g: 8, b: 7 })
        );
        assert_eq!(s.cursor, None, "hidden by the program");
    }

    #[test]
    fn queries_are_answered() {
        let mut t = Terminal::new(80, 24, 100);
        assert_eq!(t.feed(b"ab\x1b[6n"), b"\x1b[1;3R");
        assert!(t.feed(b"c").is_empty());
    }

    #[test]
    fn keys_follow_the_terminal_modes() {
        let mut t = Terminal::new(80, 24, 100);
        let none = Mods::default();
        assert_eq!(t.encode_key(Key::Char('a'), none, "a"), b"a");
        assert_eq!(t.encode_key(Key::Char('\u{e9}'), none, "\u{e9}"), "\u{e9}".as_bytes());
        assert_eq!(t.encode_key(Key::Enter, none, ""), b"\r");
        assert_eq!(t.encode_key(Key::Tab, none, ""), b"\t");
        assert_eq!(t.encode_key(Key::Tab, Mods { shift: true, ..none }, ""), b"\x1b[Z");
        assert_eq!(t.encode_key(Key::Backspace, none, ""), b"\x7f");
        assert_eq!(t.encode_key(Key::Escape, none, ""), b"\x1b");
        assert_eq!(t.encode_key(Key::Char('c'), Mods { ctrl: true, ..none }, ""), b"\x03");
        assert_eq!(t.encode_key(Key::Up, none, ""), b"\x1b[A");
        assert_eq!(t.encode_key(Key::F(5), none, ""), b"\x1b[15~");
        t.feed(b"\x1b[?1h"); // application cursor keys, as vim sets
        assert_eq!(t.encode_key(Key::Up, none, ""), b"\x1bOA");
    }

    #[test]
    fn resize_and_scrollback() {
        let mut t = Terminal::new(80, 24, 1000);
        for i in 0..100 {
            t.feed(format!("line {i}\r\n").as_bytes());
        }
        assert_eq!(text(&t.screen().lines[22]), "line 99");
        t.scroll(-10);
        assert_eq!(text(&t.screen().lines[22]), "line 89");
        assert_eq!(t.screen().cursor, None, "scrolled out of view");
        t.scroll_to_bottom();
        t.resize(40, 10, 8, 16);
        let s = t.screen();
        assert_eq!((s.cols, s.rows, s.lines.len()), (40, 10, 10));
        assert_eq!(text(&s.lines[8]), "line 99");
    }
}
