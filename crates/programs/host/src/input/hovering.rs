//! Moving the pointer: a drag goes on (or starts); if not, what is under
//! it lights up, the pointer takes the shape of what it would do there, and
//! the panel under it (or the one that has it captured) gets the move.

use super::zones::{zone_at, Zone};
use super::{Effect, Pointer, Scene};
use crate::window_chrome::{ChromeHit, CornerButton, TabLevel, WindowChrome};
use crate::window_layout::{BarButton, WindowBorder};
use panel_protocol::MouseAction;
use winit::window::CursorIcon;
use workbench::geometry::{Direction, Edge};
use workbench::open::PaneKey;

/// What is lit, as under the pointer: by the pointer, or by the focus of
/// the keys on a part around the panes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lit {
    /// The button of a pane's bar.
    pub bar_button: Option<(PaneKey, BarButton)>,
    pub window_button: Option<usize>,
    /// The button of the corner.
    pub corner_button: Option<CornerButton>,
    /// The tab, its close button too, and whether it is on that button.
    pub tab: Option<(TabLevel, usize)>,
    pub tab_close: bool,
    /// The `+` of the tabs.
    pub plus: Option<TabLevel>,
    /// The kind of new pane, by its index, and whether it is on the list of
    /// an empty workspace (or on the section).
    pub new_pane: Option<(usize, bool)>,
    /// The hole whose `+` it is, by its index, and the arrow of a hole.
    pub hole: Option<usize>,
    pub hole_side: Option<(usize, Edge)>,
}

impl Lit {
    /// What `zone` lights, under `(x, y)`.
    pub fn under(zone: Option<&Zone>, (x, y): (f64, f64), chrome: &WindowChrome) -> Lit {
        let mut lit = Lit::default();
        match zone {
            Some(Zone::PaneBarButton(key, button)) => lit.bar_button = Some((*key, *button)),
            Some(Zone::Hole(index)) => lit.hole = Some(*index),
            Some(Zone::HoleSide(index, edge)) => lit.hole_side = Some((*index, *edge)),
            Some(Zone::WindowButton(index)) => lit.window_button = Some(*index),
            Some(Zone::NewPane(index)) => {
                let on_the_section = chrome.kind_buttons.iter().any(|rect| rect.contains(x, y));
                lit.new_pane = Some((*index, !on_the_section));
            }
            Some(Zone::CornerButton(button)) => lit.corner_button = Some(*button),
            Some(Zone::Tab(level, index)) => lit.tab = Some((*level, *index)),
            Some(Zone::TabClose(level, index)) => (lit.tab, lit.tab_close) = (Some((*level, *index)), true),
            Some(Zone::TabPlus(level)) => lit.plus = Some(*level),
            _ => {}
        }
        lit
    }

    /// What the part `part` lights, as with the pointer in its middle.
    pub fn of_part(part: ChromeHit, chrome: &WindowChrome) -> Lit {
        let Some(rect) = chrome.focusable_rect(part) else { return Lit::default() };
        let middle = (f64::from(rect.x + rect.width / 2), f64::from(rect.y + rect.height / 2));
        Lit::under(Some(&Zone::from(part)), middle, chrome)
    }

    /// What this lights and what `other` does.
    pub fn and(self, other: Lit) -> Lit {
        Lit {
            bar_button: self.bar_button.or(other.bar_button),
            window_button: self.window_button.or(other.window_button),
            corner_button: self.corner_button.or(other.corner_button),
            tab: self.tab.or(other.tab),
            tab_close: if self.tab.is_some() { self.tab_close } else { other.tab_close },
            plus: self.plus.or(other.plus),
            new_pane: self.new_pane.or(other.new_pane),
            hole: self.hole.or(other.hole),
            hole_side: self.hole_side.or(other.hole_side),
        }
    }
}

impl Pointer {
    pub fn moved(&mut self, position: (f64, f64), scene: &Scene) -> Vec<Effect> {
        self.position = position;
        if self.start_drag(scene) || self.drag.is_some() {
            return self.drag_step(scene);
        }
        if self.carried.is_some() {
            return self.carry_step(scene.chrome);
        }
        let (x, y) = position;
        let zone = zone_at(scene.chrome, scene.border, x, y);
        let hovered = Lit::under(zone.as_ref(), position, scene.chrome);
        let lit = hovered != self.hovered;
        self.hovered = hovered;
        let mut effects: Vec<Effect> = lit.then_some(Effect::Redraw).into_iter().collect();
        effects.extend(self.for_panel(scene, MouseAction::Move, None));
        effects.push(Effect::Cursor(cursor(zone.as_ref(), scene)));
        effects
    }
}

/// The pointer's shape over `zone`.
fn cursor(zone: Option<&Zone>, scene: &Scene) -> CursorIcon {
    match zone {
        Some(Zone::WindowBorder(border)) => border_cursor(*border),
        Some(Zone::Divider(handle)) => match handle.direction() {
            Direction::Columns => CursorIcon::ColResize,
            Direction::Rows => CursorIcon::RowResize,
        },
        Some(Zone::SideBarEdge) => CursorIcon::ColResize,
        Some(Zone::FloatGrip(_)) => CursorIcon::NwseResize,
        Some(
            Zone::WindowButton(_)
            | Zone::CornerButton(_)
            | Zone::Tab(..)
            | Zone::TabClose(..)
            | Zone::TabPlus(_)
            | Zone::NewPane(_)
            | Zone::Hole(_)
            | Zone::HoleSide(..)
            | Zone::PaneBarButton(..),
        ) => CursorIcon::Pointer,
        Some(Zone::PaneContent(key)) => (scene.panel_cursor)(*key).unwrap_or_default(),
        Some(Zone::TitleBar | Zone::PaneBar(_)) | None => CursorIcon::Default,
    }
}

fn border_cursor(border: WindowBorder) -> CursorIcon {
    match border {
        WindowBorder::North => CursorIcon::NResize,
        WindowBorder::South => CursorIcon::SResize,
        WindowBorder::East => CursorIcon::EResize,
        WindowBorder::West => CursorIcon::WResize,
        WindowBorder::NorthEast => CursorIcon::NeResize,
        WindowBorder::NorthWest => CursorIcon::NwResize,
        WindowBorder::SouthEast => CursorIcon::SeResize,
        WindowBorder::SouthWest => CursorIcon::SwResize,
    }
}
