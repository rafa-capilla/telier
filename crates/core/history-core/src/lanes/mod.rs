//! Where each commit goes and the lines between them, without pixels or
//! colours.

use crate::visible::{VisibleGraph, VisibleRow};

pub mod basic;
pub mod contract;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Towards a parent.
    Direct,
    /// Towards an ancestor: what is in between is hidden.
    Ancestor,
    /// Towards what is not loaded: it ends here.
    Cut,
}

/// The part of a row a line goes through. Lanes are counted from the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Span {
    /// From a lane at the top to one at the bottom.
    Through(u16, u16),
    /// From a lane at the top to the node.
    ToNode(u16),
    /// From the node to a lane at the bottom.
    FromNode(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub span: Span,
    pub style: Style,
    /// Lines of the same group have the same colour.
    pub group: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlacedRow {
    /// The lane of the node, and its group.
    pub lane: u16,
    pub group: u32,
    pub segments: Vec<Segment>,
}

/// Starts placing a visible graph.
pub trait Lanes {
    fn begin(&self) -> Box<dyn Placing>;
}

/// Places the rows of a visible graph, in order.
pub trait Placing {
    fn place(&mut self, row: &VisibleRow) -> PlacedRow;

    /// Places the next ones, from `placed` on and up to `end`.
    fn extend(&mut self, graph: &VisibleGraph, placed: &mut Vec<PlacedRow>, end: usize) {
        let end = end.min(graph.rows.len());
        for row in graph.rows.get(placed.len()..end).unwrap_or_default() {
            let placed_row = self.place(row);
            placed.push(placed_row);
        }
    }
}

/// A line that goes on below the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub style: Style,
    pub group: u32,
}
