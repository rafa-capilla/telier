//! Painting the screen into the canvas: backgrounds, characters, lines
//! (underline, strikethrough, overline), the selection, the matches of a
//! search, images and the cursor. Without images, only the rows that
//! changed since the last frame are painted again.

mod bars;
mod strokes;

use crate::engine::{Cell, CursorStyle, Image, Layer, Placement, Screen, Span, Width};
use crate::glyphs::{CellSize, Glyphs};
pub use bars::{exit_bar, search_bar, BarLook, ExitButton, ExitButtons};
use color_theme::Palette;
use pixel_canvas::{blend, Canvas};
use strokes::{blit, images, lines};

/// How the grid sits in the canvas.
pub struct Look {
    pub cell: CellSize,
    pub padding: i32,
    pub columns: u16,
    pub rows: u16,
    pub focused: bool,
    pub scale: f32,
}

/// What the canvas shows, as last painted.
#[derive(Default)]
pub struct Shown {
    cells: Vec<Cell>,
    cursor: Option<(u16, u16)>,
    whole: Option<Whole>,
    /// The last frame had images, painted in layers.
    layered: bool,
    found: Vec<Span>,
}

/// What changes the whole picture: the colours (text, background, accent,
/// selection, dim), focus, the cursor's shape and the canvas size.
type Whole = ([u32; 5], bool, CursorStyle, (u32, u32));

/// What else goes on the screen: the matches of a search, the images,
/// and whether runs of symbols are drawn together (ligatures).
#[derive(Default)]
pub struct Extras<'a> {
    pub found: &'a [Span],
    pub images: &'a [(Placement, &'a Image)],
    pub ligatures: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn screen(
    canvas: &mut Canvas,
    cells: &[Cell],
    screen: &Screen,
    look: &Look,
    palette: &Palette,
    glyphs: &mut dyn Glyphs,
    extras: &Extras,
    shown: &mut Shown,
) {
    let whole = (
        [screen.foreground, screen.background, palette.accent, palette.selected, palette.dim],
        look.focused,
        screen.cursor_style,
        (canvas.width, canvas.height),
    );
    // With images, everything is painted in layers each time.
    let layered = !extras.images.is_empty();
    let full = layered
        || shown.layered
        || shown.whole != Some(whole)
        || shown.cells.len() != cells.len()
        || shown.found != extras.found;
    if full {
        canvas.fill(screen.background);
    }
    let columns = look.columns as usize;
    let row_cells = |row: u16| &cells[row as usize * columns..(row as usize + 1) * columns];
    let painter = Painter { screen, look, palette, found: extras.found, ligatures: extras.ligatures };
    if layered {
        images(canvas, extras.images, Layer::BelowBackground, look);
        for row in 0..look.rows {
            painter.backgrounds(canvas, row_cells(row), row, false);
        }
        images(canvas, extras.images, Layer::BelowText, look);
        for row in 0..look.rows {
            painter.foreground(canvas, row_cells(row), row, glyphs);
        }
        images(canvas, extras.images, Layer::AboveText, look);
    } else {
        for row in 0..look.rows {
            let row_index = row as usize;
            let cursor_here = |cursor_position: Option<(u16, u16)>| cursor_position.is_some_and(|(_, y)| y == row);
            let changed = full
                || row_cells(row) != &shown.cells[row_index * columns..(row_index + 1) * columns]
                || cursor_here(screen.cursor)
                || cursor_here(shown.cursor);
            if changed {
                painter.backgrounds(canvas, row_cells(row), row, true);
                painter.foreground(canvas, row_cells(row), row, glyphs);
            }
        }
    }
    shown.cells.clear();
    shown.cells.extend_from_slice(cells);
    shown.cursor = screen.cursor;
    shown.whole = Some(whole);
    shown.layered = layered;
    shown.found = extras.found.to_vec();
}

struct Painter<'a> {
    screen: &'a Screen,
    look: &'a Look,
    palette: &'a Palette,
    found: &'a [Span],
    ligatures: bool,
}

impl Painter<'_> {
    fn cursor_x(&self, row: u16) -> Option<usize> {
        self.screen.cursor.filter(|&(_, y)| y == row).map(|(x, _)| x as usize)
    }

    /// Whether `(x, row)` is in a match of the search.
    fn is_found(&self, x: usize, row: u16) -> bool {
        let at = (row, x as u16);
        self.found.iter().any(|&((start_x, start_y), (end_x, end_y))| (start_y, start_x) <= at && at <= (end_y, end_x))
    }

    /// The text and background colours of a cell.
    fn colors(&self, x: usize, row: u16, cell: &Cell) -> (u32, u32) {
        let (screen, palette) = (self.screen, self.palette);
        let mut foreground = cell.foreground.unwrap_or(screen.foreground);
        let mut background = cell.background.unwrap_or(screen.background);
        if cell.inverse {
            std::mem::swap(&mut foreground, &mut background);
        }
        if cell.selected {
            background = palette.selected;
        } else if self.is_found(x, row) {
            background = blend(background, palette.accent, 80);
        }
        if self.look.focused && screen.cursor_style == CursorStyle::Block && self.cursor_x(row) == Some(x) {
            (foreground, background) = (background, palette.accent);
        }
        if cell.faint {
            foreground = blend(background, foreground, 140);
        }
        (foreground, background)
    }

    fn top(&self, row: u16) -> i32 {
        self.look.padding + row as i32 * self.look.cell.height as i32
    }

    /// The row's backgrounds; `fill` first paints the whole row with the
    /// screen's (not over images).
    fn backgrounds(&self, canvas: &mut Canvas, cells: &[Cell], row: u16, fill: bool) {
        let (cell_width, cell_height) = (self.look.cell.width as i32, self.look.cell.height as i32);
        let top = self.top(row);
        if fill {
            canvas.rect(0, top, canvas.width as i32, cell_height, self.screen.background);
        }
        for (x, cell) in cells.iter().enumerate() {
            let (_, background) = self.colors(x, row, cell);
            if background != self.screen.background {
                canvas.rect(self.look.padding + x as i32 * cell_width, top, cell_width, cell_height, background);
            }
        }
    }

    /// The row's characters, lines and cursor.
    fn foreground(&self, canvas: &mut Canvas, cells: &[Cell], row: u16, glyphs: &mut dyn Glyphs) {
        let look = self.look;
        let (cell_width, cell_height) = (look.cell.width as i32, look.cell.height as i32);
        let top = self.top(row);
        let thickness = look.scale.round().max(1.0) as i32;
        let mut x = 0;
        while x < cells.len() {
            let cell = &cells[x];
            let (foreground, _) = self.colors(x, row, cell);
            let left = look.padding + x as i32 * cell_width;
            // A run of symbols in the same style, drawn together so that
            // the font can join them (`->`, `!=`).
            let run = if self.ligatures { self.symbol_run(cells, x, row) } else { 1 };
            if run > 1 {
                let text: String = cells[x..x + run].iter().map(|cell| cell.text.chars()[0]).collect();
                if let Some(glyph) = glyphs.run(&text, cell.bold, cell.italic) {
                    blit(
                        canvas,
                        left + glyph.x,
                        top + glyph.y,
                        glyph.width as i32,
                        glyph.height as i32,
                        &glyph.pixels,
                        foreground,
                        (top, top + cell_height),
                    );
                    for (offset, run_cell) in cells[x..x + run].iter().enumerate() {
                        lines(
                            canvas,
                            run_cell,
                            left + offset as i32 * cell_width,
                            top,
                            cell_width,
                            look,
                            thickness,
                            foreground,
                        );
                    }
                    x += run;
                    continue;
                }
            }
            let sprite = |canvas: &mut Canvas| match cell.text.chars() {
                [one] => crate::sprite::draw(canvas, *one, left, top, cell_width, cell_height, thickness, foreground),
                _ => false,
            };
            if cell.wide != Width::Spacer && !cell.invisible && !cell.text.is_blank() && !sprite(canvas) {
                if let Some(glyph) = glyphs.glyph(&cell.text, cell.bold, cell.italic) {
                    blit(
                        canvas,
                        left + glyph.x,
                        top + glyph.y,
                        glyph.width as i32,
                        glyph.height as i32,
                        &glyph.pixels,
                        foreground,
                        (top, top + cell_height),
                    );
                }
            }
            let width = if cell.wide == Width::Wide { 2 * cell_width } else { cell_width };
            lines(canvas, cell, left, top, width, look, thickness, foreground);
            x += 1;
        }
        if let Some(x) = self.cursor_x(row) {
            let palette = self.palette;
            let left = look.padding + x as i32 * cell_width;
            let bar = (2.0 * look.scale).round().max(1.0) as i32;
            match (look.focused, self.screen.cursor_style) {
                (true, CursorStyle::Block) => {}
                (true, CursorStyle::Bar) => canvas.rect(left, top, bar, cell_height, palette.accent),
                (true, CursorStyle::Underline) => {
                    canvas.rect(left, top + cell_height - bar, cell_width, bar, palette.accent)
                }
                (focused, _) => {
                    let color = if focused { palette.accent } else { palette.dim };
                    for (x, y, width, height) in [
                        (left, top, cell_width, thickness),
                        (left, top + cell_height - thickness, cell_width, thickness),
                        (left, top, thickness, cell_height),
                        (left + cell_width - thickness, top, thickness, cell_height),
                    ] {
                        canvas.rect(x, y, width, height, color);
                    }
                }
            }
        }
    }

    /// How many cells from `x` make a run of ASCII symbols in one colour
    /// and style; 1 if there is no run there.
    fn symbol_run(&self, cells: &[Cell], x: usize, row: u16) -> usize {
        let symbol = |cell: &Cell| {
            matches!(cell.text.chars(), [character] if character.is_ascii_punctuation())
                && cell.wide == Width::Narrow
                && !cell.invisible
                && !matches!(cell.text.chars(), [character] if crate::sprite::is_sprite(*character))
        };
        let first = &cells[x];
        if !symbol(first) {
            return 1;
        }
        let style = |column: usize, cell: &Cell| (self.colors(column, row, cell).0, cell.bold, cell.italic);
        let want = style(x, first);
        let mut run_length = 1;
        while x + run_length < cells.len()
            && symbol(&cells[x + run_length])
            && style(x + run_length, &cells[x + run_length]) == want
        {
            run_length += 1;
        }
        run_length
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Grapheme;
    use crate::glyphs::Glyph;
    use crate::glyphs::Pixels;
    use color_theme::DARK;

    /// Every character is a full block.
    struct Blocks(Glyph);

    impl Glyphs for Blocks {
        fn set_size(&mut self, _px: f32) -> CellSize {
            CellSize { width: 2, height: 2, baseline: 1 }
        }
        fn glyph(&mut self, _: &Grapheme, _: bool, _: bool) -> Option<&Glyph> {
            Some(&self.0)
        }
        fn run(&mut self, _: &str, _: bool, _: bool) -> Option<&Glyph> {
            Some(&self.0)
        }
    }

    const FOREGROUND: u32 = 0xffffff;
    const BACKGROUND: u32 = 0x000000;

    fn look(focused: bool) -> Look {
        Look {
            cell: CellSize { width: 2, height: 2, baseline: 1 },
            padding: 0,
            columns: 2,
            rows: 2,
            focused,
            scale: 1.0,
        }
    }

    fn paint(canvas: &mut Canvas, cells: &[Cell], cursor: Option<(u16, u16)>, shown: &mut Shown) {
        let mut glyphs = Blocks(Glyph { x: 0, y: 0, width: 2, height: 2, pixels: Pixels::Alpha(vec![255; 4]) });
        let screen_state = Screen {
            foreground: FOREGROUND,
            background: BACKGROUND,
            cursor,
            cursor_style: CursorStyle::Block,
            cursor_blink: false,
        };
        screen(canvas, cells, &screen_state, &look(true), &DARK, &mut glyphs, &Extras::default(), shown);
    }

    #[test]
    fn characters_selection_and_cursor() {
        let mut pixels = vec![0u32; 16];
        let mut canvas = Canvas { pixels: &mut pixels, width: 4, height: 4 };
        let letter = Cell { text: Grapheme::new(['a']), ..Cell::default() };
        let selected_cell = Cell { selected: true, ..Cell::default() };
        let cells = [letter, selected_cell, Cell::default(), Cell::default()];
        paint(&mut canvas, &cells, Some((0, 1)), &mut Shown::default());
        assert_eq!(canvas.pixels[0], FOREGROUND, "a character");
        assert_eq!(canvas.pixels[2], DARK.selected, "the selection");
        assert_eq!(canvas.pixels[8], DARK.accent, "the cursor");
    }

    #[test]
    fn only_changed_rows_are_painted() {
        let mut pixels = vec![0u32; 16];
        let mut canvas = Canvas { pixels: &mut pixels, width: 4, height: 4 };
        let mut shown = Shown::default();
        let mut cells = [Cell::default(); 4];
        paint(&mut canvas, &cells, None, &mut shown);
        // Marks on both rows: only the row that changes is painted over.
        canvas.pixels[3] = 0x123456;
        canvas.pixels[11] = 0x123456;
        cells[2].text = Grapheme::new(['b']);
        paint(&mut canvas, &cells, None, &mut shown);
        assert_eq!(canvas.pixels[3], 0x123456);
        assert_eq!(canvas.pixels[11], BACKGROUND);
        assert_eq!(canvas.pixels[8], FOREGROUND);
    }

    #[test]
    fn matches_and_images() {
        let mut pixels = vec![0u32; 16];
        let mut canvas = Canvas { pixels: &mut pixels, width: 4, height: 4 };
        let cells = [Cell::default(); 4];
        let mut glyphs = Blocks(Glyph { x: 0, y: 0, width: 2, height: 2, pixels: Pixels::Alpha(vec![255; 4]) });
        let screen_state = Screen {
            foreground: FOREGROUND,
            background: BACKGROUND,
            cursor: None,
            cursor_style: CursorStyle::Block,
            cursor_blink: false,
        };
        let red = Image { width: 1, height: 1, rgba: vec![255, 0, 0, 255] };
        let placement = Placement { size: (2, 2), source: (0, 0, 1, 1), row: 1, column: 1, ..Placement::default() };
        let found = [((0, 0), (0, 0))];
        let extras = Extras { found: &found, images: &[(placement, &red)], ligatures: false };
        screen(&mut canvas, &cells, &screen_state, &look(true), &DARK, &mut glyphs, &extras, &mut Shown::default());
        assert_eq!(canvas.pixels[0], blend(BACKGROUND, DARK.accent, 80), "a match");
        assert_eq!(canvas.pixels[2 * 4 + 2], 0xff0000, "the image, scaled to 2×2");
        assert_eq!(canvas.pixels[3 * 4 + 3], 0xff0000);
        assert_eq!(canvas.pixels[2 * 4], BACKGROUND);
    }
}
