//! The libghostty-vt engine.

use super::bridge::*;
use super::MzModes;
use std::ffi::c_void;
use terminal_core::engine::{
    Cell, CursorStyle, Engine, Geometry, Grapheme, Modes, MouseFormat, MouseTracking, Reply, Screen, Scrollback,
    Select, Width,
};
use terminal_core::engine::{Found, Image, Layer, Placement, Selecting};

struct Ghostty {
    shim: *mut ShimTerminal,
    /// Kept boxed so that its address, handed to libghostty, stays put.
    _reply: Box<Reply>,
    raw: Vec<MzCell>,
}

pub fn open(
    columns: u16,
    rows: u16,
    foreground: u32,
    background: u32,
    reply: Reply,
) -> Result<Box<dyn Engine>, String> {
    super::png::install();
    let reply = Box::new(reply);
    let user_data = &*reply as *const Reply as *mut c_void;
    // SAFETY: `user_data` points to the boxed reply, kept in the engine for as long
    // as the terminal lives.
    let shim = unsafe { mz_new(columns, rows, foreground, background, on_write_pty, user_data) };
    if shim.is_null() {
        return Err("libghostty did not create the terminal".into());
    }
    Ok(Box::new(Ghostty { shim, _reply: reply, raw: Vec::new() }))
}

impl Engine for Ghostty {
    fn write(&mut self, bytes: &[u8]) {
        // SAFETY: `shim` is a live terminal; `bytes` is valid for its length.
        unsafe { mz_write(self.shim, bytes.as_ptr(), bytes.len()) };
    }

    fn resize(&mut self, columns: u16, rows: u16, cell_width: u32, cell_height: u32) {
        // SAFETY: `shim` is a live terminal.
        unsafe { mz_resize(self.shim, columns, rows, cell_width, cell_height) };
    }

    fn snapshot(&mut self, cells: &mut [Cell], columns: u16, rows: u16) -> Option<Screen> {
        let cell_count = columns as usize * rows as usize;
        if cells.len() < cell_count {
            return None;
        }
        self.raw.resize(cell_count, MzCell::default());
        let mut info = MzInfo::default();
        // SAFETY: `shim` is a live terminal and `raw` holds cols×rows cells.
        if unsafe { mz_snapshot(self.shim, self.raw.as_mut_ptr(), columns, rows, &mut info) } != 0 {
            return None;
        }
        for (out, raw_cell) in cells.iter_mut().zip(&self.raw) {
            let chars = raw_cell.codepoints[..(raw_cell.length as usize).min(8)]
                .iter()
                .filter_map(|&codepoint| char::from_u32(codepoint));
            *out = Cell {
                text: Grapheme::new(chars.filter(|&character| character != '\0')),
                foreground: (raw_cell.has_foreground != 0).then_some(raw_cell.foreground),
                background: (raw_cell.has_background != 0).then_some(raw_cell.background),
                bold: raw_cell.flags & FLAG_BOLD != 0,
                italic: raw_cell.flags & FLAG_ITALIC != 0,
                faint: raw_cell.flags & FLAG_FAINT != 0,
                inverse: raw_cell.flags & FLAG_INVERSE != 0,
                invisible: raw_cell.flags & FLAG_INVISIBLE != 0,
                strike: raw_cell.flags & FLAG_STRIKE != 0,
                overline: raw_cell.flags & FLAG_OVERLINE != 0,
                underline: underline(raw_cell.flags),
                // GhosttyCellWide: narrow, wide, spacer tail, spacer head.
                wide: match raw_cell.wide {
                    1 => Width::Wide,
                    2 | 3 => Width::Spacer,
                    _ => Width::Narrow,
                },
                selected: raw_cell.selected != 0,
            };
        }
        let cursor = (info.visible != 0 && info.x < columns && info.y < rows).then_some((info.x, info.y));
        // GhosttyCursorStyle: bar, block, underline, hollow block.
        let cursor_style = match info.style {
            0 => CursorStyle::Bar,
            2 => CursorStyle::Underline,
            3 => CursorStyle::Hollow,
            _ => CursorStyle::Block,
        };
        Some(Screen {
            foreground: info.foreground,
            background: info.background,
            cursor,
            cursor_style,
            cursor_blink: info.blinking != 0,
        })
    }

    fn title(&self) -> Option<String> {
        let mut buffer = [0u8; 256];
        // SAFETY: `shim` is a live terminal; `buf` holds `buf.len()` bytes.
        let length = unsafe { mz_title(self.shim, buffer.as_mut_ptr(), buffer.len()) }.min(buffer.len());
        let title = String::from_utf8_lossy(&buffer[..length]).trim().to_string();
        (!title.is_empty()).then_some(title)
    }

    fn take_unknown_sequences(&mut self) -> Vec<Vec<u8>> {
        // SAFETY: `shim` is a live terminal.
        unsafe { take_unknown(self.shim) }
    }

    fn scroll(&mut self, rows: i32) {
        // SAFETY: `shim` is a live terminal.
        unsafe { mz_scroll(self.shim, rows as isize) };
    }

    fn alt_screen(&self) -> bool {
        // SAFETY: `shim` is a live terminal.
        unsafe { mz_alt_screen(self.shim) != 0 }
    }

    fn scrollback(&self) -> Option<Scrollback> {
        let (mut total, mut first, mut visible) = (0, 0, 0);
        // SAFETY: `shim` is a live terminal, and the three point to locals.
        let is_known = unsafe { mz_scrollbar(self.shim, &mut total, &mut first, &mut visible) } != 0;
        is_known.then_some(Scrollback { total: total as usize, first: first as usize, visible: visible as usize })
    }

    fn set_colors(&mut self, foreground: u32, background: u32, ansi: &[u32; 16]) {
        // SAFETY: `shim` is a live terminal; `ansi` holds the 16 colours the
        // bridge reads.
        unsafe {
            mz_set_colors(self.shim, foreground, background);
            mz_set_ansi(self.shim, ansi.as_ptr());
        }
    }

    fn modes(&self) -> Modes {
        let mut modes = MzModes::default();
        let (mut tracking, mut format) = (0u8, 0u8);
        // SAFETY: `shim` is a live terminal and the outputs are valid.
        unsafe {
            mz_modes(self.shim, &mut modes);
            mz_mouse_modes(self.shim, &mut tracking, &mut format);
        }
        Modes {
            mouse_tracking: MouseTracking::from_u8(tracking),
            mouse_format: MouseFormat::from_u8(format),
            ..modes.into()
        }
    }

    fn select(&mut self, step: Select, x: f64, y: f64, geometry: &Geometry) -> Selecting {
        let (column, row) = geometry.cell_at(x, y);
        let (kind, time_in_nanoseconds) = match step {
            Select::Press { time_in_nanoseconds } => (0, time_in_nanoseconds),
            Select::Drag => (1, 0),
            Select::Release => (2, 0),
        };
        // SAFETY: `shim` is a live terminal.
        selecting(unsafe {
            mz_select(
                self.shim,
                kind,
                column,
                row,
                x,
                y,
                time_in_nanoseconds,
                geometry.columns as u32,
                geometry.cell_width,
                geometry.padding,
                geometry.height.max(1),
            )
        })
    }

    fn select_tick(&mut self, x: f64, y: f64, geometry: &Geometry) -> Selecting {
        let (column, row) = geometry.cell_at(x, y);
        // SAFETY: `shim` is a live terminal.
        selecting(unsafe {
            mz_select_tick(
                self.shim,
                column,
                row,
                x,
                y,
                geometry.columns as u32,
                geometry.cell_width,
                geometry.padding,
                geometry.height.max(1),
            )
        })
    }

    fn search(&mut self, needle: &str) {
        // SAFETY: `shim` is a live terminal; the needle is copied.
        unsafe { mz_search_set(self.shim, needle.as_ptr(), needle.len()) };
    }

    fn search_step(&mut self, older: bool) {
        // SAFETY: `shim` is a live terminal.
        unsafe { mz_search_step(self.shim, older.into()) };
    }

    fn found(&mut self, rows: u16) -> Found {
        let (mut total, mut index) = (0usize, -1isize);
        let mut spans = [0u16; 4 * 256];
        // SAFETY: `shim` is a live terminal; `spans` holds 256 spans of 4.
        let count = unsafe {
            mz_search_update(self.shim, &mut total, &mut index);
            mz_search_spans(self.shim, spans.as_mut_ptr(), 256, rows)
        };
        Found {
            total,
            index: usize::try_from(index).ok(),
            spans: spans[..count * 4].chunks(4).map(|span| ((span[0], span[1]), (span[2], span[3]))).collect(),
        }
    }

    fn images(&mut self) -> Vec<Placement> {
        let mut raw = [MzImage::default(); 64];
        // SAFETY: `shim` is a live terminal; `raw` holds 64 entries.
        let count = unsafe { mz_images(self.shim, raw.as_mut_ptr(), raw.len()) };
        raw[..count]
            .iter()
            .map(|raw_placement| Placement {
                id: raw_placement.id,
                generation: raw_placement.generation,
                // GhosttyImageLayer.
                layer: match raw_placement.layer {
                    0 => Layer::BelowBackground,
                    1 => Layer::BelowText,
                    _ => Layer::AboveText,
                },
                z_index: raw_placement.z_index,
                column: raw_placement.column,
                row: raw_placement.row,
                offset: (raw_placement.offset_x, raw_placement.offset_y),
                size: (raw_placement.width, raw_placement.height),
                source: (
                    raw_placement.source_x,
                    raw_placement.source_y,
                    raw_placement.source_width,
                    raw_placement.source_height,
                ),
            })
            .collect()
    }

    fn image(&mut self, id: u32) -> Option<Image> {
        let (mut width, mut height, mut format, mut pixels, mut length) = (0u32, 0u32, 0u8, std::ptr::null(), 0usize);
        // SAFETY: `shim` is a live terminal and the outputs are valid; the
        // pixels are borrowed until the terminal changes, and copied now.
        let data = unsafe {
            if mz_image_pixels(self.shim, id, &mut width, &mut height, &mut format, &mut pixels, &mut length) != 0
                || pixels.is_null()
            {
                return None;
            }
            std::slice::from_raw_parts(pixels, length)
        };
        let pixel_count = width as usize * height as usize;
        // GhosttyKittyImageFormat: RGB, RGBA, (PNG), gray with alpha, gray.
        let rgba: Vec<u8> = match format {
            0 if data.len() >= pixel_count * 3 => {
                data[..pixel_count * 3].chunks(3).flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255]).collect()
            }
            1 if data.len() >= pixel_count * 4 => data[..pixel_count * 4].to_vec(),
            3 if data.len() >= pixel_count * 2 => {
                data[..pixel_count * 2].chunks(2).flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]]).collect()
            }
            4 if data.len() >= pixel_count => {
                data[..pixel_count].iter().flat_map(|&gray| [gray, gray, gray, 255]).collect()
            }
            _ => return None,
        };
        Some(Image { width, height, rgba })
    }

    fn clear_selection(&mut self) {
        // SAFETY: `shim` is a live terminal.
        unsafe { mz_select_clear(self.shim) };
    }

    fn selection_text(&mut self) -> Option<String> {
        let mut length = 0;
        // SAFETY: `shim` is a live terminal; it returns a buffer of `len`
        // bytes that we free with mz_free, or null.
        let buffer = unsafe { mz_selection_text(self.shim, &mut length) };
        if buffer.is_null() {
            return None;
        }
        // SAFETY: `buf` holds `len` bytes until mz_free.
        let text = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(buffer, length) }).into_owned();
        // SAFETY: `buf` came from mz_selection_text with this length.
        unsafe { mz_free(buffer, length) };
        (!text.is_empty()).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use terminal_core::engine::Underline;

    fn term(columns: u16, rows: u16) -> Box<dyn Engine> {
        let mut terminal = open(columns, rows, 0xffffff, 0, Box::new(|_| {})).unwrap();
        terminal.resize(columns, rows, 10, 20);
        terminal
    }

    fn screen(terminal: &mut Box<dyn Engine>, columns: u16, rows: u16) -> Vec<Cell> {
        let mut cells = vec![Cell::default(); columns as usize * rows as usize];
        terminal.snapshot(&mut cells, columns, rows).unwrap();
        cells
    }

    #[test]
    fn styles_wide_and_graphemes() {
        let mut terminal = term(10, 2);
        terminal.write("\x1b[3;4:3;9mi\x1b[0m界e\u{301}".as_bytes());
        let cells = screen(&mut terminal, 10, 2);
        assert!(cells[0].italic && cells[0].strike && cells[0].underline == Underline::Curly);
        assert_eq!((cells[1].text.string(), cells[1].wide), ("界".into(), Width::Wide));
        assert_eq!(cells[2].wide, Width::Spacer);
        assert_eq!(cells[3].text.string(), "e\u{301}");
    }

    #[test]
    fn modes_and_mouse() {
        let mut terminal = term(10, 2);
        assert_eq!(terminal.modes().mouse_tracking, MouseTracking::None);
        terminal.write(b"\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?1h");
        let modes = terminal.modes();
        assert_eq!((modes.mouse_tracking, modes.mouse_format), (MouseTracking::Button, MouseFormat::Sgr));
        assert!(modes.bracketed_paste && modes.cursor_keys);
    }

    #[test]
    fn selecting_with_the_pointer() {
        let mut terminal = term(20, 2);
        terminal.write(b"hello world");
        let geometry =
            Geometry { width: 200, height: 40, cell_width: 10, cell_height: 20, padding: 0, columns: 20, rows: 2 };
        assert!(!terminal.select(Select::Press { time_in_nanoseconds: 1 }, 1.0, 5.0, &geometry).selected);
        assert!(terminal.select(Select::Drag, 46.0, 5.0, &geometry).selected);
        terminal.select(Select::Release, 46.0, 5.0, &geometry);
        assert_eq!(terminal.selection_text().as_deref(), Some("hello"));
        assert!(screen(&mut terminal, 20, 2)[2].selected);
        // A double click selects the word.
        terminal.select(Select::Press { time_in_nanoseconds: 1_000_000_000 }, 75.0, 5.0, &geometry);
        terminal.select(Select::Release, 75.0, 5.0, &geometry);
        terminal.select(Select::Press { time_in_nanoseconds: 1_050_000_000 }, 75.0, 5.0, &geometry);
        assert_eq!(terminal.selection_text().as_deref(), Some("world"));
        terminal.clear_selection();
        assert_eq!(terminal.selection_text(), None);
    }

    #[test]
    fn searching() {
        let mut terminal = term(20, 3);
        terminal.write(
            b"error one
ok
error two",
        );
        terminal.search("error");
        let found = terminal.found(3);
        assert_eq!((found.total, found.index), (2, None));
        assert_eq!(found.spans.len(), 2);
        terminal.search_step(true);
        assert_eq!(terminal.found(3).index, Some(0));
        assert_eq!(terminal.selection_text().as_deref(), Some("error"));
        terminal.search("");
        assert_eq!(terminal.found(3).total, 0);
    }

    #[test]
    fn graphemes_join() {
        let mut terminal = term(10, 1);
        terminal.write("👍🏽x".as_bytes());
        let cells = screen(&mut terminal, 10, 1);
        assert_eq!(cells[0].text.string(), "👍🏽");
        assert_eq!(cells[2].text.string(), "x");
        let mut terminal = term(10, 1);
        terminal.write("👨\u{200d}👩\u{200d}👧x".as_bytes());
        assert_eq!(screen(&mut terminal, 10, 1)[0].text.string(), "👨\u{200d}👩\u{200d}👧");
    }

    #[test]
    fn images() {
        let mut terminal = term(10, 4);
        // A 2×1 RGBA image, shown at the cursor.
        terminal.write(b"\x1b_Ga=T,f=32,s=2,v=1,i=7,q=2;/wAA//8AAP8=\x1b\\");
        screen(&mut terminal, 10, 4);
        let placements = terminal.images();
        assert_eq!(placements.len(), 1);
        assert_eq!((placements[0].id, placements[0].column, placements[0].row), (7, 0, 0));
        let image = terminal.image(7).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(&image.rgba[..4], &[255, 0, 0, 255]);
    }
}
