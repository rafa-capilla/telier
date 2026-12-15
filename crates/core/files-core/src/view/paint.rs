//! Painting the rows in sight.

use super::{Geometry, View};
use crate::listing::EntryKind;
use crate::tree::Row;
use color_theme::{Palette, Theme};
use file_icons::Entry;
use pixel_canvas::Typeface;
use pixel_canvas::{centred_baseline, fit_text, Canvas, LineMetrics, ScrollBar, Side, ACTIVE_LIGHT};

/// What the rows are painted with.
struct Style<'a> {
    font: &'a dyn Typeface,
    size: f32,
    scale: f32,
    baseline: i32,
    palette: &'a Palette,
}

impl Style<'_> {
    fn pixels(&self, length: f32) -> i32 {
        (length * self.scale).round().max(1.0) as i32
    }
}

impl View {
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        font: &dyn Typeface,
        scale: f32,
        focused: bool,
        (theme, palette): (Theme, &Palette),
    ) {
        let size = (13.0 * scale).round();
        let row_height = (LineMetrics::measure(font, size).line_height as f32 * 1.3).round() as i32;
        let style = Style { font, size, scale, baseline: centred_baseline(font, size, row_height), palette };
        let top = style.pixels(4.0);
        let geometry = Geometry {
            top,
            row_height,
            left: style.pixels(6.0),
            indent: style.pixels(16.0),
            page: ((canvas.height as i32 - top) / row_height).max(1) as usize,
            drag_start: style.pixels(6.0),
        };
        if geometry != self.geometry {
            let selected_in_sight = self.in_sight(self.session.selected_index());
            self.geometry = geometry;
            if selected_in_sight {
                self.reveal();
            }
        }
        self.clamp();

        canvas.fill(palette.background);
        let side = style.pixels(16.0);
        let icon_room = if self.icons.is_some() { side + style.pixels(5.0) } else { 0 };
        let selected = self.session.tree().selected();
        // One more than those that fit whole.
        for (index, row) in self.session.rows().iter().skip(self.top).take(geometry.page + 1).enumerate() {
            let y = geometry.top + index as i32 * row_height;
            if row.path == selected {
                let width = canvas.width as i32;
                canvas.rect(0, y, width, row_height, if focused { palette.selected } else { palette.surface });
                if focused {
                    canvas.light((0, y, width, row_height), Side::Left, palette.focus, ACTIVE_LIGHT);
                }
            }
            let name_x = icon_x(&geometry, row.depth, style.pixels(2.0)) + icon_room;
            paint_row(canvas, row, y, name_x, &geometry, &style);
        }
        self.paint_icons(canvas, side, style.pixels(2.0), theme);
        // In the room kept at the right of the names.
        let room = style.pixels(8.0);
        let strip = (canvas.width as i32 - room, geometry.top, room, geometry.page as i32 * row_height);
        let bar = ScrollBar {
            strip,
            total: self.session.rows().len(),
            visible: geometry.page,
            first: self.top,
            horizontal: false,
        };
        self.scroll_bar.paint(canvas, bar, palette);
    }

    /// The icon of each row in sight, `gap` after its arrow.
    pub(super) fn paint_icons(&mut self, canvas: &mut Canvas, side: i32, gap: i32, theme: Theme) {
        let Some(icons) = &mut self.icons else { return };
        let geometry = &self.geometry;
        for (index, row) in self.session.rows().iter().skip(self.top).take(geometry.page + 1).enumerate() {
            let y = geometry.top + index as i32 * geometry.row_height + (geometry.row_height - side) / 2;
            let place = (icon_x(geometry, row.depth, gap), y);
            icons.paint(canvas, &entry_of(row, &shown_name(row)), place, side as u32, theme);
        }
    }
}

/// Where what is after the arrow of a row starts.
fn icon_x(geometry: &Geometry, depth: usize, gap: i32) -> i32 {
    geometry.left + geometry.indent * (depth as i32 + 1) + gap
}

fn paint_row(canvas: &mut Canvas, row: &Row, y: i32, name_x: i32, geometry: &Geometry, style: &Style) {
    let palette = style.palette;
    let arrow_x = geometry.left + geometry.indent * row.depth as i32;
    if row.kind.unfolds() {
        let centre = (arrow_x + geometry.indent / 2, y + geometry.row_height / 2);
        paint_arrow(canvas, centre, style.pixels(4.0), row.unfolded, palette.dim);
    }
    let mut x = name_x;
    let room = |x: i32| canvas.width as i32 - x - style.pixels(8.0);
    let name = fit_text(style.font, style.size, &shown_name(row), room(x));
    let problem_x = x + Canvas::text_width(style.font, style.size, &name) + style.pixels(10.0);
    let problem = row.problem.as_ref().map(|problem| fit_text(style.font, style.size, problem, room(problem_x)));
    let ink = match row.kind {
        EntryKind::Link | EntryKind::LinkToFolder => palette.accent,
        EntryKind::Folder | EntryKind::File | EntryKind::Script => palette.foreground,
    };
    canvas.text(style.font, style.size, x, y + style.baseline, ink, &name);
    if let Some(problem) = problem {
        x = problem_x;
        canvas.text(style.font, style.size, x, y + style.baseline, palette.error, &problem);
    }
}

/// What its icon is of: a link to a folder, like a folder.
pub(super) fn entry_of<'a>(row: &Row, name: &'a str) -> Entry<'a> {
    match row.kind {
        kind if kind.unfolds() => Entry::Folder { name, open: row.unfolded },
        EntryKind::Script => Entry::Script(name),
        _ => Entry::File(name),
    }
}

/// The name of a row in one line, whatever characters it has.
pub(super) fn shown_name(row: &Row) -> String {
    let name = row.path.file_name().unwrap_or(row.path.as_os_str());
    name.to_string_lossy().chars().map(|letter| if letter.is_control() { '\u{fffd}' } else { letter }).collect()
}

/// A triangle that points down if `unfolded`, and to the right if not.
fn paint_arrow(canvas: &mut Canvas, (x, y): (i32, i32), reach: i32, unfolded: bool, color: u32) {
    for step in 0..=reach {
        let half = reach - step;
        if unfolded {
            canvas.rect(x - half, y - reach / 2 + step, 2 * half + 1, 1, color);
        } else {
            canvas.rect(x - reach / 2 + step, y - half, 1, 2 * half + 1, color);
        }
    }
}
