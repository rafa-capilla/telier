//! What the window shows: the panes, their bars, the tabs or the side bar,
//! the section of new panes, the list of new panes of an empty workspace,
//! the menu and the window's buttons, painted by
//! [`window_painting::paint_window`].

use super::{App, SharedWindow};
use crate::input::{Drag, Lit};
use crate::kind_picker;
use crate::window_chrome::{menu_row_height, CornerCell, PaneDrop, ShownPane, TabLevel};
use crate::window_layout::{self, SideFolder, TabPlace};
use crate::window_painting::{
    self, AlertView, FloatingLayer, FrameKnobs, KindButton, KindPickerView, KindsBar, MenuRowView, MenuView, Overlays,
    PaneBarStyle, PaneTag, PaneView, SideBar, SideRow, TabBar, WindowButtons,
};
use std::num::NonZeroU32;
use workbench::arranging::{Arrival, Target};
use workbench::geometry::{DropPlace, Edge, Rect};
use workbench::open::PaneIdentity;

/// The radius of round corners, in logical pixels.
const CORNER_RADIUS: f64 = 6.0;

/// The tab of a bar under the pointer, by its index, and whether the
/// pointer is on its close button.
type HoveredTab = Option<(usize, bool)>;

/// What a tab says, and whether it is in front.
struct LabeledTab<'a> {
    place: &'a TabPlace,
    label: &'a str,
    is_front: bool,
    is_hovered: bool,
    /// Its close button under the pointer.
    is_close_hovered: bool,
}

impl App {
    /// What is lit as under the pointer: what is under it, and the part
    /// around the panes with the focus.
    fn lit(&self) -> Lit {
        let focused = self.focused_part.map(|part| Lit::of_part(part, &self.chrome)).unwrap_or_default();
        self.pointer.hovered.and(focused)
    }

    /// Each tab with what it says: the name being typed for the workspace
    /// being renamed.
    fn labeled_tabs<'a>(&'a self, being_typed: Option<&'a str>) -> Vec<LabeledTab<'a>> {
        let workspaces_shown = self.workbench.workshop().is_none();
        let front_group = self.workbench.front_group_index();
        let lit = self.lit();
        let is_hovered = |place: &TabPlace| {
            lit.tab.is_some_and(|(level, index)| match level {
                TabLevel::Project => place.workspace.is_none() && place.group == index,
                TabLevel::Workspace(group) => place.group == group && place.workspace == Some(index),
            })
        };
        self.chrome
            .tabs
            .iter()
            .filter_map(|place| {
                let group = self.workbench.groups().get(place.group)?;
                let group_in_front = workspaces_shown && place.group == front_group;
                let is_hovered = is_hovered(place);
                let is_close_hovered = is_hovered && lit.tab_close;
                Some(match place.workspace {
                    None => LabeledTab {
                        place,
                        label: group.label(),
                        is_front: group_in_front,
                        is_hovered,
                        is_close_hovered,
                    },
                    Some(index) => {
                        let is_front = group_in_front && index == group.front;
                        let label = match (being_typed, is_front) {
                            (Some(typed), true) => typed,
                            _ => group.workspaces.get(index)?.name.as_str(),
                        };
                        LabeledTab { place, label, is_front, is_hovered, is_close_hovered }
                    }
                })
            })
            .collect()
    }

    /// The name of a pane and the drawing of its kind, for its bar.
    pub(super) fn pane_tag<'a>(&'a self, identity: &'a PaneIdentity) -> PaneTag<'a> {
        PaneTag { name: &identity.name, icon: self.panels.kinds().icon(&identity.kind) }
    }

    /// The tiles of new panes of these kinds, each where it goes.
    fn kind_buttons<'a>(&'a self, tiles: impl Iterator<Item = (&'a String, Rect)>) -> Vec<KindButton<'a>> {
        let kinds = self.panels.kinds();
        tiles
            .filter_map(|(kind, rect)| {
                // Within its cells, its padding in, like everything.
                let rect = self.chrome.inside_cells(rect);
                Some(KindButton { label: kinds.short_label(kind), icon: kinds.icon(kind)?, rect })
            })
            .collect()
    }

    pub(super) fn paint(&mut self) {
        let Some(mut surface) = self.surface.take() else { return };
        self.paint_into(&mut surface);
        self.surface = Some(surface);
    }

    fn paint_into(&self, surface: &mut softbuffer::Surface<SharedWindow, SharedWindow>) {
        let (width, height) = self.chrome.size;
        let border = (2.0 * self.chrome.scale).round().max(1.0) as u32;
        let palette = *self.palette();
        let parts = self.chrome.parts;
        let lit = self.lit();
        let drop = self.pointer.drop_target(&self.chrome);
        // Content dragged goes to the pane that takes it, or to a new one;
        // in the middle of one that does not, nowhere.
        let in_the_place_of_a_pane =
            |drop: &PaneDrop| matches!((drop.target, drop.arrival), (Target::Pane(_), Arrival::Swap));
        let drop_preview = match &self.pointer.carried {
            Some(_) => match self.pointer.taker(&self.chrome) {
                Some(pane) => Some(pane.rect),
                None => drop.filter(|drop| !in_the_place_of_a_pane(drop)).map(|drop| drop.preview),
            },
            None => drop.map(|drop| drop.preview),
        };
        let drop_outlines = self.pointer.drop_outlines(&self.chrome);
        // A swap: the sign in the middle of both panes.
        let swap_signs: Vec<Rect> = match (drop, &self.pointer.drag) {
            (Some(drop), Some(Drag::Pane(key))) if drop.arrival == Arrival::Swap => {
                let side = 2 * self.chrome.bar_height();
                [Some(drop.over), self.chrome.pane(*key).map(|pane| pane.rect)]
                    .into_iter()
                    .flatten()
                    .map(|rect| window_layout::centred_square(rect, side.min(rect.width / 3).min(rect.height / 3)))
                    .collect()
            }
            _ => Vec::new(),
        };
        // A new pane in the middle of another: that one closes.
        let trash_sign = match (drop, &self.pointer.drag) {
            (Some(drop), Some(Drag::NewPane(_)))
                if drop.arrival == Arrival::Swap && matches!(drop.target, Target::Pane(_)) =>
            {
                let side = 2 * self.chrome.bar_height();
                let rect = drop.over;
                Some(window_layout::centred_square(rect, side.min(rect.width / 3).min(rect.height / 3)))
            }
            _ => None,
        };
        let hole_arrows: Vec<(Edge, Rect, bool)> = self
            .chrome
            .hole_arrows
            .iter()
            .map(|&(index, edge, rect)| (edge, rect, lit.hole_side == Some((index, edge))))
            .collect();
        let holes: Vec<(Rect, bool)> =
            self.chrome.holes.iter().enumerate().map(|(index, (_, rect))| (*rect, lit.hole == Some(index))).collect();
        let frame_knobs = drop.map(|drop| FrameKnobs {
            pane: drop.over,
            shown: drop.knobs,
            band: self.chrome.frame_band(),
            hovered: match drop.place {
                DropPlace::FramedRow(edge) => Some(edge),
                _ => None,
            },
        });
        let window_buttons = self.chrome.own_frame.then_some(WindowButtons {
            // What is seen of each cell.
            rects: self.chrome.window_buttons.map(|rect| self.chrome.inside_cells(rect)),
            maximized: self.window_state.maximized,
            hovered: lit.window_button,
        });
        let labels: Vec<(ShownPane, &PaneIdentity, &str)> = self
            .chrome
            .panes
            .iter()
            .filter_map(|&pane| {
                let identity = self.workbench.pane(pane.key)?;
                let process = self.panels.get(pane.key)?;
                Some((pane, identity, window_painting::pane_title(&identity.kind, &process.title)))
            })
            .collect();
        let panes: Vec<PaneView> = labels
            .iter()
            .filter_map(|(pane, identity, title)| {
                let (key, rect) = (&pane.key, &pane.rect);
                let process = self.panels.get(*key)?;
                Some(PaneView {
                    rect: *rect,
                    title,
                    // A dialog has a title, not a name.
                    tag: pane.has_menu.then(|| self.pane_tag(identity)),
                    frame: process.frame,
                    pixels: &process.frame_copy,
                    has_bar: pane.bar_height > 0,
                    has_menu: pane.has_menu,
                    pin: pane.pin.map(|_| self.chrome.tiling.pinned(*key).is_some()),
                    controls: self.control_views(*key),
                })
            })
            .collect();
        // While how all would end is shown, no frame of the focus to mistake
        // for it.
        let focus = match self.workbench.workshop() {
            _ if !drop_outlines.is_empty() => None,
            // A part around the panes has it instead.
            _ if self.focused_part.is_some() => None,
            Some(_) => None,
            None => {
                let focused = self.workbench.focused();
                self.chrome.panes.iter().position(|pane| Some(pane.key) == focused)
            }
        };
        let floating = FloatingLayer {
            first: self.chrome.panes.iter().position(|pane| pane.floating),
            modal: self.chrome.has_modal().then_some((self.chrome.first_reachable, parts.pane_area)),
        };
        let hovered_bar_button = lit
            .bar_button
            .and_then(|(key, button)| Some((self.chrome.panes.iter().position(|pane| pane.key == key)?, button)));
        let being_typed = self.renaming.as_ref().map(|name| format!("{name}▏"));
        let labeled = self.labeled_tabs(being_typed.as_deref());
        let bar_of = |projects: bool| -> (Vec<(&str, Rect)>, Option<usize>, HoveredTab) {
            let tabs_of_bar: Vec<&LabeledTab> =
                labeled.iter().filter(|tab| tab.place.workspace.is_none() == projects).collect();
            (
                tabs_of_bar.iter().map(|tab| (tab.label, tab.place.rect)).collect(),
                tabs_of_bar.iter().position(|tab| tab.is_front),
                // The one under the pointer, and whether on its close button.
                tabs_of_bar
                    .iter()
                    .position(|tab| tab.is_hovered)
                    .map(|index| (index, tabs_of_bar[index].is_close_hovered)),
            )
        };
        let (project_tabs, project_in_front, project_hovered) = bar_of(true);
        let (workspace_tabs, workspace_in_front, workspace_hovered) = bar_of(false);
        let hovered_plus = lit.plus.and_then(|level| self.chrome.plus_of(level));
        let mut tab_bars = Vec::new();
        if let Some(project_bar) = parts.project_bar {
            tab_bars.push(TabBar {
                rect: project_bar,
                tabs: &project_tabs,
                front: project_in_front,
                hovered: project_hovered.map(|(index, _)| index),
                close_hovered: project_hovered.is_some_and(|(_, close)| close),
                plus: self.chrome.plus_of(TabLevel::Project).unwrap_or_default(),
                plus_hovered: lit.plus == Some(TabLevel::Project),
                room: self.chrome.tab_room_of(TabLevel::Project).unwrap_or(project_bar),
                panes_side: window_layout::panes_side(project_bar, parts.pane_area),
                background: palette.window,
                front_background: palette.bar,
            });
        }
        if let Some(workspace_bar) = parts.workspace_bar {
            tab_bars.push(TabBar {
                rect: workspace_bar,
                tabs: &workspace_tabs,
                front: workspace_in_front,
                hovered: workspace_hovered.map(|(index, _)| index),
                close_hovered: workspace_hovered.is_some_and(|(_, close)| close),
                plus: self.chrome.plus_of(TabLevel::Workspace(self.workbench.front_group_index())).unwrap_or_default(),
                plus_hovered: lit.plus == Some(TabLevel::Workspace(self.workbench.front_group_index())),
                room: self
                    .chrome
                    .tab_room_of(TabLevel::Workspace(self.workbench.front_group_index()))
                    .unwrap_or(workspace_bar),
                panes_side: window_layout::panes_side(workspace_bar, parts.pane_area),
                background: palette.window,
                front_background: palette.bar,
            });
        }
        let side_rows: Vec<SideRow> = labeled
            .iter()
            .map(|tab| SideRow {
                label: tab.label,
                rect: tab.place.rect,
                is_project: tab.place.workspace.is_none(),
                is_front: tab.is_front,
                is_hovered: tab.is_hovered,
                is_close_hovered: tab.is_close_hovered,
            })
            .collect();
        let folders: Vec<(SideFolder, bool)> = self
            .chrome
            .side_folders
            .iter()
            .map(|&folder| {
                let in_front =
                    self.workbench.workshop().is_none() && folder.group == self.workbench.front_group_index();
                (folder, in_front)
            })
            .collect();
        let side_bar = parts.side_bar.map(|(rect, _)| SideBar {
            rect,
            rows: &side_rows,
            folders: &folders,
            add_project: self.chrome.plus_of(TabLevel::Project).unwrap_or_default(),
            hovered_plus,
            outer_side: if rect.x > parts.pane_area.x { Edge::Right } else { Edge::Left },
        });
        let kind_buttons = self.kind_buttons(self.chrome.kinds.iter().zip(self.chrome.kind_buttons.iter().copied()));
        let hovered_new_pane =
            |on_the_list: bool| lit.new_pane.filter(|(_, on_list)| *on_list == on_the_list).map(|(index, _)| index);
        let kinds_bar =
            parts.kinds_bar.map(|rect| KindsBar { rect, buttons: &kind_buttons, hovered: hovered_new_pane(false) });
        let list_rows: Vec<MenuRowView> = self.chrome.new_pane_list.as_ref().map_or_else(Vec::new, |list| {
            let heading =
                MenuRowView { label: "New pane", tag: "", is_heading: true, is_current: false, rect: list.heading };
            let kinds = self.chrome.kinds.iter().zip(&list.rows).map(|(kind, rect)| MenuRowView {
                label: kind,
                tag: "",
                is_heading: false,
                is_current: false,
                rect: *rect,
            });
            std::iter::once(heading).chain(kinds).collect()
        });
        let new_pane_list = self.chrome.new_pane_list.as_ref().map(|list| MenuView {
            rect: list.rect,
            rows: &list_rows,
            // Row 0 is the heading.
            selected: hovered_new_pane(true).map(|index| index + 1),
        });
        let picker_buttons: Vec<KindButton>;
        let kind_picker = match &self.kind_picker {
            Some(picker) => {
                let matching = picker.matching(&self.chrome.kinds);
                let tile = self.chrome.kind_tile();
                let width = (260.0 * self.chrome.scale) as u32;
                let row_height = menu_row_height(self.chrome.scale);
                let place = kind_picker::place(self.chrome.parts.pane_area, matching.len(), tile, row_height, width);
                let rects = window_layout::kind_buttons(place.tiles, matching.len(), false, tile);
                picker_buttons = self.kind_buttons(matching.iter().map(|&index| &self.chrome.kinds[index]).zip(rects));
                let tiles = KindsBar {
                    rect: place.tiles,
                    buttons: &picker_buttons,
                    hovered: picker.chosen(&self.chrome.kinds),
                };
                Some(KindPickerView { rect: place.rect, query: place.query, typed: &picker.query, tiles })
            }
            None => None,
        };
        // What is seen of each cell of the corner.
        let corner: Vec<(CornerCell, Rect)> =
            self.chrome.corner.iter().map(|&(cell, rect)| (cell, self.chrome.inside_cells(rect))).collect();
        let menu_parts = self.menu_parts(None);
        let menu =
            menu_parts.as_ref().map(|(rect, rows, selected)| MenuView { rect: *rect, rows, selected: *selected });
        let overlays = Overlays {
            drop_preview,
            holes: &holes,
            hole_arrows: &hole_arrows,
            frame_knobs,
            drop_outlines: &drop_outlines,
            drag_veil: self.pointer.dragged_pane().map(|_| self.chrome.parts.pane_area),
            swap_signs: &swap_signs,
            trash_sign,
            hovered_bar_button,
            tab_bars,
            side_bar,
            kinds_bar,
            new_pane_list,
            kind_picker,
            menu,
            notice: self.notice.as_ref().map(|notice| (notice.text.as_str(), self.chrome.parts.pane_area)),
            alert: self.alert.as_ref().zip(self.alert_place()).map(|(alert, place)| AlertView {
                place,
                title: &alert.title,
                detail: &alert.detail,
                buttons: alert.buttons.iter().map(|button| button.label.as_str()).collect(),
                chosen: alert.chosen,
            }),
            corner: &corner,
            theme: self.window_state.theme_choice(),
            hovered_corner: lit
                .corner_button
                .map(|button| (button, self.chrome.inside_cells(self.chrome.corner_button(button)))),
            cell_grid: self.shows_cells.then(|| (self.chrome.grid(), self.chrome.cell())),
            window_buttons,
            floating,
            navigating: self.navigation.is_some(),
            chosen_hole: self
                .chosen_hole
                .and_then(|chosen| self.chrome.holes.iter().find(|(hole, _)| *hole == chosen).map(|&(_, rect)| rect)),
            corner_radius: match self.window_state.rounded {
                true => (CORNER_RADIUS * self.chrome.scale).round() as u32,
                false => 0,
            },
            palette,
        };
        let pane_bar = PaneBarStyle {
            height: self.chrome.bar_height(),
            font: self.bar_font.as_deref().map(|font| (font, self.chrome.font_size())),
        };
        let (Some(nonzero_width), Some(nonzero_height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if let Err(error) = surface.resize(nonzero_width, nonzero_height) {
            eprintln!("telier: cannot resize the surface: {error}");
            return;
        }
        let mut buffer = match surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                eprintln!("telier: no surface buffer: {error}");
                return;
            }
        };
        window_painting::paint_window(&mut buffer, (width, height), &panes, focus, border, &pane_bar, &overlays);
        if let Err(error) = buffer.present() {
            eprintln!("telier: cannot present: {error}");
        }
    }
}
