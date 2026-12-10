//! A terminal engine: what turns the bytes of the program into a screen of
//! cells. The session ([`crate::session`]) does the rest, with the other
//! pieces and the panel's PTY. Each engine is an adapter, listed in the
//! terminal panel; the user picks one in the configuration.

/// A cell of the screen. Colors are 0xRRGGBB; `None` is the default one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: Grapheme,
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strike: bool,
    pub overline: bool,
    pub underline: Underline,
    pub wide: Width,
    pub selected: bool,
}

/// What a cell shows: a character, maybe with others joined to it (accents,
/// emoji modifiers, joined emoji), up to eight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Grapheme {
    chars: [char; 8],
    length: u8,
}

impl Grapheme {
    pub fn new(chars: impl IntoIterator<Item = char>) -> Self {
        let mut grapheme = Grapheme::default();
        for character in chars.into_iter().take(8) {
            grapheme.chars[grapheme.length as usize] = character;
            grapheme.length += 1;
        }
        grapheme
    }

    pub fn chars(&self) -> &[char] {
        &self.chars[..self.length as usize]
    }

    /// Nothing to draw: empty or a space.
    pub fn is_blank(&self) -> bool {
        self.chars().iter().all(|character| *character <= ' ')
    }

    pub fn string(&self) -> String {
        self.chars().iter().collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// How wide a cell's character is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Width {
    #[default]
    Narrow,
    /// Takes this cell and the next.
    Wide,
    /// The second half of a wide character, or the space left at the end of
    /// a line for one: nothing to draw.
    Spacer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
    Hollow,
}

/// The rest of the screen: the default colors and the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Screen {
    pub foreground: u32,
    pub background: u32,
    /// Where the cursor is, if it is visible on screen.
    pub cursor: Option<(u16, u16)>,
    pub cursor_style: CursorStyle,
    /// The program wants the cursor to blink.
    pub cursor_blink: bool,
}

/// The scrollback and the screen together, in rows: how many there are,
/// the first in sight, and how many are in sight.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scrollback {
    pub total: usize,
    pub first: usize,
    pub visible: usize,
}

/// The panel's grid in pixels: how input positions become cells.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Geometry {
    /// The whole surface, padding included.
    pub width: u32,
    pub height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    /// Around the grid, on every side.
    pub padding: u32,
    pub columns: u16,
    pub rows: u16,
}

impl Geometry {
    /// The cell under a point of the surface, clamped to the grid.
    pub fn cell_at(&self, x: f64, y: f64) -> (u16, u16) {
        let at = |position: f64, size: u32, count: u16| {
            let index = ((position - self.padding as f64) / size.max(1) as f64).floor();
            index.clamp(0.0, count.saturating_sub(1) as f64) as u16
        };
        (at(x, self.cell_width, self.columns), at(y, self.cell_height, self.rows))
    }
}

/// A step of a selection made with the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Select {
    /// A press, at this time (for double and triple clicks).
    Press {
        time_in_nanoseconds: u64,
    },
    Drag,
    Release,
}

/// After a step of a selection: whether something is selected, and where
/// a drag past the edge wants the view to scroll.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selecting {
    pub selected: bool,
    pub autoscroll: Autoscroll,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Autoscroll {
    #[default]
    None,
    Up,
    Down,
}

/// Cells from the first to the last, (col, row) each.
pub type Span = ((u16, u16), (u16, u16));

/// A search through the screen and the scrollback.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub total: usize,
    /// The selected match, counted from the newest (0).
    pub index: Option<usize>,
    /// The matches on screen.
    pub spans: Vec<Span>,
}

/// Where an image goes, as the program placed it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Placement {
    pub id: u32,
    /// Changes when the image's pixels do.
    pub generation: u64,
    pub layer: Layer,
    pub z_index: i32,
    /// The top left cell, on screen (may be above it or left of it), and
    /// the pixels within it.
    pub column: i32,
    pub row: i32,
    pub offset: (u32, u32),
    /// The size to draw it at, in pixels.
    pub size: (u32, u32),
    /// The part of the image to draw, in its pixels.
    pub source: (u32, u32, u32, u32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    BelowBackground,
    BelowText,
    #[default]
    AboveText,
}

/// An image's pixels, as RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// How the engine answers the program (cursor queries…): bytes for the PTY.
pub type Reply = Box<dyn Fn(&[u8]) + Send + Sync>;

pub trait Engine {
    /// Feeds it what the program wrote.
    fn write(&mut self, bytes: &[u8]);
    /// The grid is now `cols`×`rows` cells of `cell_w`×`cell_h` pixels.
    fn resize(&mut self, columns: u16, rows: u16, cell_width: u32, cell_height: u32);
    /// Fills `cells`, `cols`×`rows` row by row, with the visible screen.
    /// `None` if it cannot.
    fn snapshot(&mut self, cells: &mut [Cell], columns: u16, rows: u16) -> Option<Screen>;
    /// The title the program set (OSC 0 or 2), if any.
    fn title(&self) -> Option<String>;
    /// The OSC sequences that the program wrote and the engine does not
    /// know, since the last call: what is between `ESC ]` and their end,
    /// number included. Engines that cannot tell give none.
    fn take_unknown_sequences(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// Scrolls the view through the scrollback by `rows`, up when negative;
    /// 0 goes back to the bottom.
    fn scroll(&mut self, rows: i32);
    /// Whether a full-screen program has the alternate screen, which has no
    /// scrollback.
    fn alt_screen(&self) -> bool;
    /// Where the view is in the scrollback, for the scroll bar. Engines
    /// that cannot tell give none.
    fn scrollback(&self) -> Option<Scrollback> {
        None
    }
    /// The colours change (the theme did): the default foreground and
    /// background, and the 16 of the palette.
    fn set_colors(&mut self, foreground: u32, background: u32, ansi: &[u32; 16]);
    /// What the program asked of its input, for the keyboard and the rest.
    fn modes(&self) -> Modes {
        Modes::default()
    }
    /// Selects with the pointer at `(x, y)` of the surface. Engines
    /// without selection ignore it.
    fn select(&mut self, _step: Select, _x: f64, _y: f64, _g: &Geometry) -> Selecting {
        Selecting::default()
    }
    /// A step of a drag held past the edge: scrolls a row and extends the
    /// selection.
    fn select_tick(&mut self, _x: f64, _y: f64, _g: &Geometry) -> Selecting {
        Selecting::default()
    }
    fn clear_selection(&mut self) {}
    /// The selected text, as it would be copied.
    fn selection_text(&mut self) -> Option<String> {
        None
    }
    /// Searches for `needle` (empty ends the search); the selected match
    /// is the selection.
    fn search(&mut self, _needle: &str) {}
    /// Selects the next match, older (up) or newer (down), and shows it.
    fn search_step(&mut self, _older: bool) {}
    /// Where the search is, for a screen of `rows`.
    fn found(&mut self, _rows: u16) -> Found {
        Found::default()
    }
    /// The images to draw, as of the last snapshot.
    fn images(&mut self) -> Vec<Placement> {
        Vec::new()
    }
    fn image(&mut self, _id: u32) -> Option<Image> {
        None
    }
}

/// The terminal modes that change how input is encoded, as the program set
/// them. Any engine reports them, so that any keyboard works with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modes {
    /// Arrows and Home/End as `ESC O x` (DECCKM).
    pub cursor_keys: bool,
    /// The keypad in application mode (DECNKM).
    pub keypad_keys: bool,
    /// Backspace sends BS instead of DEL (DECBKM).
    pub backarrow: bool,
    /// The keypad sends numbers when Num Lock is on (1035).
    pub ignore_keypad_with_numlock: bool,
    /// Alt sends ESC before the key (1036).
    pub alt_esc_prefix: bool,
    /// The program wants to hear when the pane gains or loses focus (1004).
    pub focus_events: bool,
    /// Pastes are framed between `ESC [200~` and `ESC [201~` (2004).
    pub bracketed_paste: bool,
    /// The Kitty keyboard protocol flags; 0 is the legacy encoding.
    pub kitty_flags: u8,
    /// Which mouse events the program wants.
    pub mouse_tracking: MouseTracking,
    /// How it wants them written.
    pub mouse_format: MouseFormat,
}

impl Default for Modes {
    /// What a terminal starts with.
    fn default() -> Self {
        Modes {
            cursor_keys: false,
            keypad_keys: false,
            backarrow: false,
            ignore_keypad_with_numlock: true,
            alt_esc_prefix: true,
            focus_events: false,
            bracketed_paste: false,
            kitty_flags: 0,
            mouse_tracking: MouseTracking::None,
            mouse_format: MouseFormat::X10,
        }
    }
}

/// Which mouse events a program wants (the values are libghostty's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum MouseTracking {
    #[default]
    None = 0,
    /// Presses only (9).
    X10 = 1,
    /// Presses and releases (1000).
    Normal = 2,
    /// And moves with a button held (1002).
    Button = 3,
    /// And every move (1003).
    Any = 4,
}

impl MouseTracking {
    pub fn from_u8(value: u8) -> Self {
        [Self::None, Self::X10, Self::Normal, Self::Button, Self::Any].get(value as usize).copied().unwrap_or_default()
    }
}

/// How mouse events are written (the values are libghostty's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum MouseFormat {
    #[default]
    X10 = 0,
    Utf8 = 1,
    Sgr = 2,
    Urxvt = 3,
    SgrPixels = 4,
}

impl MouseFormat {
    pub fn from_u8(value: u8) -> Self {
        [Self::X10, Self::Utf8, Self::Sgr, Self::Urxvt, Self::SgrPixels]
            .get(value as usize)
            .copied()
            .unwrap_or_default()
    }
}

/// What an engine needs to start: grid size, default colors and where its
/// replies go.
pub type Open =
    fn(columns: u16, rows: u16, foreground: u32, background: u32, reply: Reply) -> Result<Box<dyn Engine>, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes() {
        let grapheme = Grapheme::new("e\u{301}".chars());
        assert_eq!(grapheme.chars(), ['e', '\u{301}']);
        assert_eq!(grapheme.string(), "e\u{301}");
        assert!(Grapheme::new([' ']).is_blank());
        assert!(Grapheme::default().is_blank());
        assert_eq!(Grapheme::new("abcdefghij".chars()).chars().len(), 8);
    }

    #[test]
    fn cells_under_the_pointer() {
        let geometry =
            Geometry { width: 100, height: 60, cell_width: 10, cell_height: 20, padding: 5, columns: 9, rows: 2 };
        assert_eq!(geometry.cell_at(5.0, 5.0), (0, 0));
        assert_eq!(geometry.cell_at(24.9, 25.0), (1, 1));
        assert_eq!(geometry.cell_at(-50.0, 500.0), (0, 1));
        assert_eq!(geometry.cell_at(500.0, -1.0), (8, 0));
    }
}
