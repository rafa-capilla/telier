//! The formatted view of Markdown: its blocks (`text_core::markdown`) laid
//! out in rows at the pane's width with the system's sans font, code in the
//! monospaced one, and painted. Read only: it is edited in the text.

use color_theme::{highlight, Palette, SyntaxInk};
use pixel_canvas::{fit_text, Canvas, LineMetrics, Typeface};
use system_fonts::typeface_matching;
use text_core::markdown::{Block, BlockKind, Look, Run};

/// The fonts of the formatted view, read the first time it is shown.
pub struct Fonts {
    regular: Box<dyn Typeface>,
    bold: Option<Box<dyn Typeface>>,
    italic: Option<Box<dyn Typeface>>,
}

impl Fonts {
    pub fn load() -> Self {
        Fonts {
            regular: typeface_matching("sans-serif").expect("no usable font was found"),
            bold: typeface_matching("sans-serif:bold"),
            italic: typeface_matching("sans-serif:italic"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Face {
    Regular,
    Bold,
    Italic,
    Mono,
}

/// What a piece is painted with, from the palette when it is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    Text,
    Dim,
    Heading,
    Link,
}

#[derive(Debug, Clone)]
struct Piece {
    x: i32,
    text: String,
    face: Face,
    size: f32,
    ink: Ink,
    underline: bool,
    struck: bool,
    /// Inline code has a box behind it.
    boxed: bool,
}

/// A row of the formatted view.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub height: i32,
    ascent: i32,
    pieces: Vec<Piece>,
    /// Where the bars of the quotes it is in go.
    quote_bars: Vec<i32>,
    /// A line across, from `left` to `right`.
    rule: Option<(i32, i32)>,
    /// A code block behind it, from `left` to `right`.
    code: Option<(i32, i32)>,
    /// The line of the text where its block starts.
    pub line: usize,
}

/// The sizes the rows are laid out at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    pub left: i32,
    pub right: i32,
    pub size: f32,
    pub scale: f32,
}

/// Lays rows out, a piece at a time.
struct Rows<'a> {
    fonts: &'a Fonts,
    mono: &'a dyn Typeface,
    rows: Vec<Row>,
    row: Row,
    x: i32,
    /// Where the rows of the block being laid out start after the first.
    left: i32,
    right: i32,
}

impl Rows<'_> {
    fn font(&self, face: Face) -> &dyn Typeface {
        match face {
            Face::Regular => self.fonts.regular.as_ref(),
            Face::Bold => self.fonts.bold.as_deref().unwrap_or(self.fonts.regular.as_ref()),
            Face::Italic => self.fonts.italic.as_deref().unwrap_or(self.fonts.regular.as_ref()),
            Face::Mono => self.mono,
        }
    }

    fn width(&self, face: Face, size: f32, text: &str) -> i32 {
        Canvas::text_width(self.font(face), size, text)
    }

    /// Ends the row, and starts the next at `left`.
    fn end_row(&mut self, base: (Face, f32)) {
        if self.row.height == 0 {
            self.grow(base.0, base.1);
        }
        let next =
            Row { quote_bars: self.row.quote_bars.clone(), code: self.row.code, line: self.row.line, ..Row::default() };
        self.rows.push(std::mem::replace(&mut self.row, next));
        self.x = self.left;
    }

    /// Makes the row high enough for text of `face` at `size`.
    fn grow(&mut self, face: Face, size: f32) {
        let metrics = LineMetrics::measure(self.font(face), size);
        self.row.height = self.row.height.max(metrics.line_height);
        self.row.ascent = self.row.ascent.max(metrics.ascent);
    }

    fn put(&mut self, text: &str, face: Face, size: f32, ink: Ink, look: Look) {
        let width = self.width(face, size, text);
        self.grow(face, size);
        let piece = Piece {
            x: self.x,
            text: text.to_string(),
            face,
            size,
            ink,
            underline: look.link,
            struck: look.struck,
            boxed: look.code && face == Face::Mono,
        };
        self.row.pieces.push(piece);
        self.x += width;
    }

    /// Lays out `runs` from where the row is, cutting rows at spaces; with
    /// `spaces_kept`, those at the start of a row stay (code).
    fn runs(&mut self, runs: &[Run], size: f32, style: impl Fn(Look) -> (Face, Ink), spaces_kept: bool) {
        for run in runs {
            let (face, ink) = style(run.look);
            for (index, line) in run.text.split('\n').enumerate() {
                if index > 0 {
                    self.end_row((face, size));
                }
                for word in words(line) {
                    let width = self.width(face, size, word);
                    let at_start = self.x == self.left;
                    if word == " " && at_start && !spaces_kept {
                        continue;
                    }
                    if self.x + width > self.right && !at_start {
                        self.end_row((face, size));
                        if word == " " && !spaces_kept {
                            continue;
                        }
                    }
                    if width > self.right - self.left {
                        self.long_word(word, (face, size, ink), run.look);
                    } else {
                        self.put(word, face, size, ink, run.look);
                    }
                }
            }
        }
    }

    /// A word longer than a row, cut where the rows end.
    fn long_word(&mut self, word: &str, (face, size, ink): (Face, f32, Ink), look: Look) {
        let mut piece = String::new();
        for character in word.chars() {
            piece.push(character);
            if self.x + self.width(face, size, &piece) > self.right && piece.chars().count() > 1 {
                piece.pop();
                self.put(&piece, face, size, ink, look);
                self.end_row((face, size));
                piece = character.to_string();
            }
        }
        self.put(&piece, face, size, ink, look);
    }

    /// A row with nothing, `height` high.
    fn gap(&mut self, height: i32, line: usize) {
        self.rows.push(Row { height, line, ..Row::default() });
    }
}

/// The words of `line` and the spaces between them, each space alone.
fn words(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (index, character) in line.char_indices() {
        if character == ' ' {
            if start < index {
                found.push(&line[start..index]);
            }
            found.push(" ");
            start = index + 1;
        }
    }
    if start < line.len() {
        found.push(&line[start..]);
    }
    found
}

fn text_style(look: Look) -> (Face, Ink) {
    let face = match (look.code, look.strong, look.emphasis) {
        (true, _, _) => Face::Mono,
        (_, true, _) => Face::Bold,
        (_, _, true) => Face::Italic,
        _ => Face::Regular,
    };
    (face, if look.link { Ink::Link } else { Ink::Text })
}

/// The rows of `blocks` laid out with `measures`.
pub fn lay_out(blocks: &[Block], fonts: &Fonts, mono: &dyn Typeface, measures: Measures) -> Vec<Row> {
    let Measures { left, right, size, scale } = measures;
    let indent = (size * 1.6).round() as i32;
    let quote_step = (size * 1.1).round() as i32;
    let space = (size * 0.6).round() as i32;
    let mut rows = Rows { fonts, mono, rows: Vec::new(), row: Row::default(), x: left, left, right };
    let columns = table_columns(blocks, &rows, size, right - left);
    let mut table = 0;
    for (index, block) in blocks.iter().enumerate() {
        let block_left = left + block.quotes as i32 * quote_step + block.depth as i32 * indent;
        let quote_bars: Vec<i32> = (0..block.quotes).map(|quote| left + quote as i32 * quote_step).collect();
        rows.row = Row { quote_bars, line: block.line, ..Row::default() };
        (rows.left, rows.x) = (block_left, block_left);
        let follows_a_row = index > 0 && matches!(blocks[index - 1].kind, BlockKind::TableRow { .. });
        match &block.kind {
            BlockKind::Heading(level) => {
                let scales = [1.7, 1.45, 1.25, 1.1, 1.0, 0.95];
                let heading_size = (size * scales[usize::from(*level).clamp(1, 6) - 1]).round();
                rows.runs(
                    &block.runs,
                    heading_size,
                    |look| (if look.code { Face::Mono } else { Face::Bold }, Ink::Heading),
                    false,
                );
                rows.end_row((Face::Bold, heading_size));
                if *level <= 2 {
                    rows.row.rule = Some((block_left, right));
                    rows.row.height = (4.0 * scale).round() as i32;
                    rows.rows.push(std::mem::take(&mut rows.row));
                }
            }
            BlockKind::Paragraph => {
                rows.runs(&block.runs, size, text_style, false);
                rows.end_row((Face::Regular, size));
            }
            BlockKind::Item(mark) => {
                let mark_width = rows.width(Face::Regular, size, mark);
                rows.x = block_left + indent - mark_width - (size * 0.4).round() as i32;
                rows.put(mark, Face::Regular, size, Ink::Dim, Look::default());
                (rows.left, rows.x) = (block_left + indent, block_left + indent);
                rows.runs(&block.runs, size, text_style, false);
                rows.end_row((Face::Regular, size));
            }
            BlockKind::Code => {
                rows.row.code = Some((block_left, right));
                let inset = (size * 0.6).round() as i32;
                (rows.left, rows.x, rows.right) = (block_left + inset, block_left + inset, right - inset);
                rows.rows.push(Row {
                    height: inset / 2,
                    code: Some((block_left, right)),
                    line: block.line,
                    ..Row::default()
                });
                let code = Run {
                    text: block.runs.iter().map(|run| run.text.as_str()).collect::<String>(),
                    look: Look::default(),
                };
                let code = Run { text: code.text.strip_suffix('\n').unwrap_or(&code.text).to_string(), ..code };
                rows.runs(&[code], (size * 0.93).round(), |_| (Face::Mono, Ink::Text), true);
                rows.end_row((Face::Mono, size));
                rows.rows.push(Row {
                    height: inset / 2,
                    code: Some((block_left, right)),
                    line: block.line,
                    ..Row::default()
                });
                rows.right = right;
            }
            BlockKind::Rule => {
                rows.row.rule = Some((block_left, right));
                rows.row.height = space * 2;
                rows.rows.push(std::mem::take(&mut rows.row));
            }
            BlockKind::TableRow { header, cells } => {
                table = if follows_a_row { table } else { index };
                let widths =
                    columns.iter().find(|(start, _)| *start == table).map_or(&[][..], |(_, widths)| &widths[..]);
                let mut x = block_left;
                let gap = indent;
                for (cell, width) in cells.iter().zip(widths) {
                    let (face, ink) = if *header { (Face::Bold, Ink::Text) } else { (Face::Regular, Ink::Text) };
                    let text: String = cell.iter().map(|run| run.text.as_str()).collect();
                    let fitted = fit_text(rows.font(face), size, &text, *width);
                    rows.x = x;
                    rows.put(&fitted, face, size, ink, Look::default());
                    x += width + gap;
                }
                rows.end_row((Face::Regular, size));
                if *header {
                    rows.row.rule = Some((block_left, (x - gap).min(right)));
                    rows.row.height = (4.0 * scale).round() as i32;
                    rows.rows.push(std::mem::take(&mut rows.row));
                }
            }
        }
        let next_is_a_row = matches!(blocks.get(index + 1).map(|next| &next.kind), Some(BlockKind::TableRow { .. }));
        let in_a_list = matches!(block.kind, BlockKind::Item(_))
            && matches!(blocks.get(index + 1).map(|next| &next.kind), Some(BlockKind::Item(_)));
        if !(matches!(block.kind, BlockKind::TableRow { .. }) && next_is_a_row) && !in_a_list {
            rows.gap(space, block.line);
        }
    }
    rows.rows
}

/// The widths of the columns of each table, by the index of its first
/// row: as wide as their widest cell, but sharing `room` if they do not fit.
fn table_columns(blocks: &[Block], rows: &Rows, size: f32, room: i32) -> Vec<(usize, Vec<i32>)> {
    let mut tables: Vec<(usize, Vec<i32>)> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let BlockKind::TableRow { header, cells } = &block.kind else { continue };
        let starts = index == 0 || !matches!(blocks[index - 1].kind, BlockKind::TableRow { .. });
        if starts {
            tables.push((index, Vec::new()));
        }
        let Some((_, widths)) = tables.last_mut() else { continue };
        let face = if *header { Face::Bold } else { Face::Regular };
        for (column, cell) in cells.iter().enumerate() {
            let text: String = cell.iter().map(|run| run.text.as_str()).collect();
            let width = rows.width(face, size, &text);
            if column >= widths.len() {
                widths.push(0);
            }
            widths[column] = widths[column].max(width);
        }
    }
    for (_, widths) in &mut tables {
        let total: i32 = widths.iter().sum::<i32>() + (size * 1.6) as i32 * (widths.len() as i32 - 1).max(0);
        if total > room && total > 0 {
            for width in widths.iter_mut() {
                *width = (*width as i64 * room as i64 / total as i64) as i32;
            }
        }
    }
    tables
}

/// Paints `rows` from `first`, starting at `top`, down to `bottom`. Returns
/// how many fit.
pub fn paint(
    canvas: &mut Canvas,
    (rows, first): (&[Row], usize),
    (top, bottom): (i32, i32),
    (fonts, mono): (&Fonts, &dyn Typeface),
    palette: &Palette,
    scale: f32,
) -> usize {
    let lines = Rows { fonts, mono, rows: Vec::new(), row: Row::default(), x: 0, left: 0, right: 0 };
    let bar = (3.0 * scale).round().max(1.0) as i32;
    let thin = scale.round().max(1.0) as i32;
    let code_background = highlight(palette.background, palette.foreground);
    let mut y = top;
    let mut shown = 0;
    for row in rows.iter().skip(first) {
        if y + row.height > bottom && shown > 0 {
            break;
        }
        if let Some((left, right)) = row.code {
            canvas.rect(left, y, right - left, row.height, code_background);
        }
        for x in &row.quote_bars {
            canvas.rect(*x, y, bar, row.height, palette.line);
        }
        if let Some((left, right)) = row.rule {
            canvas.rect(left, y + row.height / 2 - thin / 2, right - left, thin, palette.line);
        }
        let baseline = y + row.ascent;
        for piece in &row.pieces {
            let font = lines.font(piece.face);
            let width = Canvas::text_width(font, piece.size, &piece.text);
            if piece.boxed {
                canvas.rect(piece.x, y, width, row.height, code_background);
            }
            let color = match piece.ink {
                Ink::Text => palette.foreground,
                Ink::Dim => palette.dim,
                Ink::Heading => palette.syntax(SyntaxInk::Heading),
                Ink::Link => palette.syntax(SyntaxInk::Link),
            };
            canvas.text(font, piece.size, piece.x, baseline, color, &piece.text);
            if piece.underline {
                canvas.rect(piece.x, baseline + 2 * thin, width, thin, color);
            }
            if piece.struck {
                canvas.rect(piece.x, baseline - row.ascent / 3, width, thin, color);
            }
        }
        y += row.height;
        shown += 1;
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_each_space_apart() {
        assert_eq!(words("a  bc d"), ["a", " ", " ", "bc", " ", "d"]);
        assert!(words("").is_empty());
    }
}
