//! Where a new pane goes, and a strategy for each kind of place: in the
//! tiling of the workspace in front (the workbench's `PanePlace`), floating
//! over it ([`floating`]), in a separate window ([`separate_window`]), attached
//! to the main one or not, or in
//! the place of another pane until it closes (the workbench's `covering`).

pub mod floating;
pub mod separate_window;

use panel_protocol::{OpenAt, Spot};
use workbench::floating::FloatMode;
use workbench::geometry::Edge;
use workbench::open::PaneKey;
use workbench::opening::PanePlace;
use workbench::separate_windows::WindowTie;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Placement {
    Tiled(PanePlace),
    Floating(FloatMode),
    Window(WindowTie),
    /// Over this pane.
    Over(PaneKey),
    /// The window's dialog, over whatever is shown.
    Dialog,
}

pub fn edge_of(edge: panel_protocol::Edge) -> Edge {
    match edge {
        panel_protocol::Edge::Left => Edge::Left,
        panel_protocol::Edge::Right => Edge::Right,
        panel_protocol::Edge::Top => Edge::Top,
        panel_protocol::Edge::Bottom => Edge::Bottom,
    }
}

/// Where `at` puts a pane, with `pane_named` finding the pane it names.
pub fn placement_of(
    at: Option<&OpenAt>,
    pane_named: impl FnOnce(&str) -> Result<PaneKey, String>,
) -> Result<Placement, String> {
    Ok(match at {
        None | Some(OpenAt::Spot(Spot::Right)) => Placement::Tiled(PanePlace::Column(usize::MAX)),
        Some(OpenAt::Spot(Spot::Left)) => Placement::Tiled(PanePlace::Column(0)),
        Some(OpenAt::Index(column)) => Placement::Tiled(PanePlace::Column(*column)),
        Some(OpenAt::Spot(Spot::Float)) => Placement::Floating(FloatMode::Modeless),
        Some(OpenAt::Spot(Spot::Modal)) => Placement::Floating(FloatMode::Modal),
        Some(OpenAt::Spot(Spot::DetachedWindow)) => Placement::Window(WindowTie::Detached),
        Some(OpenAt::Spot(Spot::AttachedWindow)) => Placement::Window(WindowTie::Attached),
        Some(OpenAt::Beside { pane, edge }) => Placement::Tiled(PanePlace::Beside(pane_named(pane)?, edge_of(*edge))),
        Some(OpenAt::Over { over }) => Placement::Over(pane_named(over)?),
    })
}
