//! The part of libghostty-vt's C API this crate calls, declared by hand from the 1.0.1 headers
//! (`.cache/ghostty-vt/<version>/Headers`). The C ABI is stable from 1.0: values and layouts here
//! hold for every 1.x. Struct sizes and offsets were checked against the C compiler; the tests in
//! `lib.rs` fail if a key or a layout is wrong.
// ponytail: hand-written for ~30 functions; generate with bindgen (checked in) if this grows past what's easy to eyeball

use std::ffi::{c_int, c_void};

pub type Handle = *mut c_void;

pub const SUCCESS: c_int = 0;
pub const OUT_OF_SPACE: c_int = -3;

// GhosttyTerminalOption
pub const TERMINAL_OPT_USERDATA: c_int = 1;
pub const TERMINAL_OPT_WRITE_PTY: c_int = 2;
pub const TERMINAL_OPT_COLOR_FOREGROUND: c_int = 12;
pub const TERMINAL_OPT_COLOR_BACKGROUND: c_int = 13;
pub const TERMINAL_OPT_COLOR_PALETTE: c_int = 15;
// GhosttyTerminalData
pub const TERMINAL_DATA_COLOR_PALETTE_DEFAULT: c_int = 25;
pub const TERMINAL_OPT_SCROLLBACK_MAX_LINES: c_int = 29;

// GhosttyTerminalScrollViewportTag
pub const SCROLL_VIEWPORT_BOTTOM: c_int = 1;
pub const SCROLL_VIEWPORT_DELTA: c_int = 2;

// GhosttyRenderStateData
pub const RENDER_COLS: c_int = 1;
pub const RENDER_ROWS: c_int = 2;
pub const RENDER_ROW_ITERATOR: c_int = 4;
pub const RENDER_COLOR_BACKGROUND: c_int = 5;
pub const RENDER_COLOR_FOREGROUND: c_int = 6;
pub const RENDER_CURSOR_VISUAL_STYLE: c_int = 10;
pub const RENDER_CURSOR_VISIBLE: c_int = 11;
pub const RENDER_CURSOR_BLINKING: c_int = 12;
pub const RENDER_CURSOR_VIEWPORT_HAS_VALUE: c_int = 14;
pub const RENDER_CURSOR_VIEWPORT_X: c_int = 15;
pub const RENDER_CURSOR_VIEWPORT_Y: c_int = 16;

// GhosttyRenderStateRowData
pub const ROW_CELLS: c_int = 3;

// GhosttyRenderStateRowCellsData
pub const CELLS_RAW: c_int = 1;
pub const CELLS_STYLE: c_int = 2;
pub const CELLS_BG_COLOR: c_int = 5;
pub const CELLS_FG_COLOR: c_int = 6;
pub const CELLS_GRAPHEMES_UTF8: c_int = 9;

// GhosttyCellData, GhosttyCellWide
pub const CELL_WIDE: c_int = 3;
pub const WIDE_WIDE: c_int = 1;
pub const WIDE_SPACER_TAIL: c_int = 2;

// GhosttyStyleFlags
pub const STYLE_BOLD: u16 = 1 << 0;
pub const STYLE_ITALIC: u16 = 1 << 1;
pub const STYLE_FAINT: u16 = 1 << 2;
pub const STYLE_INVERSE: u16 = 1 << 4;
pub const STYLE_INVISIBLE: u16 = 1 << 5;
pub const STYLE_STRIKETHROUGH: u16 = 1 << 6;
pub const STYLE_UNDERLINE_MASK: u16 = 0x7 << 8;

// GhosttyKeyAction, GhosttyMods
pub const KEY_ACTION_PRESS: c_int = 1;
pub const MODS_SHIFT: u16 = 1 << 0;
pub const MODS_CTRL: u16 = 1 << 1;
pub const MODS_ALT: u16 = 1 << 2;
pub const MODS_SUPER: u16 = 1 << 3;

/// GhosttyStyleColor: a tag byte and a 3-byte union (palette index or rgb).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct StyleColor {
    pub tag: u8,
    pub value: [u8; 3],
}

/// GhosttyStyle: 16 bytes, `flags` at 12.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Style {
    pub fg: StyleColor,
    pub bg: StyleColor,
    pub underline: StyleColor,
    pub flags: u16,
    pub reserved: u16,
}

/// GhosttyString, passed by value.
#[repr(C)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

/// GhosttyBuffer.
#[repr(C)]
pub struct Buffer {
    pub ptr: *mut u8,
    pub cap: usize,
    pub len: usize,
}

/// GhosttyTerminalScrollViewport: the tag, then a 16-byte union at 8 (`delta` is its first word).
#[repr(C)]
pub struct ScrollViewport {
    pub tag: c_int,
    pub value: [isize; 2],
}

pub type WritePtyFn = extern "C" fn(terminal: Handle, userdata: *mut c_void, data: *const u8, len: usize);

unsafe extern "C" {
    pub fn ghostty_terminal_new(allocator: *const c_void, out: *mut Handle, cols: u16, rows: u16) -> c_int;
    pub fn ghostty_terminal_free(terminal: Handle);
    pub fn ghostty_terminal_resize(terminal: Handle, cols: u16, rows: u16, cell_w_px: u32, cell_h_px: u32) -> c_int;
    pub fn ghostty_terminal_set(terminal: Handle, option: c_int, value: *const c_void) -> c_int;
    pub fn ghostty_terminal_get(terminal: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_terminal_vt_write(terminal: Handle, data: *const u8, len: usize);
    pub fn ghostty_terminal_scroll_viewport(terminal: Handle, behavior: ScrollViewport) -> c_int;

    pub fn ghostty_render_state_new(allocator: *const c_void, out: *mut Handle) -> c_int;
    pub fn ghostty_render_state_free(state: Handle);
    pub fn ghostty_render_state_update(state: Handle, terminal: Handle) -> c_int;
    pub fn ghostty_render_state_get(state: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_render_state_row_iterator_new(allocator: *const c_void, out: *mut Handle) -> c_int;
    pub fn ghostty_render_state_row_iterator_free(iterator: Handle);
    pub fn ghostty_render_state_row_iterator_next(iterator: Handle) -> bool;
    pub fn ghostty_render_state_row_get(iterator: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_render_state_row_cells_new(allocator: *const c_void, out: *mut Handle) -> c_int;
    pub fn ghostty_render_state_row_cells_free(cells: Handle);
    pub fn ghostty_render_state_row_cells_next(cells: Handle) -> bool;
    pub fn ghostty_render_state_row_cells_get(cells: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_cell_get(cell: u64, data: c_int, out: *mut c_void) -> c_int;

    pub fn ghostty_key_encoder_new(allocator: *const c_void, out: *mut Handle) -> c_int;
    pub fn ghostty_key_encoder_free(encoder: Handle);
    pub fn ghostty_key_encoder_set_from_terminal(encoder: Handle, terminal: Handle) -> c_int;
    pub fn ghostty_key_encoder_encode(
        encoder: Handle,
        event: Handle,
        buf: *mut u8,
        len: usize,
        written: *mut usize,
    ) -> c_int;
    pub fn ghostty_key_event_new(allocator: *const c_void, out: *mut Handle) -> c_int;
    pub fn ghostty_key_event_free(event: Handle);
    pub fn ghostty_key_event_set_action(event: Handle, action: c_int) -> c_int;
    pub fn ghostty_key_event_set_key(event: Handle, key: c_int) -> c_int;
    pub fn ghostty_key_event_set_mods(event: Handle, mods: u16) -> c_int;
    pub fn ghostty_key_event_set_utf8(event: Handle, utf8: Str) -> c_int;
    pub fn ghostty_key_event_set_unshifted_codepoint(event: Handle, codepoint: u32) -> c_int;
}
