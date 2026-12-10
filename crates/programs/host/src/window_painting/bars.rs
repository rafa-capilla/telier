//! The host's bars and menus: the tabs, the side bar, the section of new
//! panes, the program's menu button, the window's own buttons and the
//! menus.

use super::pixels::{area, centred_text, side_of, Pixels};
use super::{KindButton, KindPickerView, KindsBar, MenuView, SideBar, SideRow, TabBar, WindowButtons};
use crate::panel_icon::{self, PanelIcon};
use crate::window_chrome::{CornerButton, CornerCell};
use crate::window_layout::{centred_square, close_button, new_pane_icon, NewPaneIcon};
use crate::window_state::ThemeChoice;
use color_theme::{highlight, Palette};
use pixel_canvas::Point;
use pixel_canvas::Typeface;
use pixel_canvas::{centred_baseline, fit_text, read_tiles, recolored, Area, Canvas, Corners, Side, TabRow};
use std::sync::LazyLock;
use workbench::geometry::{Edge, Rect};

pub(super) fn paint_tab_bar(
    window: &mut Pixels,
    tab_bar: &TabBar,
    (border, radius): (u32, u32),
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    let tabs: Vec<(&str, Area)> = tab_bar.tabs.iter().map(|(label, rect)| (*label, area(*rect))).collect();
    let row = TabRow {
        area: area(tab_bar.rect),
        tabs: &tabs,
        front: tab_bar.front,
        hovered: tab_bar.hovered,
        close_hovered: tab_bar.close_hovered,
        plus: area(tab_bar.plus),
        plus_hovered: tab_bar.plus_hovered,
        room: area(tab_bar.room),
        facing: side_of(tab_bar.panes_side),
        apart: false,
        background: tab_bar.background,
        front_background: tab_bar.front_background,
    };
    window.canvas().tab_row(&row, (border as i32, radius as i32), font, palette);
}

/// A line along `rect`, from `line` at its left into `background` at its
/// right.
fn paint_fading(window: &mut Pixels, rect: Rect, line: u32, background: u32) {
    for step in 0..rect.width {
        let colour = pixel_canvas::blend(line, background, step * 255 / rect.width);
        window.fill(Rect { x: rect.x + step, width: 1, ..rect }, colour);
    }
}

/// The close button of the tab or row `rect` under the pointer, its whole
/// cell, as on a pane's bar: a step toward the text from `color`, the
/// tab's own, which does not light then.
fn paint_close_hovered(window: &mut Pixels, rect: Rect, color: u32, palette: &Palette) {
    window.fill(close_button(rect, rect.height), highlight(color, palette.bar_foreground));
}

/// A button with nothing under it but the bar, under the pointer: lit in
/// `color`, with the `round` corners round.
fn paint_hovered(window: &mut Pixels, rect: Rect, (radius, round): (u32, Corners), color: u32) {
    let under = window.corners(rect, radius, round);
    window.fill(rect, color);
    window.round_corners(rect, radius, round, &under);
}

pub(super) fn paint_side_bar(
    window: &mut Pixels,
    side_bar: &SideBar,
    (border, radius): (u32, u32),
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    window.fill(side_bar.rect, palette.window);
    // A row as drawn: a project's, its folder's tab, a padding short.
    let drawn = |row: &SideRow| {
        match row.is_project {
            true => side_bar.folders.iter().map(|(folder, _)| folder.tab).find(|tab| tab.y == row.rect.y),
            false => None,
        }
        .unwrap_or(row.rect)
    };
    // Each project a folder, its tab apart from its body: the one in front
    // in the colour of the bars, the others halfway to the window's, like
    // the tabs across.
    let faded = pixel_canvas::blend(palette.window, palette.bar, 128);
    for &(folder, is_front) in side_bar.folders {
        let color = if is_front { palette.bar } else { faded };
        if folder.body.height > 0 {
            // Square at its top left, under the tab.
            let round = Corners { top_left: false, ..Corners::ALL };
            let under = window.corners(folder.body, radius, round);
            window.fill(folder.body, color);
            // The workspace in front, lit from the window's edge the bar is
            // on, inwards, and the one under the pointer a step toward the text,
            // inside the folder's corners.
            let inside = |row: &&SideRow| row.rect.y >= folder.body.y && row.rect.bottom() <= folder.body.bottom();
            for row in side_bar.rows.iter().filter(|row| !row.is_project).filter(inside) {
                let row_color = match row.is_hovered && !row.is_close_hovered {
                    true => highlight(color, palette.bar_foreground),
                    false => color,
                };
                window.fill(row.rect, row_color);
                if row.is_front {
                    window.light(row.rect, side_bar.outer_side, palette.active);
                }
                if row.is_close_hovered {
                    paint_close_hovered(window, row.rect, row_color, palette);
                }
            }
            if side_bar.hovered_plus == Some(folder.add_workspace) {
                window.fill(folder.add_workspace, highlight(color, palette.bar_foreground));
            }
            window.round_corners(folder.body, radius, round, &under);
        }
        let round = Corners::away_from(Side::Bottom);
        let under = window.corners(folder.tab, radius, round);
        let tab_row = side_bar.rows.iter().find(|row| row.is_project && row.rect.y == folder.tab.y);
        let hovered = tab_row.is_some_and(|row| row.is_hovered && !row.is_close_hovered);
        let tab_color = if hovered { highlight(color, palette.bar_foreground) } else { color };
        window.fill(folder.tab, tab_color);
        // The one in front, lit like the tab in front across: from the side
        // of what it holds.
        if is_front {
            window.light(folder.tab, Edge::Bottom, palette.active);
        }
        if tab_row.is_some_and(|row| row.is_close_hovered) {
            paint_close_hovered(window, folder.tab, tab_color, palette);
        }
        window.round_corners(folder.tab, radius, round, &under);
        // Under the tab, a thin line, as along the tabs across: on it but
        // for the one in front, and fading after it into the window up to
        // the bar's end.
        let along = folder.tab.strip_on(Edge::Bottom, (border / 2).max(1));
        let line = pixel_canvas::blend(palette.window, palette.bar_foreground, 48);
        if !is_front {
            window.fill(along, line);
        }
        let fade = side_bar.rect.right().saturating_sub(along.right());
        paint_fading(window, Rect { x: along.right(), width: fade, ..along }, line, palette.window);
        // A thin line over the row to add a workspace, apart from them: a
        // step from the folder toward its text, as along the tabs across.
        if folder.add_workspace.height > 0 {
            let line = pixel_canvas::blend(color, palette.bar_foreground, 48);
            window.fill(folder.add_workspace.strip_on(Edge::Top, (border / 2).max(1)), line);
        }
    }
    if side_bar.hovered_plus == Some(side_bar.add_project) {
        let color = highlight(palette.window, palette.bar_foreground);
        paint_hovered(window, side_bar.add_project, (radius, Corners::ALL), color);
    }
    let Some((font, size)) = font else { return };
    let mut canvas = window.canvas();
    let padding = |rect: Rect| (rect.height as f32 * 0.4).round() as i32;
    let indent = |rect: Rect| (rect.height as f32 * 0.6).round() as i32;
    let baseline = |rect: Rect| rect.y as i32 + centred_baseline(font, size, rect.height as i32);
    for row in side_bar.rows {
        let rect = drawn(row);
        let close = close_button(rect, rect.height);
        let x = rect.x as i32 + padding(rect) + if row.is_project { 0 } else { indent(rect) };
        let color = if row.is_front { palette.bar_foreground } else { palette.bar_dim };
        let text = fit_text(font, size, row.label, close.x as i32 - x - padding(rect) / 2);
        canvas.text(font, size, x, baseline(rect), color, &text);
        centred_text(&mut canvas, (font, size), close, palette.bar_dim, "×");
    }
    let adds = side_bar
        .folders
        .iter()
        .map(|(folder, _)| (folder.add_workspace, indent(folder.add_workspace), "+ Add workspace"));
    for (rect, indent, label) in
        adds.chain([(side_bar.add_project, 0, "+ Add project")]).filter(|(rect, ..)| rect.width > 0)
    {
        let x = rect.x as i32 + padding(rect) + indent;
        let text = fit_text(font, size, label, rect.right() as i32 - x - padding(rect));
        canvas.text(font, size, x, baseline(rect), palette.bar_dim, &text);
    }
}

/// The section of new panes: on each tile, the drawing of the kind with a
/// `+` on its top left corner, and the kind under it; under the pointer, all
/// of it lights up.
pub(super) fn paint_kinds_bar(
    window: &mut Pixels,
    kinds_bar: &KindsBar,
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    window.fill(kinds_bar.rect, palette.window);
    let small = font.map(|(font, size)| (font, size * 0.8));
    let label_height = small.map_or(0, |(font, size)| font.line_metrics(size).new_line_size().ceil() as u32);
    // The one under the pointer, on a step lighter than the bar.
    let lit = highlight(palette.window, palette.bar_foreground);
    for (index, KindButton { label: kind, icon, rect: tile }) in kinds_bar.buttons.iter().enumerate() {
        let hovered = Some(index) == kinds_bar.hovered;
        let (color, background) = match hovered {
            true => (palette.accent, lit),
            false => (palette.bar_dim, palette.window),
        };
        window.fill(*tile, background);
        let NewPaneIcon { drawing, plus: (plus_x, plus_y), arm, thickness, room } = new_pane_icon(*tile);
        let corner = (drawing.x as f32, drawing.y as f32);
        paint_panel_icon(&mut window.canvas(), icon, corner, drawing.width as f32, color);
        // The `+` breaks the drawing's lines, with room around it.
        window.fill(room, background);
        let (half, length) = (thickness / 2, 2 * arm);
        let (left, top) = (plus_x.saturating_sub(arm), plus_y.saturating_sub(arm));
        window.fill(Rect { x: left, y: plus_y.saturating_sub(half), width: length, height: thickness }, color);
        window.fill(Rect { x: plus_x.saturating_sub(half), y: top, width: thickness, height: length }, color);
        let Some((font, size)) = small else { continue };
        let label = Rect { y: tile.bottom() - label_height - label_height / 3, height: label_height, ..*tile };
        let text = fit_text(font, size, kind, tile.width as i32 - 4);
        centred_text(&mut window.canvas(), (font, size), label, color, &text);
    }
}

/// The picker of a new pane: a box like a menu's, with what is typed on
/// top, or that typing filters, and the tiles as in the section of new
/// panes.
pub(super) fn paint_kind_picker(
    window: &mut Pixels,
    picker: &KindPickerView,
    font: Option<(&dyn Typeface, f32)>,
    palette: &Palette,
) {
    window.fill(picker.rect, palette.window);
    window.outline(picker.rect, 1, palette.line);
    paint_kinds_bar(window, &picker.tiles, font, palette);
    let Some((font, size)) = font else { return };
    let query = picker.query;
    if picker.typed.is_empty() {
        return centred_text(&mut window.canvas(), (font, size), query, palette.bar_dim, "Type to filter…");
    }
    // What is typed, with a caret after it.
    let caret = (size / 12.0).round().max(1.0) as u32;
    let text = fit_text(font, size, picker.typed, query.width as i32 - 2 * caret as i32);
    let width = Canvas::text_width(font, size, &text) as u32;
    let left = query.x + query.width.saturating_sub(width + 2 * caret) / 2;
    centred_text(&mut window.canvas(), (font, size), Rect { x: left, width, ..query }, palette.bar_foreground, &text);
    let height = (size * 1.1).round() as u32;
    let top = query.y + query.height.saturating_sub(height) / 2;
    window.fill(Rect { x: left + width + caret, y: top, width: caret, height }, palette.bar_foreground);
}

/// The drawing of a kind of panel, in a square of `side` at `corner`.
pub(super) fn paint_panel_icon(canvas: &mut Canvas, icon: &PanelIcon, corner: Point, side: f32, color: u32) {
    let scale = side / panel_icon::SIDE;
    for line in icon {
        let points: Vec<Point> = line.iter().map(|(x, y)| (corner.0 + x * scale, corner.1 + y * scale)).collect();
        canvas.stroke(&points, panel_icon::STROKE * scale, color);
    }
}

/// Telier's icon, the drawings by hand of the desktop's small sizes, each
/// with its side in pixels, the biggest first.
const APP_ICONS: [(&str, u32); 2] = [
    (include_str!("../../../../../assets/io.github.rafa-capilla.telier.32.svg"), 32),
    (include_str!("../../../../../assets/io.github.rafa-capilla.telier.16.svg"), 16),
];

/// The drawings of the buttons of the corner.
pub(super) static SYSTEM: LazyLock<PanelIcon> =
    LazyLock::new(|| corner_drawing(include_str!("../../../../../assets/corner/system.svg")));
pub(super) static SUN: LazyLock<PanelIcon> =
    LazyLock::new(|| corner_drawing(include_str!("../../../../../assets/corner/sun.svg")));
pub(super) static MOON: LazyLock<PanelIcon> =
    LazyLock::new(|| corner_drawing(include_str!("../../../../../assets/corner/moon.svg")));
pub(super) static GEAR: LazyLock<PanelIcon> =
    LazyLock::new(|| corner_drawing(include_str!("../../../../../assets/corner/settings.svg")));

fn corner_drawing(svg: &str) -> PanelIcon {
    panel_icon::read(svg).unwrap_or_default()
}

fn theme_drawing(choice: ThemeChoice) -> &'static PanelIcon {
    match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::Light => &SUN,
        ThemeChoice::Dark => &MOON,
    }
}

/// A cell of the corner: telier's icon, the program's menu, the theme or
/// the settings. The theme: the one in use, `theme`, big on top, and the
/// others small under it, as if round a circle, the next at the right and
/// the one before at the left.
/// What of its container an icon takes, across and down: a half.
const ICON_SHARE: (u32, u32) = (1, 2);

/// The square an icon takes in the middle of `container` (what is seen of
/// its cell, or the end of a pane's bar): [`ICON_SHARE`] of its smaller side.
pub(super) fn icon_square(container: Rect) -> Rect {
    let (part, whole) = ICON_SHARE;
    centred_square(container, container.width.min(container.height) * part / whole)
}

/// The box of a drawing made with the margin of its grid (its lines, with
/// their width, from about 2.2 to 21.8 of [`panel_icon::SIDE`]) whose lines
/// fill `square`.
fn with_margin(square: Rect) -> Rect {
    let side = square.width * 6 / 5;
    let margin = (side - square.width) / 2;
    Rect { x: square.x.saturating_sub(margin), y: square.y.saturating_sub(margin), width: side, height: side }
}

/// A cell of the corner, by what is seen of it, `container`: telier's
/// icon, the program's menu, the theme or the settings, each in its
/// [`icon_square`]. The theme: the one in use, and the others smaller and
/// behind it on its bottom corners, a quarter of each under it, going
/// round clockwise: the next at the left, to come up, and the one before at
/// the right, where the one in use goes down.
pub(super) fn paint_corner_cell(
    window: &mut Pixels,
    (cell, container): (CornerCell, Rect),
    (theme, background): (ThemeChoice, u32),
    palette: &Palette,
) {
    let square = icon_square(container);
    let draw = |canvas: &mut Canvas, drawing: &PanelIcon, square: Rect, color: u32| {
        let frame = with_margin(square);
        paint_panel_icon(canvas, drawing, (frame.x as f32, frame.y as f32), frame.width as f32, color);
    };
    let drawing = match cell {
        CornerCell::AppIcon => return paint_app_icon(window, container, palette),
        CornerCell::Button(CornerButton::ProgramMenu) => return paint_menu_button(window, container, palette),
        CornerCell::Button(CornerButton::Theme) => {
            // All three within the square: the one in use on top, three
            // quarters of it, and the others two fifths of it on its bottom
            // corners, partly under the one in use, whose square in the
            // colour under it hides them.
            let (big, small) = (square.width * 3 / 4, square.width * 2 / 5);
            let main = Rect { x: square.x + (square.width - big) / 2, y: square.y, width: big, height: big };
            let behind = |x: u32| Rect { x, y: square.bottom() - small, width: small, height: small };
            for (choice, x) in [(theme.next(), square.x), (theme.previous(), square.right() - small)] {
                draw(&mut window.canvas(), theme_drawing(choice), behind(x), palette.bar_dim);
            }
            window.fill(main, background);
            draw(&mut window.canvas(), theme_drawing(theme), main, palette.bar_foreground);
            return;
        }
        CornerCell::Button(CornerButton::Settings) => &*GEAR,
    };
    draw(&mut window.canvas(), drawing, square, palette.bar_dim);
}

/// The cells of `grid`, `cell` square from its top left corner, over the
/// whole window: a line along each side of each, the last ones cut by the
/// window's edges. Each line, on the edge between two pixels, half on each,
/// so that both cells keep as much.
pub(super) fn paint_cell_grid(window: &mut Pixels, (grid, cell): (Rect, u32), palette: &Palette) {
    let (width, height) = (window.width as u32, window.height as u32);
    let half = 55;
    for edge in (grid.x..width).step_by(cell.max(1) as usize) {
        for x in [edge.saturating_sub(1), edge] {
            window.tint(Rect { x, y: grid.y, width: 1, height: height - grid.y }, palette.active, half);
        }
    }
    for edge in (grid.y..height).step_by(cell.max(1) as usize) {
        for y in [edge.saturating_sub(1), edge] {
            window.tint(Rect { x: grid.x, y, width: width - grid.x, height: 1 }, palette.active, half);
        }
    }
}

/// Telier's icon in the [`icon_square`] of `container`, in the colour of
/// the bar's text: the biggest drawing by hand that fits, a whole number of
/// times larger so that its pixels stay sharp, in the middle. The drawings
/// have a margin of their own, so they fit [`with_margin`], as the others.
fn paint_app_icon(window: &mut Pixels, container: Rect, palette: &Palette) {
    let square = with_margin(icon_square(container));
    let side = square.width;
    let (svg, size) = APP_ICONS.into_iter().find(|&(_, size)| size <= side).unwrap_or(APP_ICONS[1]);
    let times = (side / size).max(1);
    let tiles = recolored(read_tiles(svg), |_| palette.bar_foreground);
    let offset = (size * times) as f32 / 2.0 - (side / 2) as f32;
    let origin = (offset / times as f32, offset / times as f32);
    let corner = (square.x as i32, square.y as i32);
    window.canvas().mosaic(&tiles, (origin, times as f32), corner, (side as usize, side as usize));
}

/// Three bars, one above the other: the button of a menu.
/// In the [`icon_square`] of `container`: as wide as it, the bars three
/// eighths of it apart.
pub(super) fn paint_menu_button(window: &mut Pixels, container: Rect, palette: &Palette) {
    let square = icon_square(container);
    let thickness = (square.height / 9).max(1);
    let width = square.width.max(3);
    let gap = (square.height * 3 / 8).max(2);
    let (left, middle) = (square.x + (square.width - width) / 2, square.y + square.height / 2 - thickness / 2);
    for top in [middle - gap, middle, middle + gap] {
        window.fill(Rect { x: left, y: top, width, height: thickness }, palette.bar_dim);
    }
}

/// Paints the window's buttons: −, □ (two squares when maximized) and ×.
pub(super) fn paint_window_buttons(window: &mut Pixels, buttons: &WindowButtons, palette: &Palette) {
    let lit = highlight(palette.window, palette.bar_foreground);
    for (index, rect) in buttons.rects.iter().enumerate() {
        let hovered = buttons.hovered == Some(index);
        if hovered {
            window.fill(*rect, if index == 2 { palette.error } else { lit });
        }
        let color = if hovered { palette.bar_foreground } else { palette.bar_dim };
        // In the square of an icon, like those of the corner at the left, two
        // thirds of it: a square or a cross out to its corners looks bigger
        // than a drawing with room at its corners.
        let icon = icon_square(*rect);
        let square = centred_square(icon, icon.width * 2 / 3);
        let (side, thickness) = (square.width, (square.width / 12).max(1));
        let (x, y) = (square.x, square.y);
        match index {
            0 => window.fill(Rect { x, y: y + side / 2, width: side, height: thickness }, color),
            1 if buttons.maximized => {
                let small = side * 3 / 4;
                window.square((x + side - small, y), small, thickness, color);
                let behind = if hovered { lit } else { palette.window };
                window.fill(Rect { x, y: y + side - small, width: small, height: small }, behind);
                window.square((x, y + side - small), small, thickness, color);
            }
            1 => window.square((x, y), side, thickness, color),
            _ => window.cross((x, y), side, thickness, color),
        }
    }
}

pub(super) fn paint_menu(window: &mut Pixels, menu: &MenuView, font: Option<(&dyn Typeface, f32)>, palette: &Palette) {
    window.fill(menu.rect, palette.bar);
    window.outline(menu.rect, 1, palette.line);
    let Some((font, size)) = font else { return };
    let small = size * 0.8;
    for (index, row) in menu.rows.iter().enumerate() {
        let rect = row.rect;
        if Some(index) == menu.selected {
            window.fill(rect, palette.selected);
        }
        let row_height = rect.height as i32;
        let padding = (row_height as f32 * 0.4).round() as i32;
        let mut text_end = rect.right() as i32 - padding;
        let mut canvas = window.canvas();
        if row.is_current {
            let dot = (row_height / 5).max(3);
            canvas.rect(text_end - dot, rect.y as i32 + (row_height - dot) / 2, dot, dot, palette.accent);
            text_end -= dot + padding;
        }
        if !row.tag.is_empty() {
            let tag_width = Canvas::text_width(font, small, row.tag);
            let tag_baseline = rect.y as i32 + centred_baseline(font, small, rect.height as i32);
            canvas.text(font, small, text_end - tag_width, tag_baseline, palette.bar_dim, row.tag);
            text_end -= tag_width + padding;
        }
        let (text, color, text_size) = match row.is_heading {
            true => (row.label.to_uppercase(), palette.bar_dim, small),
            false => (row.label.to_string(), palette.bar_foreground, size),
        };
        let text = fit_text(font, text_size, &text, text_end - rect.x as i32 - padding);
        let text_baseline = rect.y as i32 + centred_baseline(font, text_size, rect.height as i32);
        canvas.text(font, text_size, rect.x as i32 + padding, text_baseline, color, &text);
    }
}
