//! Painting the text panel: the notice of a change on disk at the top, the
//! rows of the text with the selection and the cursor, the scroll bar, and
//! the foot with the cursor's place.

use crate::formatted::{self, Fonts, Measures};
use crate::{DiskChoice, Text, View};
use color_theme::{highlight, SyntaxInk};
use panel_toolkit::{DrawContext, ScrollBar, TextArea};
use pixel_canvas::{status_bar_height, Canvas, LineMetrics};
use syntax_highlighting::Piece;
use text_core::editing::Position;
use text_core::layout::{shown_line, Layout};
use text_core::markdown;

impl Text {
    pub fn paint(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        if self.formatted {
            self.paint_formatted(canvas, context);
            return;
        }
        let palette = context.palette;
        let size = (14.0 * context.scale).round();
        let metrics = LineMetrics::measure(self.font.as_ref(), size);
        let (line_height, ascent, advance) = (metrics.line_height, metrics.ascent, metrics.advance);
        let padding = (10.0 * context.scale).round() as i32;
        let foot = status_bar_height(&metrics, padding);
        canvas.fill(palette.background);

        let notice_height = if self.editor.disk_changed() { line_height + padding } else { 0 };
        self.paint_disk_notice(canvas, context, notice_height, padding);

        let top = notice_height + padding / 2;
        let columns = ((canvas.width as i32 - 2 * padding) as f32 / advance).floor().max(1.0) as usize;
        let rows = ((canvas.height as i32 - top - foot) / line_height).max(1) as usize;
        self.view = View { left: padding, top, line_height, advance, rows, columns };
        let lines = self.editor.lines();
        let layout = Layout::new(lines, columns);
        let cursor = layout.place_of(lines, self.editor.cursor());
        if let Some(line) = self.wanted_top_line.take() {
            self.top = layout.first_row(line.min(lines.len() - 1));
            self.follow_cursor = false;
        }
        if std::mem::take(&mut self.follow_cursor) {
            self.top = self.top.clamp((cursor.0 + 1).saturating_sub(rows), cursor.0);
        }
        self.top = self.top.min(layout.rows().saturating_sub(rows));
        self.top_line = layout.line_at(self.top).0;

        let last_line = layout.line_at(self.top + rows - 1).0;
        let coloured = match &mut self.highlighter {
            Some(highlighter) => highlighter.pieces(lines, last_line),
            None => &[],
        };
        let selection = self.editor.selection();
        let selected =
            if context.focused { palette.selected } else { highlight(palette.background, palette.foreground) };
        for index in 0..rows.min(layout.rows() - self.top) {
            let (line, row) = layout.line_at(self.top + index);
            let shown = shown_line(&lines[line]);
            let range = shown.rows(columns).swap_remove(row);
            let (start, end) = (range.start, range.end.min(range.start + columns));
            let y = top + index as i32 * line_height;
            if let Some((from, to)) = selection.filter(|(from, to)| (from.line..=to.line).contains(&line)) {
                let first = if from.line == line { shown.starts[from.column] } else { 0 };
                let last = if to.line == line { shown.starts[to.column] } else { shown.text.len() + 1 };
                let (first, last) = (first.max(start), last.min(end + 1).min(start + columns));
                if last > first {
                    let x = padding + ((first - start) as f32 * advance).round() as i32;
                    let width = ((last - first) as f32 * advance).round() as i32;
                    canvas.rect(x, y, width, line_height, selected);
                }
            }
            let plain = [Piece { start: 0, end: lines[line].chars().count(), ink: SyntaxInk::Plain }];
            let pieces = coloured.get(line).map_or(&plain[..], Vec::as_slice);
            for piece in pieces {
                let (from, to) = (shown.starts[piece.start].max(start), shown.starts[piece.end].min(end));
                if from < to {
                    let text: String = shown.text[from..to].iter().collect();
                    let x = padding + ((from - start) as f32 * advance).round() as i32;
                    canvas.grid_text(
                        self.font.as_ref(),
                        size,
                        (x, y + ascent),
                        advance,
                        palette.syntax(piece.ink),
                        &text,
                    );
                }
            }
        }

        let caret_x = padding + (cursor.1 as f32 * advance).round() as i32;
        let caret_y = top + (cursor.0 as i32 - self.top as i32) * line_height;
        let caret_width = context.scale.round().max(1.0) as i32 * 2;
        let visible = (self.top..self.top + rows).contains(&cursor.0);
        if context.focused && visible {
            canvas.rect(caret_x, caret_y, caret_width, line_height, palette.foreground);
        }
        self.caret = (self.editable() && visible).then_some(TextArea {
            x: caret_x,
            y: caret_y,
            width: caret_width as u32,
            height: line_height as u32,
        });

        let strip = (canvas.width as i32 - padding, top, padding, rows as i32 * line_height);
        let bar = ScrollBar { strip, total: layout.rows(), visible: rows, first: self.top, horizontal: false };
        self.scroll_bar.paint(canvas, bar, palette);

        let Position { line, column } = self.editor.cursor();
        let place = format!("Ln {}, Col {}", line + 1, column + 1);
        canvas.status_bar(self.font.as_ref(), size, padding, (palette.surface, palette.dim), &place);
        let said = self.problem.as_deref().or(self.notice.as_deref());
        if let Some(said) = said {
            let color = if self.problem.is_some() { palette.error } else { palette.dim };
            let baseline = canvas.height as i32 - foot + padding / 4 + ascent;
            canvas.text(self.font.as_ref(), size, padding, baseline, color, said);
        }
    }

    /// The Markdown formatted, read only, with the scroll bar, and at the
    /// foot that it is so.
    fn paint_formatted(&mut self, canvas: &mut Canvas, context: &DrawContext) {
        let palette = context.palette;
        let size = (15.0 * context.scale).round();
        let metrics = LineMetrics::measure(self.font.as_ref(), size);
        let padding = (10.0 * context.scale).round() as i32;
        let foot = status_bar_height(&metrics, padding);
        canvas.fill(palette.background);
        let view = &mut self.formatted_view;
        let fonts = view.fonts.get_or_insert_with(Fonts::load);
        let left = 2 * padding;
        let measures = Measures { left, right: canvas.width as i32 - 2 * padding, size, scale: context.scale };
        let text = self.editor.text();
        if view.laid_out.as_ref() != Some(&(text.clone(), measures)) {
            view.rows = formatted::lay_out(&markdown::blocks(&text), fonts, self.font.as_ref(), measures);
            view.laid_out = Some((text, measures));
        }
        let (top, bottom) = (padding, canvas.height as i32 - foot);
        if let Some(line) = view.wanted_line.take() {
            view.top = view.rows.iter().position(|row| row.line >= line).unwrap_or(0);
        }
        // The last rows fill the view at most.
        let mut room = bottom - top;
        let last_top = view.rows.iter().rposition(|row| {
            room -= row.height;
            room < 0
        });
        view.top = view.top.min(last_top.map_or(0, |last| last + 1));
        self.top_line = view.rows.get(view.top).map_or(0, |row| row.line);
        let shown = formatted::paint(
            canvas,
            (&view.rows, view.top),
            (top, bottom),
            (fonts, self.font.as_ref()),
            palette,
            context.scale,
        );
        view.shown = shown;
        let strip = (canvas.width as i32 - padding, top, padding, bottom - top);
        let bar = ScrollBar { strip, total: view.rows.len(), visible: shown, first: view.top, horizontal: false };
        self.scroll_bar.paint(canvas, bar, palette);
        canvas.status_bar(
            self.font.as_ref(),
            (14.0 * context.scale).round(),
            padding,
            (palette.surface, palette.dim),
            "formatted, read only",
        );
        self.caret = None;
    }

    /// The notice that the file changed on disk, with its buttons, `height`
    /// high at the top; none without a change.
    fn paint_disk_notice(&mut self, canvas: &mut Canvas, context: &DrawContext, height: i32, padding: i32) {
        self.disk_buttons.clear();
        if height == 0 {
            return;
        }
        let palette = context.palette;
        let size = (14.0 * context.scale).round();
        let metrics = LineMetrics::measure(self.font.as_ref(), size);
        let baseline = (height - metrics.line_height) / 2 + metrics.ascent;
        canvas.rect(0, 0, canvas.width as i32, height, palette.surface);
        let mut x = padding;
        x += canvas.text(self.font.as_ref(), size, x, baseline, palette.error, "Changed on disk.") + padding;
        let button_top = padding / 4;
        let button_height = height - 2 * button_top;
        for (choice, label) in [(DiskChoice::KeepMine, "Keep mine"), (DiskChoice::TakeDisk, "Take the disk's")] {
            let width = Canvas::text_width(self.font.as_ref(), size, label) + padding;
            canvas.rect(x, button_top, width, button_height, highlight(palette.surface, palette.foreground));
            canvas.text(self.font.as_ref(), size, x + padding / 2, baseline, palette.foreground, label);
            self.disk_buttons.push((choice, (x, button_top, width, button_height)));
            x += width + padding / 2;
        }
    }
}
