//! Where the window's own parts are, as last laid out (the panes and their
//! bars, the dividers, the tabs, the `+`, the buttons of new panes, the
//! list of new panes of an empty workspace, the cells of the corner and the
//! window's buttons), and what of them is under a point. Pure: it is laid
//! out from the workbench and the window's state, and knows no window.

use crate::window_layout::{self, BarButton, BarPlace, Bars, SideFolder, TabPlace, WindowParts};
use crate::window_state::WindowState;
use std::collections::BTreeMap;
use workbench::geometry::{Edge, Rect};
use workbench::open::{PaneKey, Workbench};
use workbench::tiling::{Bounds, Divider, LayoutArea, Tiling};

/// The fewest logical pixels of a pane not pinned, along each axis, when
/// the pinned ones leave too little, and of a pane beside a divider
/// dragged.
const MINIMUM_PANE: f64 = 40.0;

/// How near, in logical pixels, a divider let go joins the line that goes
/// on from it.
const DIVIDER_SNAP: f64 = 8.0;

pub use dropping::PaneDrop;
pub use navigating::Stop;

/// A button of the corner at the left of the bar on top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CornerButton {
    /// The program's menu (≡).
    ProgramMenu,
    /// The theme: the desktop's, the light one or the dark one, round.
    Theme,
    Settings,
}

/// What goes in a cell of the corner at the left of the bar on top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CornerCell {
    /// Telier's icon.
    AppIcon,
    Button(CornerButton),
}

/// The cells of the corner, in order: wherever the tabs are, telier's
/// icon and the program's menu, and under them, or after them, the theme
/// and the settings.
pub const CORNER: [CornerCell; 4] = [
    CornerCell::AppIcon,
    CornerCell::Button(CornerButton::ProgramMenu),
    CornerCell::Button(CornerButton::Theme),
    CornerCell::Button(CornerButton::Settings),
];

/// Which tabs: the projects, or the workspaces of a group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabLevel {
    Project,
    Workspace(usize),
}

/// What is under the pointer on the bars around the panes, or on the list
/// of new panes of an empty workspace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChromeHit {
    Tab(TabLevel, usize),
    Close(TabLevel, usize),
    Plus(TabLevel),
    /// A button of the corner at the left of the bar on top.
    CornerButton(CornerButton),
    /// A button of the window (minimize, maximize, close), with telier's
    /// own frame.
    WindowButton(usize),
    /// A new pane of the kind at this index of [`WindowChrome::kinds`].
    NewPane(usize),
    /// A hole of the tiling in front, by its index in [`WindowChrome::holes`].
    Hole(usize),
    /// The arrow in a hole from a side whose panes can take it.
    HoleSide(usize, Edge),
}

/// The list of new panes in the middle of an empty workspace: its box, its
/// heading and a row for each kind.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct NewPaneList {
    pub rect: Rect,
    pub heading: Rect,
    pub rows: Vec<Rect>,
}

/// A pane shown, its slot and the height of its bar (none for the
/// workshop, which takes its whole slot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShownPane {
    pub key: PaneKey,
    pub rect: Rect,
    pub bar_height: u32,
    pub floating: bool,
    /// Whether its bar has the menu (≡): a dialog's has not.
    pub has_menu: bool,
    /// Alone in a separate window, whose title bar its bar is.
    pub separate: bool,
    /// The controls on its bar, for what it shows.
    pub controls: usize,
    /// Where they end on the right: where its pushpin, or else its name,
    /// starts.
    pub controls_right: u32,
    /// Its pushpin, if it can be pinned (a pane of the tiling).
    pub pin: Option<Rect>,
}

impl ShownPane {
    pub fn content_top(&self) -> f64 {
        (self.rect.y + self.bar_height) as f64
    }

    /// The bar's button under `(x, y)`.
    pub fn bar_button_at(&self, x: f64, y: f64) -> Option<BarButton> {
        if self.bar_height == 0 {
            return None;
        }
        let controls = (0..self.controls).map(BarButton::Control);
        let pin = self.pin.map(|_| BarButton::Pin);
        [BarButton::Close, BarButton::Menu]
            .into_iter()
            .chain(pin)
            .chain(controls)
            .filter(|&button| self.has_menu || button != BarButton::Menu)
            .find(|&button| self.bar_button(button).contains(x, y))
    }

    pub fn bar_button(&self, button: BarButton) -> Rect {
        match button {
            BarButton::Control(index) => {
                window_layout::control_button(self.rect, self.bar_height, self.controls_right, index)
            }
            BarButton::Pin => self.pin.unwrap_or_default(),
            _ => window_layout::bar_button(self.rect, self.bar_height, button),
        }
    }
}

/// The cell, in logical pixels: the measure of what is around the panes,
/// which take whole cells of a grid all over the window. A bar of tabs is
/// a cell high, the icon and each button of the corner a cell square, a
/// tile of new panes two cells square.
const CELL: f64 = 36.0;
/// The padding, in logical pixels: what everything takes in at each side,
/// from its cells or its area, the window too around the grid. Between two
/// things there is the padding of each; a divider between two panes is
/// as wide.
const PADDING: f64 = CELL / 12.0;

/// The side of a cell, at `scale`.
pub fn cell(scale: f64) -> u32 {
    (CELL * scale).round() as u32
}

/// The padding, at `scale`: rounded once, at least a pixel, the same
/// everywhere.
pub fn padding(scale: f64) -> u32 {
    ((PADDING * scale).round() as u32).max(1)
}

/// What is seen of a cell, its padding taken in: the height of a tab and of
/// a pane's bar, at `scale`.
pub fn bar_height(scale: f64) -> u32 {
    cell(scale) - 2 * padding(scale)
}

/// The height of a row of a menu, at `scale`.
pub fn menu_row_height(scale: f64) -> u32 {
    (28.0 * scale).round() as u32
}

/// The size of the letters of the bars, at `scale`.
pub fn font_size(scale: f64) -> f32 {
    (15.5 * scale) as f32
}

pub struct WindowChrome {
    pub size: (u32, u32),
    pub scale: f64,
    /// Whether telier draws the window's frame: then the bar of projects
    /// is the title bar.
    pub own_frame: bool,
    pub parts: WindowParts,
    /// The tiling's, then the floating ones from the bottom up.
    pub panes: Vec<ShownPane>,
    /// The first pane the pointer reaches: past the tiling's, under a modal
    /// one.
    pub first_reachable: usize,
    /// The window's dialog, while it is open: the pointer reaches nothing
    /// else.
    pub dialog: Option<Rect>,
    pub dividers: Vec<Divider>,
    /// The tiling of the workspace in front, as laid out, and its holes.
    pub tiling: Tiling<PaneKey>,
    pub holes: Vec<(Bounds, Rect)>,
    /// In each hole, by its index, an arrow from each side whose panes can
    /// take it.
    pub hole_arrows: Vec<(usize, Edge, Rect)>,
    /// The tabs of the projects and of the workspaces shown, or the rows
    /// of the side bar.
    pub tabs: Vec<TabPlace>,
    /// The `+` of the projects, and of the workspaces of each group shown.
    pub pluses: Vec<(TabLevel, Rect)>,
    /// The projects as folders, with the tabs at the side.
    pub side_folders: Vec<SideFolder>,
    /// The room of the tabs of each bar across: within the margin at its
    /// ends and, on the bar on top, before the window's buttons.
    pub tab_rooms: Vec<(TabLevel, Rect)>,
    /// The cells of the corner at the left of the bar on top.
    pub corner: Vec<(CornerCell, Rect)>,
    /// Minimize, maximize and close, with the own frame.
    pub window_buttons: [Rect; 3],
    /// The kinds of pane offered to open, in order.
    pub kinds: Vec<String>,
    /// The buttons of the section of new panes, one for each kind that fits.
    pub kind_buttons: Vec<Rect>,
    /// With the workspace in front empty, the list of new panes in it.
    pub new_pane_list: Option<NewPaneList>,
    /// How many controls the bar of each pane has, for what it shows; none
    /// if it is not here.
    pub controls: BTreeMap<PaneKey, usize>,
}

impl WindowChrome {
    pub fn new(own_frame: bool, kinds: Vec<String>) -> WindowChrome {
        WindowChrome {
            size: (0, 0),
            scale: 1.0,
            own_frame,
            parts: WindowParts::default(),
            panes: Vec::new(),
            first_reachable: 0,
            dialog: None,
            dividers: Vec::new(),
            tiling: Tiling::default(),
            holes: Vec::new(),
            hole_arrows: Vec::new(),
            tabs: Vec::new(),
            pluses: Vec::new(),
            tab_rooms: Vec::new(),
            side_folders: Vec::new(),
            corner: Vec::new(),
            window_buttons: [Rect::default(); 3],
            kinds,
            kind_buttons: Vec::new(),
            new_pane_list: None,
            controls: BTreeMap::new(),
        }
    }

    /// The parts of a separate window of `size` pixels at `scale`: only
    /// its pane, and its sides with telier's own frame.
    pub fn of_separate(pane: ShownPane, size: (u32, u32), scale: f64, own_frame: bool) -> WindowChrome {
        let mut chrome = WindowChrome::new(own_frame, Vec::new());
        chrome.size = size;
        chrome.scale = scale;
        chrome.parts.pane_area = pane.rect;
        chrome.panes = vec![pane];
        chrome
    }

    /// What everything takes in at each side.
    pub fn padding(&self) -> u32 {
        padding(self.scale)
    }

    /// The width of a divider between two panes: the padding of each.
    pub fn divider_width(&self) -> u32 {
        2 * self.padding()
    }

    /// Where the panes of the tiling go: their area, the dividers, and the
    /// fewest pixels of a pane not pinned when pinned ones leave too little.
    pub fn layout_area(&self) -> LayoutArea {
        LayoutArea {
            area: self.parts.pane_area,
            divider: self.divider_width(),
            minimum: (MINIMUM_PANE * self.scale).round() as u32,
            snap: (DIVIDER_SNAP * self.scale).round() as u32,
        }
    }

    /// What something on the cells `rect` shows: its padding in.
    pub fn inside_cells(&self, rect: Rect) -> Rect {
        rect.inset(self.padding())
    }

    /// Where the window's button on the cell `rect` is hit: up to the
    /// window's edges it is next to, the window's padding and its own.
    pub fn window_button_reach(&self, rect: Rect) -> Rect {
        window_layout::reaching_the_edge(rect, self.size, self.padding() + 1)
    }

    /// The grid of cells: the window, its padding in.
    pub fn grid(&self) -> Rect {
        let (width, height) = self.size;
        Rect { x: 0, y: 0, width, height }.inset(self.padding())
    }

    /// Where `button` of the corner is.
    pub fn corner_button(&self, button: CornerButton) -> Rect {
        let cell = self.corner.iter().find(|(cell, _)| *cell == CornerCell::Button(button));
        cell.map(|&(_, rect)| rect).unwrap_or_default()
    }

    /// The cell: the height of the bars of tabs and the side of the cells
    /// of the corner.
    pub fn cell(&self) -> u32 {
        cell(self.scale)
    }

    /// What is seen of a cell: the height of a tab, of a row of the side
    /// bar and of a pane's bar.
    pub fn bar_height(&self) -> u32 {
        bar_height(self.scale)
    }

    pub fn font_size(&self) -> f32 {
        font_size(self.scale)
    }

    /// The width of the side bar: as dragged, within reason.
    pub fn side_bar_width(&self, side: u32) -> u32 {
        let width = (side as f64 * self.scale).round() as u32;
        // `min` last: a window still too small for it gets half its width.
        width.max(4 * self.cell()).min(self.size.0 / 2)
    }

    /// The size of a tile of the section of new panes (its icon, and its
    /// kind under it): two cells square, as wide as the icon and the menu at
    /// the left of the bar on top, so that a column of them lines up with
    /// them.
    pub fn kind_tile(&self) -> (u32, u32) {
        let side = 2 * self.cell();
        (side, side)
    }

    /// Lays out the bars, the tabs and what is shown: the workshop, or the
    /// workspace in front.
    pub fn lay_out(&mut self, workbench: &Workbench, state: &WindowState) {
        let groups = workbench.groups();
        // With the workshop or no tab, only the bar on top: the projects
        // are in it, if any.
        let shows_workspaces = workbench.workshop().is_none() && workbench.front_group().is_some();
        let bars = match (state.tabs, groups.is_empty()) {
            (_, true) => Bars::Across { at_the_bottom: false, with_workspaces: false },
            (BarPlace::Top | BarPlace::Bottom, false) => {
                Bars::Across { at_the_bottom: state.tabs == BarPlace::Bottom, with_workspaces: shows_workspaces }
            }
            (BarPlace::Left | BarPlace::Right, false) => Bars::Side {
                at_the_right: state.tabs == BarPlace::Right,
                width: self.side_bar_width(state.side),
                divider: self.divider_width(),
            },
        };
        let tile = self.kind_tile();
        let thickness = if state.kinds.is_upright() { tile.0 } else { tile.1 };
        let kinds = (shows_workspaces && !self.kinds.is_empty()).then_some((state.kinds, thickness));
        let corner_cells = CORNER.len() as u32;
        self.parts = window_layout::window_parts(self.size, self.cell(), self.padding(), bars, kinds, corner_cells);
        let cells = window_layout::corner_cells(self.parts.corner, CORNER.len(), self.cell());
        self.corner = CORNER.into_iter().zip(cells).collect();
        // The panes take in their padding, like everything: as much room
        // around them as between them.
        self.parts.pane_area = self.inside_cells(self.parts.pane_area);
        self.kind_buttons = self.parts.kinds_bar.map_or_else(Vec::new, |bar| {
            window_layout::kind_buttons(bar, self.kinds.len(), state.kinds.is_upright(), tile)
        });
        self.lay_out_panes(workbench);
        self.lay_out_new_pane_list(workbench);
        self.lay_out_tabs(workbench);
    }

    /// The list of new panes, in the middle of the workspace in front when
    /// it is empty.
    fn lay_out_new_pane_list(&mut self, workbench: &Workbench) {
        let is_empty = workbench.front_workspace().is_none_or(|workspace| workspace.is_empty());
        let shows_it = workbench.workshop().is_none() && workbench.front_group().is_some() && is_empty;
        self.new_pane_list = (shows_it && !self.kinds.is_empty()).then(|| {
            let (row_height, width) = (menu_row_height(self.scale), (260.0 * self.scale) as u32);
            let (rect, mut rows) =
                window_layout::centred_list_layout(self.parts.pane_area, self.kinds.len() + 1, row_height, width);
            let heading = if rows.is_empty() { Rect::default() } else { rows.remove(0) };
            NewPaneList { rect, heading, rows }
        });
    }

    fn lay_out_panes(&mut self, workbench: &Workbench) {
        let (area, room) = (self.parts.pane_area, self.layout_area());
        let pane_bar = self.bar_height();
        // The workshop takes its whole slot.
        let bar_height = |key: PaneKey| if workbench.workshop() == Some(key) { 0 } else { pane_bar };
        let shown = |key: PaneKey, rect: Rect, floating: bool| ShownPane {
            key,
            rect,
            bar_height: bar_height(key),
            floating,
            has_menu: true,
            separate: false,
            controls: self.controls.get(&key).copied().unwrap_or(0),
            controls_right: rect.right(),
            pin: None,
        };
        (self.panes, self.dividers, self.first_reachable) = match (workbench.workshop(), workbench.front_workspace()) {
            (Some(workshop), _) => (vec![shown(workshop, area, false)], Vec::new(), 0),
            (None, Some(workspace)) => {
                let tiled = workspace.tiling.rects(room).into_iter().map(|(key, rect)| shown(key, rect, false));
                let floating = workspace.floats.iter().map(|float| shown(float.key, float.frame.rect_in(area), true));
                let panes: Vec<ShownPane> = tiled.chain(floating).collect();
                let first_reachable =
                    panes.iter().position(|pane| workspace.reachable(pane.key)).unwrap_or(panes.len());
                (panes, workspace.tiling.dividers(room), first_reachable)
            }
            (None, None) => Default::default(),
        };
        // The dialog, over all.
        self.dialog = workbench.dialog().map(|dialog| dialog.frame.rect_in(area));
        if let (Some(dialog), Some(rect)) = (workbench.dialog(), self.dialog) {
            self.panes.push(ShownPane { has_menu: false, ..shown(dialog.key, rect, true) });
        }
        self.tiling = match (workbench.workshop(), workbench.front_workspace()) {
            (None, Some(workspace)) => workspace.tiling.clone(),
            _ => Tiling::default(),
        };
        self.holes = self.tiling.hole_rects(room);
        let bar = self.bar_height();
        self.hole_arrows = self
            .holes
            .iter()
            .enumerate()
            .flat_map(|(index, &(hole, rect))| {
                self.tiling
                    .hole_sides(hole)
                    .into_iter()
                    .map(move |edge| (index, edge, window_layout::hole_arrow(rect, edge, bar)))
            })
            .collect();
    }

    /// Whether the dialog is open and `(x, y)` is out of it.
    pub fn outside_dialog(&self, x: f64, y: f64) -> bool {
        self.dialog.is_some_and(|dialog| !dialog.contains(x, y))
    }

    /// Whether a modal pane keeps the pointer from the tiling.
    pub fn has_modal(&self) -> bool {
        self.first_reachable > 0
    }

    pub fn pane(&self, key: PaneKey) -> Option<&ShownPane> {
        self.panes.iter().find(|pane| pane.key == key)
    }

    pub fn plus_of(&self, level: TabLevel) -> Option<Rect> {
        self.pluses.iter().find(|(plus_level, _)| *plus_level == level).map(|(_, rect)| *rect)
    }

    /// The room of the tabs of `level`, in a bar across.
    pub fn tab_room_of(&self, level: TabLevel) -> Option<Rect> {
        self.tab_rooms.iter().find(|(room_level, _)| *room_level == level).map(|(_, rect)| *rect)
    }
}

mod dropping;
mod hits;
mod navigating;
mod tabs;
#[cfg(test)]
mod tests;
