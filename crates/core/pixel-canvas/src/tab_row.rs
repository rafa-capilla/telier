//! A row of tabs, as on the window's bars and at the top of a pane: each a
//! cell apart, round away from what they hold, the others faded halfway to
//! the bar, the one in front lit from below, a thin line along them on the
//! side of what they hold that fades after them, and a `+` after them.

use crate::{centred_baseline, fit_text, Area, Canvas, Corners, Side, Typeface, ACTIVE_LIGHT};
use color_theme::{highlight, Palette};

pub struct TabRow<'a> {
    /// The whole bar, painted in `background` first.
    pub area: Area,
    /// Each tab, its label and where it is.
    pub tabs: &'a [(&'a str, Area)],
    pub front: Option<usize>,
    /// The one under the pointer, and whether on its close button.
    pub hovered: Option<usize>,
    pub close_hovered: bool,
    pub plus: Area,
    /// Whether its `+` is under the pointer.
    pub plus_hovered: bool,
    /// Where the tabs go: the line along them fades up to its end.
    pub room: Area,
    /// The side the tabs face, with the line along them there and their
    /// round corners on the other.
    pub facing: Side,
    /// Whether the line runs whole across the room and over the one in
    /// front too, apart from what the tabs hold, and between each tab and
    /// the next, or the one in front joins it and the line fades after the
    /// tabs.
    pub apart: bool,
    pub background: u32,
    pub front_background: u32,
}

/// Where the tabs go in a bar `area`, after a title `title_width` wide: as
/// wide as `maximum_tab_width` at most, `spacing` apart, and a square `+`
/// after them as far again.
pub fn tab_layout(
    area: Area,
    title_width: i32,
    count: usize,
    maximum_tab_width: i32,
    spacing: i32,
) -> (Vec<Area>, Area) {
    let (x, y, width, height) = area;
    let start = x + title_width.clamp(0, width.max(0));
    let plus_width = height.min(width).max(0);
    let gaps = spacing * count as i32;
    let room = (x + width - (start + plus_width + gaps)).max(0);
    let tab_width = match count {
        0 => 0,
        _ => (room / count as i32).min(maximum_tab_width),
    };
    let step = tab_width + spacing;
    let tabs = (0..count as i32).map(|index| (start + index * step, y, tab_width, height)).collect();
    (tabs, (start + count as i32 * step, y, plus_width, height))
}

/// The close button of a tab: the square at its right.
pub fn tab_close((x, y, width, height): Area) -> Area {
    let side = height.min(width);
    (x + width - side, y, side, height)
}

/// The strip of `area` along `side`, `thickness` thick.
fn strip_on((x, y, width, height): Area, side: Side, thickness: i32) -> Area {
    match side {
        Side::Left => (x, y, thickness.min(width), height),
        Side::Right => (x + width - thickness.min(width), y, thickness.min(width), height),
        Side::Top => (x, y, width, thickness.min(height)),
        Side::Bottom => (x, y + height - thickness.min(height), width, thickness.min(height)),
    }
}

impl Canvas<'_> {
    /// Paints `row`, with lines `border` thick and corners of `radius`;
    /// without a font, without their text.
    pub fn tab_row(
        &mut self,
        row: &TabRow,
        (border, radius): (i32, i32),
        font: Option<(&dyn Typeface, f32)>,
        palette: &Palette,
    ) {
        let (x, y, width, height) = row.area;
        self.rect(x, y, width, height, row.background);
        // The others, like the one in front but faded: halfway to what is
        // under them, whatever the colours are.
        let faded = crate::blend(row.background, row.front_background, 128);
        let round = Corners::away_from(row.facing);
        let lit = |index: usize, color: u32| match Some(index) == row.hovered && !row.close_hovered {
            // The one under the pointer, a step toward the text, unless the
            // pointer is on its close button, which is all that lights then.
            true => highlight(color, palette.bar_foreground),
            false => color,
        };
        for (index, (_, tab)) in row.tabs.iter().enumerate().filter(|(index, _)| Some(*index) != row.front) {
            let color = lit(index, faded);
            let under = self.corners(*tab, radius, round);
            self.area(*tab, color);
            self.close_hovered(row, index, *tab, color, palette);
            self.round_corners(*tab, radius, round, &under);
        }
        if let Some((index, (_, front))) = row.front.and_then(|index| Some((index, row.tabs.get(index)?))) {
            // From the one in front, a thin line along all the tabs on the
            // side they face, and fading after them into the bar up to the
            // end of their room: what is in front, apart from what is not.
            // A step from the bar toward its text.
            let thin = (border / 2).max(1);
            let line = crate::blend(row.background, palette.bar_foreground, 48);
            let start = row.tabs.first().map_or(front.0, |(_, first)| first.0);
            let tabs_end = row.tabs.last().map_or(front.0 + front.2, |(_, last)| last.0 + last.2);
            let along = strip_on(*front, row.facing, thin);
            let line_area = match row.apart {
                true => (row.room.0, along.1, row.room.2, along.3),
                false => (start, along.1, tabs_end - start, along.3),
            };
            self.area(line_area, line);
            if !row.apart {
                let fade = (row.room.0 + row.room.2 - tabs_end).max(0);
                self.fading_line((tabs_end, along.1, fade, along.3), line, row.background);
            }
            let under = self.corners(*front, radius, round);
            // Under the pointer, a step toward the text, lit all the same.
            let color = lit(index, row.front_background);
            self.area(*front, color);
            // The one in front lit from below, wherever what it holds is.
            self.light(*front, Side::Bottom, palette.active, ACTIVE_LIGHT);
            self.close_hovered(row, index, *front, color, palette);
            self.round_corners(*front, radius, round, &under);
            if row.apart {
                self.area(line_area, line);
                for (_, tab) in row.tabs.iter().skip(1) {
                    self.area((tab.0, tab.1, thin, tab.3), line);
                }
            }
        }
        if row.plus_hovered {
            // Like a tab: square toward what they hold.
            self.rounded_rect(row.plus, radius, round, highlight(row.background, palette.bar_foreground));
        }
        let Some((font, size)) = font else { return };
        let padding = (height as f32 * 0.4).round() as i32;
        for (index, (label, tab)) in row.tabs.iter().enumerate() {
            let color = if Some(index) == row.front { palette.bar_foreground } else { palette.bar_dim };
            let close = tab_close(*tab);
            let text = fit_text(font, size, label, tab.2 - 2 * padding - close.2);
            self.text(font, size, tab.0 + padding, tab.1 + centred_baseline(font, size, tab.3), color, &text);
            self.centred_text(font, size, close, palette.bar_dim, "×");
        }
        self.centred_text(font, size, row.plus, palette.bar_dim, "+");
    }

    /// The close button of the tab `index` at `tab`, if the pointer is on
    /// it: its whole cell, as on a pane's bar, a step toward the text from
    /// `color`, the tab's own, which does not light then.
    fn close_hovered(&mut self, row: &TabRow, index: usize, tab: Area, color: u32, palette: &Palette) {
        if row.hovered == Some(index) && row.close_hovered {
            self.area(tab_close(tab), highlight(color, palette.bar_foreground));
        }
    }

    fn area(&mut self, (x, y, width, height): Area, color: u32) {
        self.rect(x, y, width, height, color);
    }
}
