//! The tabs of the window: where they are laid out, and where a dragged
//! one can go.

use super::{TabLevel, WindowChrome};
use crate::window_layout::{self, TabPlace};
use workbench::geometry::Rect;
use workbench::open::Workbench;

impl WindowChrome {
    pub(super) fn lay_out_tabs(&mut self, workbench: &Workbench) {
        // Six cells, the padding taken in.
        let padding = self.padding();
        let maximum_tab_width = 6 * self.cell() - 2 * padding;
        (self.tabs, self.pluses, self.tab_rooms) = (Vec::new(), Vec::new(), Vec::new());
        // The tabs, the `+` and the window's buttons take in their padding
        // from the cells of their bar, like everything; between two tabs,
        // the padding of each.
        let inside = |rect: Rect| rect.inset(padding);
        let mut bar = inside(self.parts.top_bar);
        if self.own_frame {
            self.window_buttons = window_layout::window_buttons(self.parts.top_bar, self.cell());
            bar.width = (self.window_buttons[0].x.saturating_sub(padding)).saturating_sub(bar.x);
        }
        let groups = workbench.groups();
        self.side_folders = Vec::new();
        if let Some((side, _)) = self.parts.side_bar {
            let projects: Vec<usize> = groups.iter().map(|group| group.workspaces.len()).collect();
            let room = inside(side);
            let (places, folders, add_project) =
                window_layout::side_folders(room, &projects, self.bar_height(), padding);
            for folder in &folders {
                self.pluses.push((TabLevel::Workspace(folder.group), folder.add_workspace));
            }
            self.pluses.push((TabLevel::Project, add_project));
            (self.tabs, self.side_folders) = (places, folders);
            return;
        }
        // Both bars of tabs alike, on the bar on top after the corner; the
        // workspaces' start where the projects' do, at least.
        let front_group = workbench.front_group_index();
        let workspaces = workbench.front_group().map_or(0, |group| group.workspaces.len());
        let tab_bars = [
            (self.parts.project_bar, TabLevel::Project, groups.len()),
            (self.parts.workspace_bar, TabLevel::Workspace(front_group), workspaces),
        ];
        let mut tabs_start = 0;
        for (tab_bar, level, count) in tab_bars {
            let Some(tab_bar) = tab_bar else { continue };
            let (room, own_start) = match tab_bar == self.parts.top_bar {
                true => (bar, self.parts.corner.right() + padding),
                false => (inside(tab_bar), inside(tab_bar).x),
            };
            tabs_start = tabs_start.max(own_start);
            let before = tabs_start - room.x;
            let (tabs, plus) = window_layout::tab_layout(room, before, count, maximum_tab_width, 2 * padding);
            let places = tabs.into_iter().enumerate().map(|(index, rect)| match level {
                TabLevel::Project => TabPlace { group: index, workspace: None, rect },
                TabLevel::Workspace(group) => TabPlace { group, workspace: Some(index), rect },
            });
            self.tabs.extend(places);
            self.pluses.push((level, plus));
            self.tab_rooms.push((level, room));
        }
    }

    /// Where each tab of `level` is, to drop a dragged one on: at the side,
    /// a project takes its row and its workspaces'.
    pub fn tab_slots(&self, level: TabLevel) -> Vec<(usize, Rect)> {
        let at_the_side = self.parts.side_bar.is_some();
        match level {
            TabLevel::Project => {
                let mut slots: Vec<(usize, Rect)> = Vec::new();
                for tab in self.tabs.iter().filter(|tab| at_the_side || tab.workspace.is_none()) {
                    match slots.iter_mut().find(|(group, _)| *group == tab.group) {
                        Some((_, rect)) => *rect = rect.union(tab.rect),
                        None => slots.push((tab.group, tab.rect)),
                    }
                }
                slots
            }
            TabLevel::Workspace(group) => self
                .tabs
                .iter()
                .filter(|tab| tab.group == group)
                .filter_map(|tab| Some((tab.workspace?, tab.rect)))
                .collect(),
        }
    }
}
