//! The C bridge to libghostty-vt (`vt/shim.c`): its structs, its
//! functions (`mz_*`) and how to read the flags it returns.

use super::MzModes;
use std::ffi::c_void;
use terminal_core::engine::{Autoscroll, Reply, Selecting, Underline};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct MzCell {
    pub(super) codepoints: [u32; 8],
    pub(super) foreground: u32,
    pub(super) background: u32,
    pub(super) flags: u16,
    pub(super) length: u8,
    pub(super) has_foreground: u8,
    pub(super) has_background: u8,
    pub(super) wide: u8,
    pub(super) selected: u8,
    pub(super) padding: u8,
}

#[repr(C)]
#[derive(Default)]
pub(super) struct MzInfo {
    pub(super) x: u16,
    pub(super) y: u16,
    pub(super) visible: u8,
    pub(super) style: u8,
    pub(super) blinking: u8,
    pub(super) foreground: u32,
    pub(super) background: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct MzImage {
    pub(super) id: u32,
    pub(super) layer: i32,
    pub(super) generation: u64,
    pub(super) z_index: i32,
    pub(super) column: i32,
    pub(super) row: i32,
    pub(super) offset_x: u32,
    pub(super) offset_y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) source_x: u32,
    pub(super) source_y: u32,
    pub(super) source_width: u32,
    pub(super) source_height: u32,
}

pub(super) enum ShimTerminal {}
pub(super) type WriteFn = extern "C" fn(*mut c_void, *const u8, usize);

extern "C" {
    pub(super) fn mz_new(
        columns: u16,
        rows: u16,
        foreground: u32,
        background: u32,
        write: WriteFn,
        user_data: *mut c_void,
    ) -> *mut ShimTerminal;
    pub(super) fn mz_write(terminal: *mut ShimTerminal, data: *const u8, length: usize);
    pub(super) fn mz_resize(terminal: *mut ShimTerminal, columns: u16, rows: u16, cell_width: u32, cell_height: u32);
    pub(super) fn mz_snapshot(
        terminal: *mut ShimTerminal,
        out: *mut MzCell,
        columns: u16,
        rows: u16,
        info: *mut MzInfo,
    ) -> i32;
    pub(super) fn mz_title(terminal: *mut ShimTerminal, out: *mut u8, capacity: usize) -> usize;
    pub(super) fn mz_take_unknown(terminal: *mut ShimTerminal, out: *mut u8, capacity: usize) -> usize;
    pub(super) fn mz_scroll(terminal: *mut ShimTerminal, delta: isize);
    pub(super) fn mz_alt_screen(terminal: *mut ShimTerminal) -> i32;
    pub(super) fn mz_scrollbar(terminal: *mut ShimTerminal, total: *mut u64, first: *mut u64, visible: *mut u64)
        -> i32;
    pub(super) fn mz_set_colors(terminal: *mut ShimTerminal, foreground: u32, background: u32);
    pub(super) fn mz_set_ansi(terminal: *mut ShimTerminal, ansi: *const u32);
    pub(super) fn mz_modes(terminal: *mut ShimTerminal, out: *mut MzModes);
    pub(super) fn mz_mouse_modes(terminal: *mut ShimTerminal, tracking: *mut u8, format: *mut u8);
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mz_select(
        terminal: *mut ShimTerminal,
        kind: i32,
        column: u16,
        row: u16,
        x: f64,
        y: f64,
        time_in_nanoseconds: u64,
        columns: u32,
        cell_width: u32,
        padding_left: u32,
        height: u32,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mz_select_tick(
        terminal: *mut ShimTerminal,
        column: u16,
        row: u16,
        x: f64,
        y: f64,
        columns: u32,
        cell_width: u32,
        padding_left: u32,
        height: u32,
    ) -> i32;
    pub(super) fn mz_select_clear(terminal: *mut ShimTerminal);
    pub(super) fn mz_search_set(terminal: *mut ShimTerminal, needle: *const u8, length: usize);
    pub(super) fn mz_search_update(terminal: *mut ShimTerminal, total: *mut usize, index: *mut isize);
    pub(super) fn mz_search_step(terminal: *mut ShimTerminal, older: i32);
    pub(super) fn mz_search_spans(terminal: *mut ShimTerminal, out: *mut u16, capacity: usize, rows: u16) -> usize;
    pub(super) fn mz_images(terminal: *mut ShimTerminal, out: *mut MzImage, capacity: usize) -> usize;
    pub(super) fn mz_image_pixels(
        terminal: *mut ShimTerminal,
        id: u32,
        width: *mut u32,
        height: *mut u32,
        format: *mut u8,
        pixels: *mut *const u8,
        length: *mut usize,
    ) -> i32;
    pub(super) fn mz_selection_text(terminal: *mut ShimTerminal, length: *mut usize) -> *mut u8;
    pub(super) fn mz_free(buffer: *mut u8, length: usize);
}

// GHOSTTY_STYLE_FLAG_*, and the underline in bits 8 to 10.
pub(super) const FLAG_BOLD: u16 = 1 << 0;
pub(super) const FLAG_ITALIC: u16 = 1 << 1;
pub(super) const FLAG_FAINT: u16 = 1 << 2;
pub(super) const FLAG_INVERSE: u16 = 1 << 4;
pub(super) const FLAG_INVISIBLE: u16 = 1 << 5;
pub(super) const FLAG_STRIKE: u16 = 1 << 6;
pub(super) const FLAG_OVERLINE: u16 = 1 << 7;

pub(super) fn underline(flags: u16) -> Underline {
    match (flags >> 8) & 0x7 {
        1 => Underline::Single,
        2 => Underline::Double,
        3 => Underline::Curly,
        4 => Underline::Dotted,
        5 => Underline::Dashed,
        _ => Underline::None,
    }
}

/// What `mz_select` and `mz_select_tick` return.
pub(super) fn selecting(result: i32) -> Selecting {
    Selecting {
        selected: result & 1 != 0,
        autoscroll: match (result >> 1) & 3 {
            1 => Autoscroll::Up,
            2 => Autoscroll::Down,
            _ => Autoscroll::None,
        },
    }
}

/// libghostty calls this when the program asks the terminal to answer.
pub(super) extern "C" fn on_write_pty(user_data: *mut c_void, data: *const u8, length: usize) {
    // SAFETY: `user_data` is the `Reply` boxed in `Ghostty::reply`, which lives as
    // long as the terminal that calls back.
    let reply = unsafe { &*(user_data as *const Reply) };
    // SAFETY: libghostty passes `len` valid bytes at `data` for this call.
    reply(unsafe { std::slice::from_raw_parts(data, length) });
}

/// The OSC sequences that the terminal did not know, since the last call.
///
/// # Safety
/// `terminal` must be a live terminal of the shim.
pub(super) unsafe fn take_unknown(terminal: *mut ShimTerminal) -> Vec<Vec<u8>> {
    // As large as the shim keeps.
    let mut kept = vec![0u8; 8192];
    // SAFETY: the caller gives a live terminal; `kept` holds `kept.len()` bytes.
    let length = unsafe { mz_take_unknown(terminal, kept.as_mut_ptr(), kept.len()) }.min(kept.len());
    unknown_sequences(&kept[..length])
}

/// The sequences that the shim kept, each after its length (2 bytes, in
/// this machine's order).
fn unknown_sequences(mut kept: &[u8]) -> Vec<Vec<u8>> {
    let mut sequences = Vec::new();
    while let [first, second, rest @ ..] = kept {
        let length = usize::from(u16::from_ne_bytes([*first, *second])).min(rest.len());
        sequences.push(rest[..length].to_vec());
        kept = &rest[length..];
    }
    sequences
}
