//! Dragging: once the pointer moves far enough with the button down on a
//! zone bound to a drag, each step and the drop. A divider, the side bar's
//! edge, a tab over the others, a floating pane, or a pane (or a new one)
//! onto another pane, a hole or a tab.

use super::bindings::Action;
use super::zones::Zone;
use super::{Effect, Pointer, Scene};
use crate::commands::WindowCommand;
use crate::placement::floating::{self, FloatGesture};
use crate::window_chrome::{ChromeHit, PaneDrop, TabLevel, WindowChrome};
use crate::window_layout::{self, BarPlace};
use std::time::{Duration, Instant};
use winit::window::CursorIcon;
use workbench::arranging::{Arrival, Target};
use workbench::commands::{NewPanePlace, PaneCommand, TabCommand, TilingCommand};
use workbench::geometry::{Direction, Edge, Rect};
use workbench::open::PaneKey;
use workbench::tiling::DividerHandle;

/// How far a pane, a new one or a tab is dragged before it moves, in
/// logical pixels.
const DRAG_START: f64 = 6.0;
/// How long the pointer is held at a place before how all would end is
/// shown.
pub const DROP_REST: Duration = Duration::from_millis(500);

/// The key a new pane being dragged stands in with, before it opens.
pub const NEW_PANE: PaneKey = PaneKey::MAX;

/// What is being dragged.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Divider(DividerHandle),
    /// A pane by its bar.
    Pane(PaneKey),
    /// A tab, now at `position`.
    Tab {
        level: TabLevel,
        position: usize,
    },
    /// The strip at the side of the side bar, to resize it.
    SideBar,
    /// A tile of the new panes, to open one of its kind where it is dropped.
    NewPane(String),
    /// A floating pane, by its bar or its grip, from where it was.
    Float {
        key: PaneKey,
        gesture: FloatGesture,
        start: Rect,
        from: (f64, f64),
    },
}

/// Where a dragged pane would go, since when the pointer gives that, and
/// whether how the others would end is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropRest {
    pub zone: Option<(Target, Arrival)>,
    pub since: Instant,
    pub settled: bool,
}

impl Pointer {
    /// The pointer moved with a button down on a zone bound to a drag:
    /// starts it, once far enough. Returns whether it did.
    pub(super) fn start_drag(&mut self, scene: &Scene) -> bool {
        let Some(press) = self.press.as_ref().filter(|_| self.drag.is_none()) else { return false };
        let Some(action) = press.drag else { return false };
        let (x, y) = self.position;
        let (from_x, from_y) = press.from;
        let chrome = scene.chrome;
        let far_enough = (x - from_x).hypot(y - from_y) > DRAG_START * chrome.scale;
        let drag = match (action, &press.zone) {
            (Action::MoveDivider, Zone::Divider(handle)) => Drag::Divider(handle.clone()),
            (Action::MoveDividerPiece, Zone::Divider(handle)) => {
                let across = if handle.direction() == Direction::Columns { from_y } else { from_x };
                Drag::Divider(chrome.tiling.alone_at(handle, chrome.layout_area(), across))
            }
            (Action::ResizeSideBar, Zone::SideBarEdge) => Drag::SideBar,
            (Action::ResizeFloating, Zone::FloatGrip(pane)) => {
                Drag::Float { key: pane.key, gesture: FloatGesture::Resize, start: pane.rect, from: press.from }
            }
            (Action::MovePane, Zone::PaneBar(pane)) if pane.floating => {
                Drag::Float { key: pane.key, gesture: FloatGesture::Move, start: pane.rect, from: press.from }
            }
            (Action::MovePane, Zone::PaneBar(pane)) if far_enough => Drag::Pane(pane.key),
            (Action::ReorderTabs, Zone::Tab(level, index)) if far_enough => {
                Drag::Tab { level: *level, position: *index }
            }
            (Action::PlaceNewPane, Zone::NewPane(index)) if far_enough => match chrome.kinds.get(*index) {
                Some(kind) => Drag::NewPane(kind.clone()),
                None => return false,
            },
            _ => return false,
        };
        self.drag_button = Some(press.button);
        self.press = None;
        self.drag = Some(drag);
        true
    }

    /// A step of the drag, with the pointer at its position.
    pub(super) fn drag_step(&mut self, scene: &Scene) -> Vec<Effect> {
        let (x, y) = self.position;
        let chrome = scene.chrome;
        match &mut self.drag {
            Some(Drag::Divider(handle)) => {
                let position = match handle.direction() {
                    Direction::Rows => y,
                    Direction::Columns => x,
                };
                vec![TilingCommand::MoveDivider { handle: handle.clone(), position, snap_below: 0.0 }.into()]
            }
            Some(Drag::SideBar) => {
                // From the side of the window the side bar is at.
                let from_its_side = match scene.tabs {
                    BarPlace::Right => chrome.size.0 as f64 - x,
                    _ => x,
                };
                let width = (from_its_side / chrome.scale).max(0.0).round() as u32;
                vec![WindowCommand::SideBarWidth(width).into()]
            }
            Some(Drag::Tab { level, position }) => {
                let at_the_side = chrome.parts.side_bar.is_some();
                let slots = chrome.tab_slots(*level);
                let Some(to) = window_layout::slot_at(&slots, x, y, at_the_side).filter(|to| to != position) else {
                    return Vec::new();
                };
                let command = match *level {
                    TabLevel::Project => TabCommand::ReorderGroups { from: *position, to },
                    TabLevel::Workspace(group) => TabCommand::ReorderWorkspaces { group, from: *position, to },
                };
                *position = to;
                vec![command.into()]
            }
            Some(Drag::Pane(_) | Drag::NewPane(_)) => {
                self.note_drop_place(chrome);
                vec![Effect::Cursor(CursorIcon::Grabbing), Effect::Redraw]
            }
            Some(Drag::Float { key, gesture, start, from }) => {
                let area = chrome.parts.pane_area;
                let rect = floating::dragged_rect(*gesture, *start, *from, (x, y), area, chrome.scale);
                vec![TilingCommand::PlaceFloating { key: *key, rect }.into()]
            }
            None => Vec::new(),
        }
    }

    /// A new place under the pointer starts the wait to show how all would
    /// end.
    pub(super) fn note_drop_place(&mut self, chrome: &WindowChrome) {
        let zone = self.drop_target(chrome).map(|drop| (drop.target, drop.arrival));
        if self.drop_rest.is_none_or(|rest| rest.zone != zone) {
            self.drop_rest = Some(DropRest { zone, since: Instant::now(), settled: false });
        }
    }

    /// The drag ends where the pointer is.
    pub(super) fn drop(&mut self, drag: Drag, scene: &Scene) -> Vec<Effect> {
        let (x, y) = self.position;
        let chrome = scene.chrome;
        self.drop_rest = None;
        let command = match drag {
            // Let go, onto the line that goes on from it, if near.
            Drag::Divider(handle) => {
                let position = if handle.direction() == Direction::Rows { y } else { x };
                let snap_below = chrome.layout_area().snap as f64;
                return vec![TilingCommand::MoveDivider { handle, position, snap_below }.into()];
            }
            Drag::SideBar => return vec![Effect::SaveWindowState],
            Drag::Tab { .. } | Drag::Float { .. } => return Vec::new(),
            // Next to the pane under it, or swapped with it, or at the end of
            // a workspace whose tab is under it.
            Drag::Pane(key) => match (chrome.drop_target(key, x, y), chrome.hit(x, y)) {
                (Some(PaneDrop { target, arrival, .. }), _) => Some(PaneCommand::Move { key, target, arrival }),
                (None, Some(ChromeHit::Tab(TabLevel::Workspace(group), index))) => {
                    Some(PaneCommand::MoveToWorkspace { key, to: (group, index) })
                }
                _ => None,
            },
            // In the middle of a pane, in its place, and it closes; in the
            // middle of a hole, in it; anywhere else, nothing.
            Drag::NewPane(kind) => match chrome.drop_target(NEW_PANE, x, y) {
                Some(PaneDrop { target: Target::Pane(target), arrival: Arrival::Swap, .. }) => {
                    Some(PaneCommand::New { kind, place: NewPanePlace::Replacing(target) })
                }
                Some(PaneDrop { target, arrival, .. }) => {
                    Some(PaneCommand::New { kind, place: NewPanePlace::Arriving(target, arrival) })
                }
                None => None,
            },
        };
        let mut effects = vec![Effect::Cursor(CursorIcon::Default)];
        effects.push(command.map_or(Effect::Refresh, Effect::from));
        effects
    }

    /// The pane being dragged to a place: one of the tiling, or a new one
    /// ([`NEW_PANE`]), also for the content a panel drags.
    pub fn dragged_pane(&self) -> Option<PaneKey> {
        match self.drag {
            Some(Drag::Pane(key)) => Some(key),
            Some(Drag::NewPane(_)) => Some(NEW_PANE),
            _ => self.carried.as_ref().and_then(|carried| carried.kind.as_ref()).map(|_| NEW_PANE),
        }
    }

    /// Where the pane being dragged would go, over a pane or a hole.
    pub fn drop_target(&self, chrome: &WindowChrome) -> Option<PaneDrop> {
        let key = self.dragged_pane()?;
        let (x, y) = self.position;
        chrome.drop_target(key, x, y)
    }

    /// When to show how all would end, if it is not shown yet: the pointer
    /// has been held at a place where the pane would go.
    pub fn drop_rest_due(&self) -> Option<Instant> {
        let rest = self.drop_rest.filter(|rest| !rest.settled && rest.zone.is_some())?;
        Some(rest.since + DROP_REST)
    }

    /// At `now`, shows how all would end if the pointer was held long
    /// enough. Returns whether it changed.
    pub fn settle_drop(&mut self, now: Instant) -> bool {
        if !self.drop_rest_due().is_some_and(|due| due <= now) {
            return false;
        }
        if let Some(rest) = &mut self.drop_rest {
            rest.settled = true;
        }
        true
    }

    /// Where the other panes would end, held at a place long enough, or
    /// with the pointer on an arrow of a hole: those that would change.
    pub fn drop_outlines(&self, chrome: &WindowChrome) -> Vec<Rect> {
        if let Some((index, edge)) = self.hovered.hole_side.filter(|_| self.drag.is_none()) {
            return filled_hole_outlines(chrome, index, edge);
        }
        let Some(DropRest { zone: Some((target, arrival)), settled: true, .. }) = self.drop_rest else {
            return Vec::new();
        };
        // A new pane over another changes no others.
        let Some(key) = self.dragged_pane().filter(|&key| !(key == NEW_PANE && arrival == Arrival::Swap)) else {
            return Vec::new();
        };
        let room = chrome.layout_area();
        let Some(moved) = chrome.tiling.arrived(key, target, arrival) else { return Vec::new() };
        let now = chrome.tiling.rects(room);
        moved
            .rects(room)
            .into_iter()
            .filter(|(pane, rect)| *pane != key && !now.contains(&(*pane, *rect)))
            .map(|(_, rect)| rect)
            .collect()
    }
}

/// Where the panes would end if those on the side `edge` of the hole
/// `index` grew over it: those that would change.
fn filled_hole_outlines(chrome: &WindowChrome, index: usize, edge: Edge) -> Vec<Rect> {
    let Some(&(hole, _)) = chrome.holes.get(index) else { return Vec::new() };
    let room = chrome.layout_area();
    let mut filled = chrome.tiling.clone();
    if !filled.fill_hole_from(hole, edge, room) {
        return Vec::new();
    }
    let now = chrome.tiling.rects(room);
    filled.rects(room).into_iter().filter(|shown| !now.contains(shown)).map(|(_, rect)| rect).collect()
}
