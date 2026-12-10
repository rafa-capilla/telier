//! Lanes by `sapling-renderdag`, the one of Sapling. It describes each row
//! by cells: this follows what goes down each of its columns to tell them
//! as lines, and nothing of it leaves here.

use history_core::lanes::{Lanes, Line, PlacedRow, Placing, Segment, Span, Style};
use history_core::model::NodeKey;
use history_core::visible::{Edge, EdgeEnd, VisibleRow};
use renderdag::pipeline::GraphRowShaper;
use renderdag::{Ancestor, LinkLine};

pub struct Renderdag;

impl Lanes for Renderdag {
    fn begin(&self) -> Box<dyn Placing> {
        Box::new(RenderdagPlacing { shaper: GraphRowShaper::new(), columns: Vec::new(), groups: 0 })
    }
}

struct RenderdagPlacing {
    shaper: GraphRowShaper<NodeKey>,
    /// What goes down each column after the last row.
    columns: Vec<Option<(NodeKey, Line)>>,
    groups: u32,
}

impl RenderdagPlacing {
    fn new_group(&mut self) -> u32 {
        self.groups += 1;
        self.groups - 1
    }

    fn column_of(&self, key: NodeKey) -> Option<usize> {
        self.columns.iter().position(|column| column.is_some_and(|(towards, _)| towards == key))
    }

    fn at(&mut self, column: usize) -> &mut Option<(NodeKey, Line)> {
        if self.columns.len() <= column {
            self.columns.resize(column + 1, None);
        }
        &mut self.columns[column]
    }

    /// The lines that come from above; the one in `moved` goes to the column
    /// of the node.
    fn lines_from_above(&self, node: usize, moved: Option<usize>) -> Vec<Segment> {
        let mut segments = Vec::new();
        for (column, line) in self.columns.iter().enumerate() {
            let Some((_, line)) = line else { continue };
            let span = if column == node {
                Span::ToNode(column as u16)
            } else if Some(column) == moved {
                Span::Through(column as u16, node as u16)
            } else {
                Span::Through(column as u16, column as u16)
            };
            segments.push(Segment { span, style: line.style, group: line.group });
        }
        segments
    }

    /// The edge of a row to what already goes down a column.
    fn join(&mut self, column: usize, edge: &Edge) -> Segment {
        let style = style_of(edge);
        let mut group = 0;
        if let Some((_, line)) = self.at(column) {
            group = line.group;
            if style == Style::Direct {
                line.style = Style::Direct;
            }
        }
        Segment { span: Span::FromNode(column as u16), style, group }
    }

    fn open(&mut self, column: usize, edge: &Edge, group: u32) -> Segment {
        let style = style_of(edge);
        if let EdgeEnd::Node(key) = edge.end {
            *self.at(column) = Some((key, Line { style, group }));
        }
        Segment { span: Span::FromNode(column as u16), style, group }
    }
}

fn style_of(edge: &Edge) -> Style {
    match edge {
        Edge { end: EdgeEnd::Beyond, .. } => Style::Cut,
        Edge { is_direct: true, .. } => Style::Direct,
        Edge { is_direct: false, .. } => Style::Ancestor,
    }
}

fn ancestor_of(edge: &Edge) -> Ancestor<NodeKey> {
    match edge {
        Edge { end: EdgeEnd::Beyond, .. } => Ancestor::Anonymous,
        Edge { end: EdgeEnd::Node(key), is_direct: true } => Ancestor::Parent(*key),
        Edge { end: EdgeEnd::Node(key), is_direct: false } => Ancestor::Ancestor(*key),
    }
}

impl Placing for RenderdagPlacing {
    fn place(&mut self, row: &VisibleRow) -> PlacedRow {
        let shape = self.shaper.next_row_shape(row.key, row.edges.iter().map(ancestor_of).collect());
        let node = shape.node_column;
        // A row with one parent at its right brings it to its own column:
        // there, that line only turns left.
        let moved = match (row.edges.as_slice(), &shape.link_line) {
            ([Edge { end: EdgeEnd::Node(key), .. }], Some(links)) => self.column_of(*key).filter(|column| {
                let link = links.get(*column).copied().unwrap_or_default();
                *column > node && link.intersects(LinkLine::LEFT_MERGE) && !link.intersects(LinkLine::VERTICAL)
            }),
            _ => None,
        };
        let mut segments = self.lines_from_above(node, moved);
        let incoming = self.at(node).take();
        let group = match incoming {
            Some((_, line)) => line.group,
            None => self.new_group(),
        };
        if let Some(column) = moved {
            // From here on it is the line of the node.
            let line = self.at(column).take();
            *self.at(node) = line.map(|(key, line)| (key, Line { group, ..line }));
        }
        let joined: Vec<Option<usize>> = row
            .edges
            .iter()
            .map(|edge| match edge.end {
                EdgeEnd::Node(key) => self.column_of(key),
                EdgeEnd::Beyond => None,
            })
            .collect();
        // New columns are given in the order of the edges: that of the node
        // first, and then from left to right.
        let mut opened: Vec<usize> =
            shape.parent_columns.iter().copied().filter(|column| !joined.contains(&Some(*column))).collect();
        opened.sort_unstable_by_key(|column| (*column != node, *column));
        let mut opened = opened.into_iter();
        for (edge, joined) in row.edges.iter().zip(&joined) {
            if let Some(column) = joined {
                segments.push(self.join(*column, edge));
            } else if let Some(column) = opened.next() {
                let line_group = if column == node { group } else { self.new_group() };
                segments.push(self.open(column, edge, line_group));
            }
        }
        PlacedRow { lane: node as u16, group, segments }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract() {
        history_core::lanes::contract::check(&Renderdag);
    }
}
