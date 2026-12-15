//! A terminal session: an engine, a keyboard, a mouse and a type put
//! together, and what the terminal does with keys, the pointer, the program's
//! output and the panel's size. The shell's PTY and the clock are ports
//! ([`Pty`], [`Timer`]); what the host must do (clipboard, pointer shape)
//! waits in [`Session::take_requests`], and what the panel must do once the
//! program has ended (close, or launch another) in
//! [`Session::take_after_exit`].

mod exit_line;
mod images;
mod keyboard;
mod pointer;
mod reading;
mod search;
#[cfg(test)]
mod tests;
mod title;

use crate::engine::{Cell, Engine, Geometry, Scrollback};
use crate::glyphs::{CellSize, Glyphs};
use crate::keys::Keys;
use crate::mouse::Mouse;
use crate::paint::{self, ExitButtons};
use color_theme::Palette;
use exit_line::ExitLine;
use images::ImageCache;
use panel_protocol::Clipboard;
use pixel_canvas::Typeface;
use pixel_canvas::{Canvas, ScrollBar};
use pointer::Pointer;
use search::SearchBar;
use std::time::{Duration, Instant};

pub use exit_line::{AfterExit, Exit, ExitKey, OnExit};
pub use keyboard::{route_key, KeyRoute, Shortcut};
pub use pointer::{route_press, route_wheel, PressRoute, WheelRoute};
pub use search::SearchKey;

/// Leaves what a program that ended may have left on (mouse reports,
/// bracketed paste, focus events, application keys and the kitty keyboard
/// flags), and hides the cursor: nothing reads what is typed until another
/// program starts.
const PROGRAM_MODES_OFF: &[u8] =
    b"\x1b[0m\x1b[?25l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?2004l\x1b[?1004l\x1b[?1l\x1b>\x1b[=0;1u";

/// The cursor is shown, then hidden, this long each.
pub const BLINK: Duration = Duration::from_millis(530);

/// The shell's side of the terminal: what the program reads, and its size.
pub trait Pty {
    fn write(&mut self, bytes: &[u8]);
    fn resize(&mut self, columns: u16, rows: u16, width_in_pixels: u16, height_in_pixels: u16);
}

/// A clock that wakes the panel: fast while a selection scrolls past the
/// edge, slow while the cursor blinks.
pub trait Timer {
    fn autoscroll(&self, on: bool);
    fn blink(&self, on: bool);
}

/// What the session needs from outside, and goes on without waiting for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Copies a text.
    Copy { text: String, which: Clipboard },
    /// The text of a clipboard, for [`Session::paste`].
    Paste(Clipboard),
    /// The shape of the pointer over the terminal, by its CSS name.
    Pointer(&'static str),
    /// A key of the tabs, for the panel that holds the sessions.
    Tab(TabKey),
    /// An OSC sequence that the engine does not know, as
    /// [`Engine::take_unknown_sequences`] gives it, for the panel.
    UnknownSequence(Vec<u8>),
}

/// What a key does to the tabs of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKey {
    New,
    /// Closes the one in front.
    Close,
    /// Shows the next one, or the one before.
    Step {
        forward: bool,
    },
}

/// The swappable pieces a session is made of.
pub struct Pieces {
    pub engine: Box<dyn Engine>,
    pub keys: Box<dyn Keys>,
    pub mouse: Box<dyn Mouse>,
    pub glyphs: Box<dyn Glyphs>,
}

/// What the user configured.
pub struct Options {
    /// In pixels at scale 1.
    pub font_size: f32,
    pub ligatures: bool,
    /// When the first program ends; the ones after it always ask.
    pub on_exit: OnExit,
}

/// What the panel gives to paint a frame.
pub struct Frame<'a> {
    pub palette: &'a Palette,
    /// The font of the panel's own text (the search bar).
    pub font: &'a dyn Typeface,
    pub scale: f32,
    pub focused: bool,
}

pub struct Session {
    pieces: Pieces,
    pty: Box<dyn Pty>,
    timer: Box<dyn Timer>,
    options: Options,
    size_in_pixels: f32,
    cell: CellSize,
    padding: u32,
    /// The panel's size in pixels.
    surface: (u32, u32),
    grid: (u16, u16),
    cells: Vec<Cell>,
    /// What is on the canvas, to repaint only the rows that change.
    shown: paint::Shown,
    /// The colours given to the engine: foreground, background, palette.
    colors: (u32, u32, [u32; 16]),
    pointer: Pointer,
    /// The cursor blink starts over from here (on typing and output).
    blink_from: Instant,
    search: Option<SearchBar>,
    images: ImageCache,
    requests: Vec<Request>,
    /// Once the program has ended.
    exit_line: Option<ExitLine>,
    /// Where the exit line's buttons were painted.
    exit_buttons: ExitButtons,
    after_exit: Option<AfterExit>,
}

impl Session {
    /// A session whose engine was opened with `palette`'s colours and an
    /// 80×24 grid; the first [`Session::resize`] gives it its real size.
    pub fn new(
        pieces: Pieces,
        pty: Box<dyn Pty>,
        timer: Box<dyn Timer>,
        options: Options,
        palette: &Palette,
    ) -> Session {
        let mut session = Session {
            pieces,
            pty,
            timer,
            options,
            size_in_pixels: 0.0,
            cell: CellSize { width: 8, height: 16, baseline: 12 },
            padding: 8,
            surface: (0, 0),
            grid: (80, 24),
            cells: Vec::new(),
            shown: paint::Shown::default(),
            colors: (palette.foreground, palette.background, palette.ansi),
            pointer: Pointer::default(),
            blink_from: Instant::now(),
            search: None,
            images: ImageCache::default(),
            requests: Vec::new(),
            exit_line: None,
            exit_buttons: ExitButtons::default(),
            after_exit: None,
        };
        let (foreground, background, ansi) = session.colors;
        session.pieces.engine.set_colors(foreground, background, &ansi);
        session
    }

    /// What the host must be asked since the last call.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// What the panel must do since the program ended, once decided.
    pub fn take_after_exit(&mut self) -> Option<AfterExit> {
        self.after_exit.take()
    }

    /// Another program in the same screen, after the last one ended.
    pub fn restart(&mut self, pty: Box<dyn Pty>) {
        self.pty = pty;
        self.exit_line = None;
        self.options.on_exit = OnExit::Ask;
        self.pieces.engine.write(b"\x1b[?25h");
        self.resize_pty();
    }

    /// The text of the screen, as last drawn.
    pub fn screen_text(&self) -> String {
        reading::screen_text(&self.cells, self.grid.0)
    }

    pub fn title(&self) -> Option<String> {
        self.pieces.engine.title().map(title::shortened)
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.surface = (width, height);
        let size = (self.options.font_size * scale).round();
        if size != self.size_in_pixels {
            self.size_in_pixels = size;
            self.cell = self.pieces.glyphs.set_size(size);
            self.padding = (8.0 * scale).round() as u32;
        }
        // The canvas may be new: paint it all.
        self.shown = paint::Shown::default();
        let usable = |total: u32| total.saturating_sub(2 * self.padding);
        let columns = (usable(width) / self.cell.width).clamp(1, u16::MAX as u32) as u16;
        let rows = (usable(height) / self.cell.height).clamp(1, u16::MAX as u32) as u16;
        if (columns, rows) == self.grid && !self.cells.is_empty() {
            return;
        }
        self.grid = (columns, rows);
        self.cells = vec![Cell::default(); columns as usize * rows as usize];
        self.pieces.engine.resize(columns, rows, self.cell.width, self.cell.height);
        self.resize_pty();
    }

    fn resize_pty(&mut self) {
        let (columns, rows) = self.grid;
        let width_in_pixels = (columns as u32 * self.cell.width) as u16;
        let height_in_pixels = (rows as u32 * self.cell.height) as u16;
        self.pty.resize(columns, rows, width_in_pixels, height_in_pixels);
    }

    /// What the program wrote, and how it ended if it has (`alone`: with no
    /// other terminal beside it); also the clock's tick, which scrolls a
    /// selection dragged past the edge.
    pub fn wake(&mut self, output: &[u8], ended: Option<Exit>, alone: bool) -> bool {
        self.autoscroll_tick();
        if !output.is_empty() {
            self.pieces.engine.write(output);
            self.blink_from = Instant::now();
            let unknown = self.pieces.engine.take_unknown_sequences();
            self.requests.extend(unknown.into_iter().map(Request::UnknownSequence));
        }
        if let Some(exit) = ended {
            self.end(exit, alone);
        }
        true
    }

    /// The program has ended: what it left set goes back to normal (the
    /// alternate screen, the mouse and the keyboard modes), its end stays in
    /// the scrollback, and the exit line opens unless the terminal closes.
    fn end(&mut self, exit: Exit, alone: bool) {
        // Only from the alternate screen: leaving it also restores the saved
        // cursor, which would write over what the program left.
        if self.pieces.engine.alt_screen() {
            self.pieces.engine.write(b"\x1b[?1049l");
        }
        self.pieces.engine.write(PROGRAM_MODES_OFF);
        self.pieces.engine.write(format!("\r\n\x1b[2m[{}]\x1b[0m\r\n", exit.describe()).as_bytes());
        match self.options.on_exit.after(&exit, alone) {
            OnExit::Close => self.after_exit = Some(AfterExit::Close),
            OnExit::Ask => self.exit_line = Some(ExitLine::new(exit)),
        }
    }

    pub fn focus(&mut self, focused: bool) {
        if self.pieces.engine.modes().focus_events {
            self.pty.write(if focused { b"\x1b[I" } else { b"\x1b[O" });
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas, frame: &Frame) {
        let (columns, rows) = self.grid;
        let palette = frame.palette;
        let colors = (palette.foreground, palette.background, palette.ansi);
        if colors != self.colors {
            self.colors = colors;
            self.pieces.engine.set_colors(colors.0, colors.1, &colors.2);
        }
        let screen = (!self.cells.is_empty()).then(|| self.pieces.engine.snapshot(&mut self.cells, columns, rows));
        let Some(Some(mut screen)) = screen else {
            canvas.fill(palette.background);
            return;
        };
        // Blinking: hidden every other half-period since the last key or
        // output, only with the focus.
        let blinks = screen.cursor_blink && frame.focused;
        self.timer.blink(blinks);
        if blinks && (self.blink_from.elapsed().as_millis() / BLINK.as_millis()) % 2 == 1 {
            screen.cursor = None;
        }
        if let Some(search) = &mut self.search {
            search.found = self.pieces.engine.found(rows);
        }
        let engine = self.pieces.engine.as_mut();
        let images = self.images.sync(engine);
        let no_matches = Vec::new();
        let extras = paint::Extras {
            found: self.search.as_ref().map_or(&no_matches, |search| &search.found.spans),
            images: &images,
            ligatures: self.options.ligatures,
        };
        let look = paint::Look {
            cell: self.cell,
            padding: self.padding as i32,
            columns,
            rows,
            focused: frame.focused,
            scale: frame.scale,
        };
        let glyphs = self.pieces.glyphs.as_mut();
        paint::screen(canvas, &self.cells, &screen, &look, palette, glyphs, &extras, &mut self.shown);
        self.paint_scroll_bar(canvas, screen.background, palette);
        let look = paint::BarLook { font: frame.font, scale: frame.scale, palette };
        if let Some(search) = &self.search {
            paint::search_bar(canvas, &look, &search.query, &search.found);
        } else if let Some(exit_line) = &self.exit_line {
            self.exit_buttons = paint::exit_bar(canvas, &look, &exit_line.exit.describe(), &exit_line.command);
        } else {
            return;
        }
        // The bar covers rows: paint them all next time.
        self.shown = paint::Shown::default();
    }

    /// The scroll bar in the padding at the right, beside the rows. Its
    /// strip is cleared each frame: the rows are painted only when they
    /// change.
    fn paint_scroll_bar(&mut self, canvas: &mut Canvas, background: u32, palette: &Palette) {
        let Some(scrollback) = self.pieces.engine.scrollback() else {
            self.pointer.scroll_bar.hide();
            return;
        };
        let padding = self.padding as i32;
        let height = i32::from(self.grid.1) * self.cell.height as i32;
        let strip = (canvas.width as i32 - padding, padding, padding, height);
        canvas.rect(strip.0, strip.1, strip.2, strip.3, background);
        let Scrollback { total, first, visible } = scrollback;
        self.pointer.scroll_bar.paint(canvas, ScrollBar { strip, total, visible, first, horizontal: false }, palette);
    }

    fn geometry(&self) -> Geometry {
        Geometry {
            width: self.surface.0,
            height: self.surface.1,
            cell_width: self.cell.width,
            cell_height: self.cell.height,
            padding: self.padding,
            columns: self.grid.0,
            rows: self.grid.1,
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.pty.write(bytes);
        }
    }
}
