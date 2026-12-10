//! What is under the pointer: panes, their bars and grips, dividers,
//! tabs, buttons, new panes and holes.

use super::{ChromeHit, CornerCell, ShownPane, TabLevel, WindowChrome};
use crate::placement::floating;
use crate::window_layout::{self, BarButton, TabPlace};
use workbench::geometry::Rect;
use workbench::open::PaneKey;
use workbench::tiling::Divider;

impl WindowChrome {
    /// The pane on top under `(x, y)`, if the pointer reaches it.
    pub fn pane_at(&self, x: f64, y: f64) -> Option<&ShownPane> {
        let on_top = self.panes.iter().rev().find(|pane| pane.rect.contains(x, y))?;
        let reachable = &self.panes[self.first_reachable..];
        reachable.iter().any(|pane| pane.key == on_top.key).then_some(on_top)
    }

    /// The floating pane whose grip is under `(x, y)`.
    pub fn grip_at(&self, x: f64, y: f64) -> Option<&ShownPane> {
        let pane = self.pane_at(x, y).filter(|pane| pane.floating)?;
        floating::grip(pane.rect, self.scale).contains(x, y).then_some(pane)
    }

    /// The pane whose content is under `(x, y)`, and where in it.
    pub fn pane_point(&self, x: f64, y: f64) -> Option<(PaneKey, f64, f64)> {
        let pane = self.pane_at(x, y)?;
        (y >= pane.content_top()).then(|| (pane.key, x - pane.rect.x as f64, y - pane.content_top()))
    }

    /// The pane whose bar has a button under `(x, y)`, and which.
    pub fn bar_button_at(&self, x: f64, y: f64) -> Option<(PaneKey, BarButton)> {
        let pane = self.pane_at(x, y)?;
        pane.bar_button_at(x, y).map(|button| (pane.key, button))
    }

    pub fn divider_at(&self, x: f64, y: f64) -> Option<&Divider> {
        let over_a_float = self.panes.iter().any(|pane| pane.floating && pane.rect.contains(x, y));
        if self.has_modal() || over_a_float {
            return None;
        }
        let margin = 4.0 * self.scale;
        self.dividers.iter().find(|divider| divider.rect.contains_within(x, y, margin))
    }

    /// Whether `(x, y)` is on the free part of the title bar: the bar of
    /// projects and the room above it, with the own frame, away from its
    /// tabs and buttons.
    pub fn on_title_bar(&self, x: f64, y: f64) -> bool {
        let top_bar = self.parts.top_bar;
        let with_room_above = Rect { y: 0, height: top_bar.bottom(), ..top_bar };
        self.own_frame && with_room_above.contains(x, y) && self.hit(x, y).is_none()
    }

    /// Whether `(x, y)` is on the strip at the right of the side bar.
    pub fn on_side_bar_divider(&self, x: f64, y: f64) -> bool {
        self.parts.side_bar.is_some_and(|(_, strip)| strip.contains(x, y))
    }

    /// The kind of new pane under `(x, y)`, on its section or on the list
    /// of an empty workspace, by its index.
    pub fn new_pane_at(&self, x: f64, y: f64) -> Option<usize> {
        // Each has a button for each kind that fits, in order.
        let on_the_section = self.kind_buttons.iter().position(|rect| rect.contains(x, y));
        on_the_section.or_else(|| self.new_pane_list.as_ref()?.rows.iter().position(|rect| rect.contains(x, y)))
    }

    /// The tab, close button, `+`, button, new pane, hole or arrow of a hole
    /// under `(x, y)`; on a hole, not within the reach of a divider.
    pub fn hit(&self, x: f64, y: f64) -> Option<ChromeHit> {
        if self.own_frame {
            let hit = |rect: &Rect| self.window_button_reach(*rect).contains(x, y);
            if let Some(index) = self.window_buttons.iter().position(hit) {
                return Some(ChromeHit::WindowButton(index));
            }
        }
        let on_a_button = self.corner.iter().find_map(|&(cell, rect)| match cell {
            CornerCell::Button(button) if rect.contains(x, y) => Some(button),
            _ => None,
        });
        if let Some(button) = on_a_button {
            return Some(ChromeHit::CornerButton(button));
        }
        if let Some(&(level, _)) = self.pluses.iter().find(|(_, rect)| rect.contains(x, y)) {
            return Some(ChromeHit::Plus(level));
        }
        if let Some(index) = self.new_pane_at(x, y) {
            return Some(ChromeHit::NewPane(index));
        }
        // The margin of a divider reaches into the holes beside it.
        let on_a_divider = self.divider_at(x, y).is_some();
        if let Some(&(index, edge, _)) = self.hole_arrows.iter().find(|(_, _, rect)| rect.contains(x, y)) {
            return Some(ChromeHit::HoleSide(index, edge));
        }
        // In a hole, only its `+` opens the kinds.
        let on_its_plus = |index: usize| {
            self.holes
                .get(index)
                .is_some_and(|&(_, rect)| window_layout::hole_plus(rect, self.bar_height()).contains(x, y))
        };
        if let Some(index) = self.hole_at(x, y).filter(|&index| !on_a_divider && on_its_plus(index)) {
            return Some(ChromeHit::Hole(index));
        }
        let tab = self.tabs.iter().find(|tab| tab.rect.contains(x, y))?;
        let (level, index) = tab.level_and_index();
        let close = window_layout::close_button(tab.rect, tab.rect.height);
        Some(match close.contains(x, y) {
            true => ChromeHit::Close(level, index),
            false => ChromeHit::Tab(level, index),
        })
    }

    /// The hole under `(x, y)`, by its index in [`WindowChrome::holes`],
    /// unless a floating pane is over it.
    pub fn hole_at(&self, x: f64, y: f64) -> Option<usize> {
        if self.pane_at(x, y).is_some() || self.has_modal() {
            return None;
        }
        self.holes.iter().position(|(_, rect)| rect.contains(x, y))
    }
}

impl TabPlace {
    /// The bar of the tab and its index there.
    pub fn level_and_index(&self) -> (TabLevel, usize) {
        match self.workspace {
            None => (TabLevel::Project, self.group),
            Some(workspace) => (TabLevel::Workspace(self.group), workspace),
        }
    }
}
