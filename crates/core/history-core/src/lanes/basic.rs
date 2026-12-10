//! Lanes with no dependencies: a line stays in its lane until its end, and
//! a new one takes the first that is free.

use super::{Lanes, Line, PlacedRow, Placing, Segment, Span, Style};
use crate::model::NodeKey;
use crate::visible::{EdgeEnd, VisibleRow};

pub struct Basic;

impl Lanes for Basic {
    fn begin(&self) -> Box<dyn Placing> {
        Box::<BasicPlacing>::default()
    }
}

#[derive(Default)]
struct BasicPlacing {
    lanes: Vec<Option<(NodeKey, Line)>>,
    groups: u32,
}

impl BasicPlacing {
    fn lane_of(&self, key: NodeKey) -> Option<usize> {
        self.lanes.iter().position(|lane| lane.is_some_and(|(towards, _)| towards == key))
    }

    /// The first free one that is not in `taken`.
    fn free_lane(&mut self, taken: &[usize]) -> usize {
        let free = (0..self.lanes.len()).find(|lane| self.lanes[*lane].is_none() && !taken.contains(lane));
        free.unwrap_or_else(|| {
            self.lanes.push(None);
            self.lanes.len() - 1
        })
    }

    fn new_group(&mut self) -> u32 {
        self.groups += 1;
        self.groups - 1
    }
}

impl Placing for BasicPlacing {
    fn place(&mut self, row: &VisibleRow) -> PlacedRow {
        let mut segments = Vec::new();
        let incoming = self.lane_of(row.key);
        for (lane, line) in self.lanes.iter().enumerate() {
            let Some((_, line)) = line else { continue };
            let span = if Some(lane) == incoming {
                Span::ToNode(lane as u16)
            } else {
                Span::Through(lane as u16, lane as u16)
            };
            segments.push(Segment { span, style: line.style, group: line.group });
        }
        let lane = incoming.unwrap_or_else(|| self.free_lane(&[]));
        let group = match self.lanes[lane].take() {
            Some((_, line)) => line.group,
            None => self.new_group(),
        };
        // Those of the lines that end in this row.
        let mut cut_lanes = Vec::new();
        for edge in &row.edges {
            let joined = match edge.end {
                EdgeEnd::Node(key) => self.lane_of(key).map(|lane| (lane, key)),
                EdgeEnd::Beyond => None,
            };
            let style = if edge.is_direct { Style::Direct } else { Style::Ancestor };
            if let Some((joined_lane, key)) = joined {
                let Some((_, line)) = self.lanes[joined_lane] else { continue };
                segments.push(Segment { span: Span::FromNode(joined_lane as u16), style, group: line.group });
                let joined_style = if line.style == Style::Direct { Style::Direct } else { style };
                self.lanes[joined_lane] = Some((key, Line { style: joined_style, group: line.group }));
                continue;
            }
            let is_own_free = self.lanes[lane].is_none() && !cut_lanes.contains(&lane);
            let (to, line_group) =
                if is_own_free { (lane, group) } else { (self.free_lane(&cut_lanes), self.new_group()) };
            let style = if edge.end == EdgeEnd::Beyond { Style::Cut } else { style };
            segments.push(Segment { span: Span::FromNode(to as u16), style, group: line_group });
            match edge.end {
                EdgeEnd::Node(key) => self.lanes[to] = Some((key, Line { style, group: line_group })),
                EdgeEnd::Beyond => cut_lanes.push(to),
            }
        }
        PlacedRow { lane: lane as u16, group, segments }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract() {
        super::super::contract::check(&Basic);
    }
}
