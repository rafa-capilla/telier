//! Where the parts of the window go around the panes: the bars of tabs or
//! the side bar and the section of new panes, at any side; the rows of the
//! side bar, where a dragged tab goes, the borders that resize the window,
//! the tabs, the window's buttons, the buttons of a pane's bar, the menus
//! and the list of new panes of an empty workspace. Pure geometry, tested
//! on its own.

use workbench::geometry::{Edge, Rect};

/// A side or a corner of the window, to resize it from when telier draws
/// its own frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowBorder {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// The border of a window of `size` under `(x, y)`: within `margin` of a
/// side, and a corner when also within `corner` of the side next to it.
pub fn border_at((width, height): (u32, u32), x: f64, y: f64, margin: f64, corner: f64) -> Option<WindowBorder> {
    let (width, height) = (width as f64, height as f64);
    if x < 0.0 || y < 0.0 || x >= width || y >= height {
        return None;
    }
    let (mut west, mut east) = (x < margin, x >= width - margin);
    let (mut north, mut south) = (y < margin, y >= height - margin);
    if west || east {
        north |= y < corner;
        south |= y >= height - corner;
    }
    if north || south {
        west |= x < corner;
        east |= x >= width - corner;
    }
    Some(match (north, south, west, east) {
        (true, _, true, _) => WindowBorder::NorthWest,
        (true, _, _, true) => WindowBorder::NorthEast,
        (_, true, true, _) => WindowBorder::SouthWest,
        (_, true, _, true) => WindowBorder::SouthEast,
        (true, ..) => WindowBorder::North,
        (_, true, ..) => WindowBorder::South,
        (_, _, true, _) => WindowBorder::West,
        (_, _, _, true) => WindowBorder::East,
        _ => return None,
    })
}

/// A side of the window, where a section of it goes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPlace {
    #[default]
    Top,
    Bottom,
    /// `side`: the side bar of tabs, when it could only be at the left.
    #[serde(alias = "side")]
    Left,
    Right,
}

impl BarPlace {
    pub fn label(self) -> &'static str {
        match self {
            BarPlace::Top => "Top",
            BarPlace::Bottom => "Bottom",
            BarPlace::Left => "Left",
            BarPlace::Right => "Right",
        }
    }

    /// Whether a section here runs down the window.
    pub fn is_upright(self) -> bool {
        matches!(self, BarPlace::Left | BarPlace::Right)
    }
}

/// How the tabs are shown around the panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bars {
    /// The bar of projects and, if `with_workspaces`, the bar of
    /// workspaces nearer the panes: on top, where the bar of projects is
    /// the title bar, or at the bottom.
    Across { at_the_bottom: bool, with_workspaces: bool },
    /// Under the title bar, a side bar `width` wide at the left or the
    /// right, with a strip `divider` wide on its side of the panes to
    /// resize it.
    Side { at_the_right: bool, width: u32, divider: u32 },
}

/// Where the parts of the window around the panes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowParts {
    /// The bar on top: the title, the program's menu and the window's
    /// buttons, and with the tabs on top the projects' tabs.
    pub top_bar: Rect,
    /// The corner at the left of the bar on top, for its cells
    /// ([`corner_cells`]): in two rows of two, its second one in the bar of
    /// the workspaces, when it is under the projects'; or in a row.
    pub corner: Rect,
    /// The bar of projects: the top one with the tabs on top.
    pub project_bar: Option<Rect>,
    /// The bar of workspaces, next to the projects' and nearer the panes.
    pub workspace_bar: Option<Rect>,
    /// The side bar, and the strip that resizes it.
    pub side_bar: Option<(Rect, Rect)>,
    /// The section of new panes, one button for each kind.
    pub kinds_bar: Option<Rect>,
    /// Where the panes go.
    pub pane_area: Rect,
}

/// Takes a strip `thickness` thick (or what there is) from the side
/// `place` of `rest`, which keeps the remainder.
fn take(rest: &mut Rect, place: BarPlace, thickness: u32) -> Rect {
    match place {
        BarPlace::Top | BarPlace::Bottom => {
            let height = thickness.min(rest.height);
            let y = match place {
                BarPlace::Top => rest.y,
                _ => rest.bottom() - height,
            };
            rest.height -= height;
            if place == BarPlace::Top {
                rest.y += height;
            }
            Rect { y, height, ..*rest }
        }
        BarPlace::Left | BarPlace::Right => {
            let width = thickness.min(rest.width);
            let x = match place {
                BarPlace::Left => rest.x,
                _ => rest.right() - width,
            };
            rest.width -= width;
            if place == BarPlace::Left {
                rest.x += width;
            }
            Rect { x, width, ..*rest }
        }
    }
}

/// The parts of a window of `size`, on a grid of cells `cell` square, the
/// window's `padding` in: the bar on top, a cell high, with the corner of
/// `corner_cells` cells at its left, then the tabs as `bars` say and the
/// section of new panes, if shown, at its side and `thickness` thick, and
/// the panes in what is left. Each thing takes in its padding from its
/// cells when it is painted. The sections that run down the window go
/// first, so that they reach the bar on top, or the corner when it takes
/// two rows; between two alike, the tabs go first, farther from the panes.
pub fn window_parts(
    (width, height): (u32, u32),
    cell: u32,
    padding: u32,
    bars: Bars,
    kinds: Option<(BarPlace, u32)>,
    corner_cells: u32,
) -> WindowParts {
    let mut rest = Rect { x: 0, y: 0, width, height }.inset(padding);
    let top_bar = take(&mut rest, BarPlace::Top, cell);
    let in_two_rows = bars == Bars::Across { at_the_bottom: false, with_workspaces: true };
    let corner = match in_two_rows {
        true => Rect { width: corner_cells.div_ceil(2) * cell, height: 2 * cell, ..top_bar },
        false => Rect { width: corner_cells * cell, ..top_bar },
    };
    let mut parts = WindowParts { top_bar, corner, ..WindowParts::default() };
    let tabs_upright = matches!(bars, Bars::Side { .. });
    let kinds_upright = kinds.is_some_and(|(place, _)| place.is_upright());
    if kinds_upright && !tabs_upright {
        parts.kinds_bar = kinds.map(|(place, thickness)| {
            let column = take(&mut rest, place, thickness);
            // Under the corner, where it reaches over the column.
            let below = match place == BarPlace::Left && in_two_rows {
                true => corner.bottom() - column.y,
                false => 0,
            };
            Rect { y: column.y + below, height: column.height.saturating_sub(below), ..column }
        });
    }
    match bars {
        Bars::Across { at_the_bottom: false, with_workspaces } => {
            parts.project_bar = Some(top_bar);
            parts.workspace_bar = with_workspaces.then(|| take(&mut rest, BarPlace::Top, cell));
        }
        Bars::Across { at_the_bottom: true, with_workspaces } => {
            parts.project_bar = Some(take(&mut rest, BarPlace::Bottom, cell));
            parts.workspace_bar = with_workspaces.then(|| take(&mut rest, BarPlace::Bottom, cell));
        }
        Bars::Side { at_the_right, width, divider } => {
            let place = if at_the_right { BarPlace::Right } else { BarPlace::Left };
            let side = take(&mut rest, place, width);
            parts.side_bar = Some((side, take(&mut rest, place, divider)));
        }
    }
    if parts.kinds_bar.is_none() {
        parts.kinds_bar = kinds.map(|(place, thickness)| take(&mut rest, place, thickness));
    }
    parts.pane_area = rest;
    parts
}

/// The side of the bar across `bar` that the panes in `pane_area` are on:
/// the bottom one if it is above them, or the top one.
pub fn panes_side(bar: Rect, pane_area: Rect) -> Edge {
    match bar.bottom() <= pane_area.y {
        true => Edge::Bottom,
        false => Edge::Top,
    }
}

/// The cells of `corner`, `count` of them, each a `cell` square: in rows
/// as wide as it.
pub fn corner_cells(corner: Rect, count: usize, cell: u32) -> Vec<Rect> {
    let columns = (corner.width / cell.max(1)).max(1) as usize;
    (0..count)
        .map(|index| Rect {
            x: corner.x + (index % columns) as u32 * cell,
            y: corner.y + (index / columns) as u32 * cell,
            width: cell,
            height: cell,
        })
        .collect()
}

/// The buttons of the section of new panes `rect`, `count` of them, each
/// a tile `tile` big (width, height): one under the other if `upright`, or
/// side by side. Those that do not fit are left out.
pub fn kind_buttons(rect: Rect, count: usize, upright: bool, (width, height): (u32, u32)) -> Vec<Rect> {
    let tile = |index: u32| match upright {
        true => Rect { y: rect.y + index * height, height, ..rect },
        false => Rect { x: rect.x + index * width, width, ..rect },
    };
    (0..count as u32)
        .map(tile)
        .take_while(|tile| tile.bottom() <= rect.bottom() && tile.right() <= rect.right())
        .collect()
}

/// A square of `side` in the middle of `rect`.
pub fn centred_square(rect: Rect, side: u32) -> Rect {
    Rect { x: rect.x + (rect.width - side) / 2, y: rect.y + (rect.height - side) / 2, width: side, height: side }
}

/// The arrow in `hole` from its side `edge`, pointing in: a square as tall
/// as a bar, or less in a small hole, a little in from that side.
pub fn hole_arrow(hole: Rect, edge: Edge, bar_height: u32) -> Rect {
    let side = bar_height.min(hole.width / 4).min(hole.height / 4);
    let margin = bar_height / 3;
    let (middle_x, middle_y) = (hole.x + (hole.width - side) / 2, hole.y + (hole.height - side) / 2);
    let (x, y) = match edge {
        Edge::Top => (middle_x, hole.y + margin),
        Edge::Bottom => (middle_x, hole.bottom().saturating_sub(margin + side)),
        Edge::Left => (hole.x + margin, middle_y),
        Edge::Right => (hole.right().saturating_sub(margin + side), middle_y),
    };
    Rect { x, y, width: side, height: side }
}

/// The `+` in the middle of a hole: a square as tall as a bar, or less in a
/// small hole.
pub fn hole_plus(hole: Rect, bar_height: u32) -> Rect {
    let side = bar_height.min(hole.width / 2).min(hole.height / 2);
    Rect { x: hole.x + (hole.width - side) / 2, y: hole.y + (hole.height - side) / 2, width: side, height: side }
}

/// The parts of the icon of a new pane, in its tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewPaneIcon {
    /// The square of the drawing.
    pub drawing: Rect,
    /// The middle of the `+`, on the drawing's top left corner, half the
    /// length of its arms, and their thickness.
    pub plus: (u32, u32),
    pub arm: u32,
    pub thickness: u32,
    /// The square without drawing around the `+`.
    pub room: Rect,
}

pub fn new_pane_icon(tile: Rect) -> NewPaneIcon {
    // The parts, in a tile of 58: the drawing in the middle across, and the
    // `+` on its top left corner.
    let unit = tile.width.min(tile.height) as f32 / 58.0;
    let scaled = |length: f32| (length * unit).round() as u32;
    let left = tile.x + (tile.width - tile.width.min(tile.height)) / 2;
    let (arm, thickness) = (scaled(5.0).max(1), scaled(1.7).max(1));
    let plus = (left + scaled(17.0), tile.y + scaled(12.0));
    let reach = scaled(6.5);
    let (room_x, room_y) = (plus.0.saturating_sub(reach).max(left), plus.1.saturating_sub(reach).max(tile.y));
    let room = Rect { x: room_x, y: room_y, width: plus.0 + reach - room_x, height: plus.1 + reach - room_y };
    let drawing = Rect { x: left + scaled(16.0), y: tile.y + scaled(8.0), width: scaled(26.0), height: scaled(26.0) };
    NewPaneIcon { drawing, plus, arm, thickness, room }
}

/// A tab, or a row of the side bar: the project of group `group` when
/// `workspace` is `None`, or its workspace `workspace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabPlace {
    pub group: usize,
    pub workspace: Option<usize>,
    pub rect: Rect,
}

/// A project at the side, as a folder: its tab, narrower, on a body as
/// wide as the bar with the rows of its workspaces and, last, the row to
/// add one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideFolder {
    pub group: usize,
    pub tab: Rect,
    pub body: Rect,
    pub add_workspace: Rect,
}

/// The side bar `rect`, with rows `row_height` high: for each project, by
/// how many workspaces it has, a folder ([`SideFolder`]), four times
/// `padding` apart. Its tab is seven tenths of the bar wide, and drawn
/// `padding` short of its workspaces, an empty gap between them. After them, the row to
/// add a project. The tabs and the rows of the workspaces come as places of
/// tabs; what does not fit is left out.
pub fn side_folders(
    rect: Rect,
    projects: &[usize],
    row_height: u32,
    padding: u32,
) -> (Vec<TabPlace>, Vec<SideFolder>, Rect) {
    let (mut places, mut folders) = (Vec::new(), Vec::new());
    let mut top = rect.y;
    let next_row = |top: &mut u32| {
        let row = (*top + row_height <= rect.bottom()).then_some(Rect { y: *top, height: row_height, ..rect });
        *top += row_height;
        row
    };
    for (group, &count) in projects.iter().enumerate() {
        let Some(row) = next_row(&mut top) else { break };
        let tab = Rect { width: rect.width * 7 / 10, ..row };
        places.push(TabPlace { group, workspace: None, rect: tab });
        let rows: Vec<Rect> = (0..=count).map_while(|_| next_row(&mut top)).collect();
        for (workspace, &rect) in rows.iter().take(count).enumerate() {
            places.push(TabPlace { group, workspace: Some(workspace), rect });
        }
        let add_workspace = rows.get(count).copied().unwrap_or_default();
        let bottom = rows.last().map_or(tab.bottom(), |row| row.bottom());
        let drawn = Rect { height: tab.height.saturating_sub(padding), ..tab };
        let body = Rect { y: tab.bottom(), height: bottom - tab.bottom(), ..rect };
        folders.push(SideFolder { group, tab: drawn, body, add_workspace });
        top += 4 * padding;
    }
    (places, folders, next_row(&mut top).unwrap_or_default())
}

/// Where a tab dragged with the pointer at `(x, y)` goes, among `slots`
/// (each a place and where it is shown): the one under the pointer along
/// the bar, across it with `across` and along it otherwise.
pub fn slot_at(slots: &[(usize, Rect)], x: f64, y: f64, across: bool) -> Option<usize> {
    slots
        .iter()
        .find(|(_, rect)| match across {
            true => y >= rect.y as f64 && y < rect.bottom() as f64,
            false => x >= rect.x as f64 && x < rect.right() as f64,
        })
        .map(|(slot, _)| *slot)
}

/// The close button at the right end of a pane's bar `bar_height` high.
pub fn close_button(pane: Rect, bar_height: u32) -> Rect {
    let width = bar_height.min(pane.width);
    Rect { x: pane.right() - width, y: pane.y, width, height: bar_height.min(pane.height) }
}

/// A button of a pane's bar: its menu (≡) at the left, close (×) at the
/// right, and before the pane's name the controls of what the pane shows,
/// by their index from the name leftwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarButton {
    Menu,
    Close,
    /// The pushpin of a pane of the tiling, which pins it at its size.
    Pin,
    Control(usize),
}

/// Button `button` of a pane's bar `bar_height` high: the menu at the
/// left end, before the title, close at the right end, and each control a
/// square before it.
pub fn bar_button(pane: Rect, bar_height: u32, button: BarButton) -> Rect {
    let close = close_button(pane, bar_height);
    match button {
        BarButton::Close => close,
        BarButton::Menu => Rect { x: pane.x, ..close },
        BarButton::Pin => Rect { x: close.x.saturating_sub(close.width), ..close },
        BarButton::Control(index) => control_button(pane, bar_height, close.x, index),
    }
}

/// The control at `index` of a pane's bar `bar_height` high, from `right`
/// leftwards: where the pane's name ends on the left, so that close and
/// the name go together.
pub fn control_button(pane: Rect, bar_height: u32, right: u32, index: usize) -> Rect {
    let close = close_button(pane, bar_height);
    let shift = close.width * (index as u32 + 1);
    Rect { x: right.saturating_sub(shift).max(pane.x), ..close }
}

/// Where the tabs go in a bar `rect`, as [`pixel_canvas::tab_layout`] lays
/// them out, in the window's rectangles.
pub fn tab_layout(
    rect: Rect,
    title_width: u32,
    count: usize,
    maximum_tab_width: u32,
    spacing: u32,
) -> (Vec<Rect>, Rect) {
    let area = (rect.x as i32, rect.y as i32, rect.width as i32, rect.height as i32);
    let (tabs, plus) =
        pixel_canvas::tab_layout(area, title_width as i32, count, maximum_tab_width as i32, spacing as i32);
    let rect_of = |(x, y, width, height): pixel_canvas::Area| Rect {
        x: x.max(0) as u32,
        y: y.max(0) as u32,
        width: width.max(0) as u32,
        height: height.max(0) as u32,
    };
    (tabs.into_iter().map(rect_of).collect(), rect_of(plus))
}

/// `rect` with each of its sides that is less than `reach` from the edge of
/// a window of `size` taken to that edge: so that what is in a corner of
/// the window is hit up to its last pixel.
pub fn reaching_the_edge(rect: Rect, (width, height): (u32, u32), reach: u32) -> Rect {
    let left = if rect.x < reach { 0 } else { rect.x };
    let top = if rect.y < reach { 0 } else { rect.y };
    let right = if rect.right() + reach > width { width } else { rect.right() };
    let bottom = if rect.bottom() + reach > height { height } else { rect.bottom() };
    Rect { x: left, y: top, width: right - left, height: bottom - top }
}

/// The buttons of the window when telier draws its own frame: minimize,
/// maximize and close, a cell each at the right end of the bar on top
/// `top_bar`, a corner like the one at its left (or a third of the bar
/// each, if it is narrower).
pub fn window_buttons(top_bar: Rect, cell: u32) -> [Rect; 3] {
    let cell = cell.min(top_bar.width / 3);
    let corner = Rect { x: top_bar.right() - 3 * cell, width: 3 * cell, ..top_bar };
    let cells = corner_cells(corner, 3, cell);
    [cells[0], cells[1], cells[2]]
}

/// Where a menu of `rows` rows `row_height` high and `width` wide goes,
/// under `anchor` and inside a window of `window_size`: its box and each
/// row.
pub fn menu_layout(
    anchor: Rect,
    rows: usize,
    row_height: u32,
    width: u32,
    (window_width, window_height): (u32, u32),
) -> (Rect, Vec<Rect>) {
    let padding = row_height / 4;
    let width = width.min(window_width);
    let x = anchor.x.min(window_width - width);
    let y = anchor.bottom().min(window_height);
    let height = (rows as u32 * row_height + 2 * padding).min(window_height - y);
    menu_box(Rect { x, y, width, height }, rows, row_height)
}

/// Where a list like a menu, of `rows` rows `row_height` high and `width`
/// wide, goes in the middle of `area`: its box and each row.
pub fn centred_list_layout(area: Rect, rows: usize, row_height: u32, width: u32) -> (Rect, Vec<Rect>) {
    let width = width.min(area.width);
    let height = (rows as u32 * row_height + 2 * (row_height / 4)).min(area.height);
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - height) / 2;
    menu_box(Rect { x, y, width, height }, rows, row_height)
}

/// The rows of a menu in `rect`, inside its padding: those that fit.
fn menu_box(rect: Rect, rows: usize, row_height: u32) -> (Rect, Vec<Rect>) {
    let padding = row_height / 4;
    let rows = (0..rows as u32)
        .map(|index| Rect {
            x: rect.x + padding,
            y: rect.y + padding + index * row_height,
            width: rect.width.saturating_sub(2 * padding),
            height: row_height,
        })
        .take_while(|row| row.bottom() <= rect.bottom())
        .collect();
    (rect, rows)
}

#[cfg(test)]
mod tests;
