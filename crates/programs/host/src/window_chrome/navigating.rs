//! Where the keys go out of the tiling: to the parts around the panes that
//! the keys give the focus to, and from them back to the panes and holes.

use super::{ChromeHit, CornerCell, WindowChrome};
use crate::input::zones::{FocusMeans, Zone};
use crate::window_layout;
use workbench::geometry::{Direction, Edge, Rect};
use workbench::open::PaneKey;
use workbench::tiling::Bounds;

/// What the keys can move to, out of the tiling or back.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    Part(ChromeHit),
    Pane(PaneKey),
    Hole(Bounds),
}

impl WindowChrome {
    /// Each part around the panes with what it takes of the window, but
    /// the close buttons of the tabs, within their tabs.
    fn parts(&self) -> Vec<(ChromeHit, Rect)> {
        let window_buttons = match self.own_frame {
            true => self.window_buttons.as_slice(),
            false => &[],
        };
        let window_buttons =
            window_buttons.iter().enumerate().map(|(index, &rect)| (ChromeHit::WindowButton(index), rect));
        let corner = self.corner.iter().filter_map(|&(cell, rect)| match cell {
            CornerCell::Button(button) => Some((ChromeHit::CornerButton(button), rect)),
            _ => None,
        });
        let pluses = self.pluses.iter().map(|&(level, rect)| (ChromeHit::Plus(level), rect));
        let list = self.new_pane_list.as_ref().map(|list| list.rows.as_slice()).unwrap_or_default();
        let new_panes = [self.kind_buttons.as_slice(), list]
            .into_iter()
            .flat_map(|rects| rects.iter().enumerate().map(|(index, &rect)| (ChromeHit::NewPane(index), rect)));
        let tabs = self.tabs.iter().map(|tab| {
            let (level, index) = tab.level_and_index();
            (ChromeHit::Tab(level, index), tab.rect)
        });
        let holes = self
            .holes
            .iter()
            .enumerate()
            .map(|(index, &(_, rect))| (ChromeHit::Hole(index), window_layout::hole_plus(rect, self.bar_height())));
        let arrows = self.hole_arrows.iter().map(|&(index, edge, rect)| (ChromeHit::HoleSide(index, edge), rect));
        window_buttons.chain(corner).chain(pluses).chain(new_panes).chain(tabs).chain(holes).chain(arrows).collect()
    }

    /// The parts the keys give the focus to, each with what it takes of
    /// the window.
    fn focusable_parts(&self) -> impl Iterator<Item = (ChromeHit, Rect)> {
        let by_keys = |part: &ChromeHit| Zone::from(*part).focused_by().contains(&FocusMeans::Keys);
        self.parts().into_iter().filter(move |(part, _)| by_keys(part))
    }

    /// What `part` takes of the window, if the keys give it the focus.
    pub fn focusable_rect(&self, part: ChromeHit) -> Option<Rect> {
        self.focusable_parts().find(|&(other, _)| other == part).map(|(_, rect)| rect)
    }

    /// What the keys move to from `from` (the part `from_part`, if it is
    /// one) towards `edge`: a part they give the focus to and, if
    /// `into_tiling`, also a pane of the tiling or a hole facing it. Into a
    /// row of parts entered at their first, the first of them.
    pub fn stop_towards(
        &self,
        (from, from_part): (Rect, Option<ChromeHit>),
        edge: Edge,
        into_tiling: bool,
    ) -> Option<Stop> {
        let parts = self.focusable_parts().map(|(part, rect)| (Stop::Part(part), rect, false));
        let panes = self.panes.iter().filter(|pane| into_tiling && !pane.floating);
        let panes = panes.map(|pane| (Stop::Pane(pane.key), pane.rect, true));
        let holes = self.holes.iter().filter(|_| into_tiling).map(|&(hole, rect)| (Stop::Hole(hole), rect, true));
        let stop = nearest_towards(from, edge, parts.chain(panes).chain(holes))?;
        let Stop::Part(part) = stop else { return Some(stop) };
        let rect = self.focusable_rect(part)?;
        let row: Vec<(ChromeHit, Rect)> = self
            .focusable_parts()
            .filter(|&(other, other_rect)| same_kind(other, part) && (other_rect.x == rect.x || other_rect.y == rect.y))
            .collect();
        let from_the_row = from_part.is_some_and(|from_part| row.iter().any(|&(other, _)| other == from_part));
        match Zone::from(part).entered_at_first() && !from_the_row {
            true => row.first().map(|&(first, _)| Stop::Part(first)),
            false => Some(stop),
        }
    }
}

/// Whether `part` and `other` are the same kind of part.
fn same_kind(part: ChromeHit, other: ChromeHit) -> bool {
    std::mem::discriminant(&Zone::from(part)) == std::mem::discriminant(&Zone::from(other))
}

/// Of `candidates`, the nearest to `from` towards `edge`, wholly past its
/// side there: those facing it (beside it across) before the others, then
/// the nearest along, and then the nearest across, by their middles. Each
/// says whether it counts only facing.
pub(super) fn nearest_towards<Item>(
    from: Rect,
    edge: Edge,
    candidates: impl Iterator<Item = (Item, Rect, bool)>,
) -> Option<Item> {
    candidates
        .filter_map(|(item, rect, only_facing)| {
            let gap = match edge {
                Edge::Left => from.x.checked_sub(rect.right())?,
                Edge::Right => rect.x.checked_sub(from.right())?,
                Edge::Top => from.y.checked_sub(rect.bottom())?,
                Edge::Bottom => rect.y.checked_sub(from.bottom())?,
            };
            let ((start, end), (other_start, other_end)) = match edge.direction() {
                Direction::Columns => ((from.y, from.bottom()), (rect.y, rect.bottom())),
                Direction::Rows => ((from.x, from.right()), (rect.x, rect.right())),
            };
            let facing = start.max(other_start) < end.min(other_end);
            if only_facing && !facing {
                return None;
            }
            let across = (start + end).abs_diff(other_start + other_end);
            Some(((!facing, gap, across), item))
        })
        .min_by_key(|(order, _)| *order)
        .map(|(_, item)| item)
}
