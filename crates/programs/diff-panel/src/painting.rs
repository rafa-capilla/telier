//! How the list of files and the diff of one are painted.

use crate::browse::added_blocks;
use crate::udiff::{File, Kind, Row, Status};
use crate::{Diff, Drawn, BLOCKS};
use color_theme::Palette;
use panel_toolkit::DrawContext;
use pixel_canvas::{fit_text, status_bar_height, Area, Canvas, LineMetrics, ScrollBar, Typeface};
use text_core::layout::shown_line;

/// The height of a file's row and of a diff's header, in logical pixels: a
/// cell of the host's grid (36) less its padding at each side (3).
const ROW: f32 = 30.0;

/// What text is painted with.
struct Pen<'a> {
    font: &'a dyn Typeface,
    size: f32,
    metrics: LineMetrics,
    padding: i32,
    palette: &'a Palette,
}

impl Pen<'_> {
    fn text(&self, canvas: &mut Canvas, x: i32, base: i32, color: u32, text: &str) -> i32 {
        canvas.text(self.font, self.size, x, base, color, text)
    }

    fn width(&self, text: &str) -> i32 {
        Canvas::text_width(self.font, self.size, text)
    }

    fn fit(&self, text: &str, maximum: i32) -> String {
        fit_text(self.font, self.size, text, maximum)
    }

    /// The baseline of text in the middle of a row `height` high at `y`.
    fn base(&self, y: i32, height: i32) -> i32 {
        y + (height - self.metrics.line_height) / 2 + self.metrics.ascent
    }
}

impl Diff {
    /// The panel: a message, or the list and the diff where they go, and
    /// the bar that says where it is.
    pub(crate) fn paint(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let palette = context.palette;
        let scale = context.scale;
        let size = (13.0 * scale).round();
        let metrics = LineMetrics::measure(self.font.as_ref(), size);
        let padding = (8.0 * scale).round() as i32;
        let status_height = status_bar_height(&metrics, padding);
        canvas.fill(palette.background);

        let message = match (&self.error, self.files.is_empty()) {
            (Some(error), _) => Some(error.clone()),
            (None, _) if !self.loaded => Some("reading the changes…".to_string()),
            (None, true) => Some(if self.commit.is_none() && self.shared.lock().unwrap().root.is_some() {
                "no changes against HEAD".to_string()
            } else {
                "no changes in this diff".to_string()
            }),
            _ => None,
        };
        if let Some(message) = message {
            self.drawn = None;
            self.list_bar.hide();
            self.diff_bar.hide();
            canvas.text(self.font.as_ref(), size, padding, padding / 2 + metrics.ascent, palette.foreground, &message);
            return;
        }

        let pen = Pen { font: self.font.as_ref(), size, metrics, padding, palette };
        let line_height = metrics.line_height;
        // The size of the buttons of the panes' bars: a cell less its padding.
        let row_height = (ROW * scale).round() as i32;
        let area = (0, 0, canvas.width as i32, canvas.height as i32 - status_height);
        let layout = self.browse.layout(area, metrics.advance, self.files.len());
        let list_rows = layout.list.map_or(0, |list| (list.3 / row_height).max(1) as usize);
        let diff_rows = layout.diff.map_or(0, |diff| ((diff.3 - row_height) / line_height).max(1) as usize);
        let row_count = self.rows().len();
        self.browse.diff_top = self.browse.diff_top.min(row_count.saturating_sub(1));
        self.drawn = Some(Drawn { layout, row_height, list_rows, diff_rows });

        if let Some(list) = layout.list {
            self.draw_list(canvas, &pen, list, row_height);
            if layout.diff.is_some() {
                let thickness = scale.round().max(1.0) as i32;
                canvas.rect(list.0 + list.2 - thickness, list.1, thickness, list.3, palette.line);
            }
        }
        if let Some(diff) = layout.diff {
            self.draw_diff(canvas, &pen, diff, row_height, layout.back);
        }
        // Each in the padding at its right, beside its rows.
        match layout.list {
            Some((x, y, width, _)) => {
                let strip = (x + width - padding, y, padding, list_rows as i32 * row_height);
                let first = self.browse.list_top;
                let bar = ScrollBar { strip, total: self.files.len(), visible: list_rows, first, horizontal: false };
                self.list_bar.paint(canvas, bar, palette);
            }
            None => self.list_bar.hide(),
        }
        match layout.diff {
            Some((x, y, width, _)) => {
                let strip = (x + width - padding, y + row_height, padding, diff_rows as i32 * line_height);
                let first = self.browse.diff_top;
                let bar = ScrollBar { strip, total: row_count, visible: diff_rows, first, horizontal: false };
                self.diff_bar.paint(canvas, bar, palette);
            }
            None => self.diff_bar.hide(),
        }

        // Where we are: in the list, the totals; in a diff, the file and the rows shown.
        let position = if layout.diff.is_none() {
            let (added, removed) = self
                .files
                .iter()
                .map(File::counts)
                .fold((0, 0), |sum, (added, removed)| (sum.0 + added, sum.1 + removed));
            format!("{} files · +{added} −{removed}", self.files.len())
        } else {
            let top = self.browse.diff_top;
            format!(
                "file {}/{} · {}–{} of {}",
                self.browse.selected + 1,
                self.files.len(),
                (top + 1).min(row_count),
                (top + diff_rows).min(row_count),
                row_count
            )
        };
        canvas.status_bar(self.font.as_ref(), size, padding, (palette.surface, palette.dim), &position);
    }

    /// The list of files in `area`, a row each, the chosen one marked.
    fn draw_list(&self, canvas: &mut Canvas, pen: &Pen, area: Area, row_height: i32) {
        let (x, y, width, height) = area;
        let palette = pen.palette;
        let advance = pen.metrics.advance;
        let block = (advance * 0.8).round() as i32;
        let block_gap = (advance * 0.25).round().max(1.0) as i32;
        let blocks_width = BLOCKS as i32 * (block + block_gap) - block_gap;
        let rows = (height / row_height).max(0) as usize;
        for (shown, (index, file)) in self.files.iter().enumerate().skip(self.browse.list_top).take(rows).enumerate() {
            let top = y + shown as i32 * row_height;
            let base = pen.base(top, row_height);
            if index == self.browse.selected {
                canvas.rect(x, top, width, row_height, palette.selected);
            }
            let (letter, letter_color) = match file.status {
                Status::Added => ("A", palette.added_foreground),
                Status::Deleted => ("D", palette.removed_foreground),
                Status::Renamed => ("R", palette.accent),
                Status::Modified => ("M", palette.dim),
            };
            let left = x + pen.padding;
            pen.text(canvas, left, base, letter_color, letter);
            let name_x = left + (2.0 * advance).round() as i32;
            // The counts and their blocks, at the right.
            let right = x + width - pen.padding;
            let (added, removed) = file.counts();
            let blocks_x = right - blocks_width;
            let counts = if file.binary {
                vec![("binary".to_string(), palette.dim)]
            } else {
                vec![
                    (format!("+{added}"), palette.added_foreground),
                    (format!(" −{removed}"), palette.removed_foreground),
                ]
            };
            let counts_width: i32 = counts.iter().map(|(text, _)| pen.width(text)).sum();
            let mut counts_x = blocks_x - (advance).round() as i32 - counts_width;
            if counts_x - name_x < (8.0 * advance) as i32 {
                // Too narrow: the name before the counts.
                counts_x = right + 1;
            } else {
                for (text, color) in &counts {
                    counts_x += pen.text(canvas, counts_x, base, *color, text);
                }
                counts_x -= counts_width;
                let green = if file.binary { 0 } else { added_blocks(added, removed, BLOCKS) };
                let red = if file.binary || added + removed == 0 { 0 } else { BLOCKS - green };
                let block_top = top + (row_height - block) / 2;
                for number in 0..BLOCKS {
                    let color = if number < green {
                        palette.added_foreground
                    } else if number < green + red {
                        palette.removed_foreground
                    } else {
                        palette.line
                    };
                    canvas.rect(blocks_x + number as i32 * (block + block_gap), block_top, block, block, color);
                }
            }
            // The name, and dimmer, the folder it is in.
            let room = counts_x - name_x - advance as i32;
            let (folder, name) = match file.path.rsplit_once('/') {
                Some((folder, name)) => (folder, name),
                None => ("", file.path.as_str()),
            };
            let name = pen.fit(name, room);
            let name_width = pen.text(canvas, name_x, base, palette.foreground, &name);
            let folder_room = room - name_width - advance as i32;
            if !folder.is_empty() && folder_room > 0 {
                let folder = pen.fit(folder, folder_room);
                pen.text(canvas, name_x + name_width + advance as i32, base, palette.dim, &folder);
            }
        }
    }

    /// The button back to the list at the left of a header at `(x, y)`, a
    /// square as high as the header, `size`, with the arrow in its middle,
    /// half its size, like the icons of the panes' bars. Returns where it ends.
    fn draw_back(&self, canvas: &mut Canvas, pen: &Pen, (x, y): (i32, i32), size: i32) -> i32 {
        let palette = pen.palette;
        canvas.rect(x, y, size, size, palette.selected);
        let arrow = size as f32 / 2.0;
        let thickness = (pen.padding as f32 / 5.0).max(1.5);
        let (start, middle) = (x as f32 + (size as f32 - arrow) / 2.0, y as f32 + size as f32 / 2.0);
        let tip = (start, middle);
        canvas.stroke(&[tip, (start + arrow, middle)], thickness, palette.foreground);
        canvas.stroke(
            &[(start + arrow / 2.0, middle - arrow / 2.0), tip, (start + arrow / 2.0, middle + arrow / 2.0)],
            thickness,
            palette.foreground,
        );
        x + size
    }

    /// The diff of the chosen file in `area`, under a header with its name
    /// and counts (and a button back to the list, with `back`).
    fn draw_diff(&self, canvas: &mut Canvas, pen: &Pen, area: Area, row_height: i32, back: bool) {
        let Some(file) = self.files.get(self.browse.selected) else { return };
        let (x, y, width, height) = area;
        let palette = pen.palette;
        let advance = pen.metrics.advance;
        let line_height = pen.metrics.line_height;
        let right = x + width;

        canvas.rect(x, y, width, row_height, palette.file_background);
        let base = pen.base(y, row_height);
        let mut header_x = x + pen.padding;
        if back {
            header_x = self.draw_back(canvas, pen, (x, y), row_height) + pen.padding;
        }
        let what = match (file.status, &file.old_path) {
            (Status::Renamed, Some(old)) => format!("{old} → {}", file.path),
            _ => file.path.clone(),
        };
        let tag = match file.status {
            Status::Added => " (new)",
            Status::Deleted => " (deleted)",
            Status::Renamed => " (renamed)",
            Status::Modified => "",
        };
        let (added, removed) = file.counts();
        let counts = if file.binary { "  binary".to_string() } else { format!("  +{added} −{removed}") };
        let room = right - pen.padding - header_x - pen.width(tag) - pen.width(&counts);
        header_x += pen.text(canvas, header_x, base, palette.foreground, &pen.fit(&what, room.max(0)));
        header_x += pen.text(canvas, header_x, base, palette.dim, tag);
        if file.binary {
            pen.text(canvas, header_x, base, palette.dim, &counts);
        } else {
            header_x += pen.text(canvas, header_x, base, palette.added_foreground, &format!("  +{added}"));
            pen.text(canvas, header_x, base, palette.removed_foreground, &format!(" −{removed}"));
        }

        // Gutter: old and new line numbers, as wide as the biggest.
        let lines = file.hunks.iter().flat_map(|hunk| &hunk.lines);
        let digits = lines.map(|line| line.old.max(line.new).unwrap_or(0)).max().unwrap_or(0).to_string().len();
        let number_width = (digits as f32 * advance).ceil() as i32;
        let gutter_x = x + pen.padding;
        let text_x = gutter_x + 2 * number_width + (3.0 * advance) as i32;
        let columns = ((right - text_x - pen.padding) as f32 / advance).floor().max(1.0) as usize;
        let rows = ((height - row_height) / line_height).max(0) as usize;
        let mut row_y = y + row_height;
        for row in self.rows().into_iter().skip(self.browse.diff_top).take(rows) {
            let base = row_y + pen.metrics.ascent;
            match row {
                Row::Hunk(hunk_index) => {
                    let header: String = file.hunks[hunk_index].header.chars().take(columns + 8).collect();
                    pen.text(canvas, gutter_x, base, palette.hunk_foreground, &header);
                }
                Row::Line(hunk_index, line_index) => {
                    let line = &file.hunks[hunk_index].lines[line_index];
                    let (background, mark, mark_foreground) = match line.kind {
                        Kind::Added => (Some(palette.added_background), "+", palette.added_foreground),
                        Kind::Removed => (Some(palette.removed_background), "−", palette.removed_foreground),
                        Kind::Context => (None, " ", palette.dim),
                    };
                    if let Some(background) = background {
                        canvas.rect(x, row_y, width, line_height, background);
                    }
                    let number =
                        |number: Option<u32>| number.map_or_else(String::new, |number| format!("{number:>digits$}"));
                    pen.text(canvas, gutter_x, base, palette.dim, &number(line.old));
                    pen.text(canvas, gutter_x + number_width + advance as i32, base, palette.dim, &number(line.new));
                    pen.text(canvas, text_x - (1.5 * advance) as i32, base, mark_foreground, mark);
                    canvas.grid_text(
                        pen.font,
                        pen.size,
                        (text_x, base),
                        advance,
                        palette.foreground,
                        &shown_line(&line.text).text.iter().take(columns).collect::<String>(),
                    );
                }
            }
            row_y += line_height;
        }
    }
}
