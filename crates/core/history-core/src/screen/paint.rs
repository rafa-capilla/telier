//! Painting the bars, the branches and the menu; the commits are in `rows`.

use super::{Layout, Menu, Screen, Writing};
use crate::actions;
use crate::model::ReferenceKind;
use crate::ports::Query;
use color_theme::{highlight, Palette};
use pixel_canvas::Typeface;
use pixel_canvas::{centred_baseline, fit_text, status_bar_height, Canvas, LineMetrics, ScrollBar};

/// What things are painted with.
pub(super) struct Style<'a> {
    pub font: &'a dyn Typeface,
    pub size: f32,
    pub scale: f32,
    pub baseline: i32,
    pub row_height: i32,
    pub palette: &'a Palette,
    pub focused: bool,
}

impl Style<'_> {
    pub fn pixels(&self, length: f32) -> i32 {
        (length * self.scale).round().max(1.0) as i32
    }

    pub fn width(&self, text: &str) -> i32 {
        Canvas::text_width(self.font, self.size, text)
    }

    /// `text` in the row at `y`, cut to `room`. Returns its width.
    pub fn text(&self, canvas: &mut Canvas, (x, y): (i32, i32), room: i32, color: u32, text: &str) -> i32 {
        if room <= 0 {
            return 0;
        }
        // Cut first by letters, so that a long text is not measured whole.
        let shown: String = text.chars().take(1 + room as usize / 2).map(shown_letter).collect();
        let fitted = fit_text(self.font, self.size, &shown, room);
        canvas.text(self.font, self.size, x, y + self.baseline, color, &fitted)
    }
}

fn shown_letter(letter: char) -> char {
    if letter.is_control() {
        '\u{fffd}'
    } else {
        letter
    }
}

impl Screen {
    pub fn paint(&mut self, canvas: &mut Canvas, font: &dyn Typeface, scale: f32, focused: bool, palette: &Palette) {
        let size = (13.0 * scale).round();
        let metrics = LineMetrics::measure(font, size);
        let row_height = (metrics.line_height as f32 * 1.3).round() as i32;
        let baseline = centred_baseline(font, size, row_height);
        let style = Style { font, size, scale, baseline, row_height, palette, focused };
        let padding = style.pixels(8.0);
        let (width, height) = (canvas.width as i32, canvas.height as i32);
        let top = row_height + style.pixels(6.0);
        let layout = Layout {
            branches: if width < style.pixels(620.0) { 0 } else { style.pixels(190.0) },
            top,
            row_height,
            page: ((height - top - status_bar_height(&metrics, padding)) / row_height).max(1) as usize,
            width,
            height,
        };
        if layout != self.layout {
            let was_in_sight = self.selected_in_sight();
            self.layout = layout;
            self.menu = None;
            if layout.branches == 0 && self.writing == Writing::Branches {
                self.writing = Writing::Commits;
            }
            self.settle(was_in_sight);
        }
        if let Some(asked) = self.menu_asked.take() {
            self.open_menu(asked, &style);
        }

        canvas.fill(palette.background);
        self.paint_rows(canvas, &style);
        self.paint_branches(canvas, &style);
        self.paint_scroll_bars(canvas, padding, palette);
        self.paint_filter(canvas, &style);
        let position = self.position();
        canvas.status_bar(font, size, padding, (palette.surface, palette.dim), &position);
        if let Some(error) = self.session.error() {
            let y = height - status_bar_height(&metrics, padding) - row_height;
            canvas.rect(0, y, width, row_height, palette.surface);
            style.text(canvas, (padding, y), width - 2 * padding, palette.error, error);
        }
        if let Some(menu) = &self.menu {
            self.paint_menu(canvas, menu, &style);
        }
    }

    fn position(&self) -> String {
        let count = self.session.row_count();
        let more = if self.session.graph().has_more() { "+" } else { "" };
        let at = self.session.selected_index().map_or(0, |index| index + 1);
        let reading = if self.session.is_waiting() { "reading…  " } else { "" };
        let line = if self.session.view().main_line.is_some() { "main line  " } else { "" };
        format!("{reading}{line}{at} of {count}{more}")
    }

    fn paint_filter(&self, canvas: &mut Canvas, style: &Style) {
        let (palette, layout) = (style.palette, &self.layout);
        let x = layout.branches;
        canvas.rect(x, 0, layout.width - x, layout.top, palette.surface);
        let is_written = self.writing == Writing::Filter && style.focused;
        let line = if is_written { palette.focus } else { palette.line };
        canvas.rect(x, layout.top - style.pixels(1.0), layout.width - x, style.pixels(1.0), line);
        let place = (x + style.pixels(8.0), style.pixels(3.0));
        let room = layout.width - x - style.pixels(16.0);
        let written = if self.filter.is_empty() && !is_written {
            style.text(canvas, place, room, palette.dim, "Filter by subject, author or identifier  (/)");
            0
        } else {
            style.text(canvas, place, room, palette.foreground, &self.filter)
        };
        if is_written {
            let y = place.1 + style.pixels(3.0);
            let caret = place.0 + written + 1;
            canvas.rect(caret, y, style.pixels(1.0), style.row_height - style.pixels(6.0), palette.focus);
        }
    }

    /// Each list's, in the padding at its right, beside its rows.
    fn paint_scroll_bars(&mut self, canvas: &mut Canvas, padding: i32, palette: &Palette) {
        let layout = self.layout;
        let height = layout.page as i32 * layout.row_height;
        let commits = (layout.width - padding, layout.top, padding, height);
        let bar = ScrollBar {
            strip: commits,
            total: self.session.row_count(),
            visible: layout.page,
            first: self.top,
            horizontal: false,
        };
        self.commits_bar.paint(canvas, bar, palette);
        if layout.branches == 0 {
            self.branches_bar.hide();
            return;
        }
        let strip = (layout.branches - padding, layout.top, padding, height);
        let total = self.queries().len();
        let bar = ScrollBar { strip, total, visible: layout.page, first: self.branches_top, horizontal: false };
        self.branches_bar.paint(canvas, bar, palette);
    }

    fn paint_branches(&self, canvas: &mut Canvas, style: &Style) {
        let (palette, layout) = (style.palette, &self.layout);
        if layout.branches == 0 {
            return;
        }
        canvas.rect(0, 0, layout.branches, layout.height, palette.surface);
        canvas.rect(layout.branches - 1, 0, 1, layout.height, palette.line);
        let padding = style.pixels(8.0);
        style.text(
            canvas,
            (padding, style.pixels(3.0)),
            layout.branches - 2 * padding,
            palette.dim,
            "Branches and tags",
        );
        let references = self.session.references();
        for (index, query) in self.queries().iter().skip(self.branches_top).take(layout.page).enumerate() {
            let y = layout.top + index as i32 * style.row_height;
            if query == self.session.query() {
                let is_focused = style.focused && self.writing == Writing::Branches;
                let color =
                    if is_focused { palette.selected } else { highlight(palette.background, palette.foreground) };
                canvas.rect(0, y, layout.branches - 1, style.row_height, color);
            }
            let reference = match query {
                Query::All => None,
                Query::Reference(name) => references.iter().find(|reference| reference.name == *name),
            };
            let (label, color) = match reference {
                None => ("All", palette.foreground),
                Some(reference) => (reference.label.as_str(), reference_color(reference.kind, palette)),
            };
            let mut x = padding;
            if reference.is_some_and(|reference| reference.is_current) {
                // Painted: the font may not have it.
                let radius = 3.0 * style.scale;
                let centre = (x as f32 + radius, y as f32 + style.row_height as f32 / 2.0);
                canvas.disc(centre, radius, palette.accent);
                x += style.pixels(11.0);
            }
            style.text(canvas, (x, y), layout.branches - x - padding, color, label);
        }
    }

    fn open_menu(&mut self, asked: (i32, i32), style: &Style) {
        let available = actions::available(&self.session);
        let widest = available.iter().map(|entry| style.width((entry.title)(&self.session))).max().unwrap_or(0);
        let width = widest + style.width("Escape") + style.pixels(40.0);
        let place = self.layout.menu_at(asked, width, available.len());
        self.menu = Some(Menu { place, actions: available.iter().map(|entry| entry.action).collect(), at: None });
    }

    fn paint_menu(&self, canvas: &mut Canvas, menu: &Menu, style: &Style) {
        let palette = style.palette;
        let place = menu.place;
        let border = style.pixels(1.0);
        let height = place.rows as i32 * style.row_height;
        canvas.rect(place.x - border, place.y - border, place.width + 2 * border, height + 2 * border, palette.line);
        canvas.rect(place.x, place.y, place.width, height, palette.surface);
        for (index, action) in menu.actions.iter().enumerate() {
            let Some(entry) = actions::ACTIONS.iter().find(|entry| entry.action == *action) else { continue };
            let y = place.y + index as i32 * style.row_height;
            if menu.at == Some(index) {
                canvas.rect(place.x, y, place.width, style.row_height, palette.selected);
            }
            let padding = style.pixels(10.0);
            style.text(canvas, (place.x + padding, y), place.width, palette.foreground, (entry.title)(&self.session));
            let key = entry.keys.first().map_or("", |key| if *key == " " { "Space" } else { key });
            let x = place.x + place.width - padding - style.width(key);
            style.text(canvas, (x, y), place.width, palette.dim, key);
        }
    }
}

pub(super) fn reference_color(kind: ReferenceKind, palette: &Palette) -> u32 {
    match kind {
        ReferenceKind::Head => palette.accent,
        ReferenceKind::Branch => palette.added_foreground,
        ReferenceKind::Remote => palette.hunk_foreground,
        ReferenceKind::Tag => palette.ansi[3],
    }
}
