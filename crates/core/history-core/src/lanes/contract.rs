//! What any [`Lanes`] has to do, to test them all with the same: a piece
//! that does not pass it does not go in.

use super::{Lanes, PlacedRow, Span, Style};
use crate::model::{Commit, CommitId, Graph, NodeKey, Signature};
use crate::visible::{EdgeEnd, View, VisibleGraph};
use std::collections::{BTreeMap, BTreeSet};

/// A graph with these commits, each with its parents.
pub fn graph_of(commits: &[(&str, &[&str])], has_more: bool) -> Graph {
    let commits = commits.iter().map(|(id, parents)| commit(id, parents)).collect();
    let mut graph = Graph::default();
    graph.extend(commits, has_more);
    graph
}

pub fn commit(id: &str, parents: &[&str]) -> Commit {
    let signature = Signature { name: "Someone".into(), date: "2026-01-01 00:00".into() };
    Commit {
        id: CommitId::new(id),
        parents: parents.iter().map(|parent| CommitId::new(parent)).collect(),
        author: signature.clone(),
        committer: signature,
        subject: format!("subject {id}"),
    }
}

/// Numbers that look random and are the same every time.
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit.max(1)
    }
}

fn random_graph(random: &mut Random) -> Graph {
    let count = 1 + random.below(40);
    let commits = (0..count)
        .map(|index| {
            let parents: BTreeSet<usize> = (0..[0, 1, 1, 1, 1, 2, 2, 5][random.below(8)])
                // Some past the end: not loaded.
                .map(|_| index + 1 + random.below(8))
                .collect();
            let names: Vec<String> = parents.iter().map(usize::to_string).collect();
            commit(&index.to_string(), &names.iter().map(String::as_str).collect::<Vec<_>>())
        })
        .collect();
    let mut graph = Graph::default();
    graph.extend(commits, true);
    graph
}

/// Panics if `lanes` breaks the contract.
pub fn check(lanes: &dyn Lanes) {
    let fixed: [&[(&str, &[&str])]; 5] = [
        &[],
        &[("a", &[]), ("b", &[]), ("c", &[])],
        &[("o", &["a", "b", "c", "d"]), ("a", &["r"]), ("b", &["r"]), ("c", &["r"]), ("d", &["r"]), ("r", &[])],
        &[("a", &["gone"]), ("b", &["a", "gone"])],
        &[("m", &["a", "a"]), ("a", &[])],
    ];
    for commits in fixed {
        check_graph(lanes, &VisibleGraph::build(&graph_of(commits, false), &View::default()));
    }
    for seed in 0..3000 {
        let mut random = Random(seed);
        let graph = random_graph(&mut random);
        check_graph(lanes, &VisibleGraph::build(&graph, &View::default()));
        // Some hidden, by what their identifiers and subjects have.
        let mut view = View { filter: random.below(10).to_string(), ..View::default() };
        check_graph(lanes, &VisibleGraph::build(&graph, &view));
        view.filter.clear();
        let some = random.below(graph.entries().len());
        view.folded.insert(graph.entries()[some].commit.id.clone());
        check_graph(lanes, &VisibleGraph::build(&graph, &view));
    }
}

fn check_graph(lanes: &dyn Lanes, graph: &VisibleGraph) {
    let (mut whole, mut by_pages) = (Vec::new(), Vec::new());
    lanes.begin().extend(graph, &mut whole, usize::MAX);
    let mut placing = lanes.begin();
    for end in (0..graph.rows.len() + 3).step_by(3) {
        placing.extend(graph, &mut by_pages, end);
    }
    assert_eq!(whole, by_pages, "by pages, or twice, it is another");
    assert_eq!(whole.len(), graph.rows.len(), "a node for each row");
    check_lines(graph, &whole);
}

/// Follows every line from its node down: those that join go together, and
/// each has to end where its edge does.
fn check_lines(graph: &VisibleGraph, placed: &[PlacedRow]) {
    // What goes down each lane: the edges, by the row they come from.
    let mut live: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    let mut ends: Vec<(usize, EdgeEnd)> = Vec::new();
    for (index, (row, placed_row)) in graph.rows.iter().zip(placed).enumerate() {
        let mut next: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
        for segment in &placed_row.segments {
            match segment.span {
                Span::Through(from, to) => {
                    assert!(from != placed_row.lane, "a line goes over a node at row {index}");
                    let edges = live.remove(&from).unwrap_or_else(|| panic!("a line from nowhere at row {index}"));
                    next.entry(to).or_default().extend(edges);
                }
                Span::ToNode(from) => {
                    let edges = live.remove(&from).unwrap_or_else(|| panic!("a line from nowhere at row {index}"));
                    ends.extend(edges.into_iter().map(|source| (source, EdgeEnd::Node(row.key))));
                }
                Span::FromNode(_) if segment.style == Style::Cut => ends.push((index, EdgeEnd::Beyond)),
                Span::FromNode(to) => next.entry(to).or_default().push(index),
            }
        }
        assert!(live.is_empty(), "a line is lost at row {index}");
        live = next;
    }
    let shown: BTreeSet<NodeKey> = graph.rows.iter().map(|row| row.key).collect();
    let is_shown =
        |end: &EdgeEnd| matches!(end, EdgeEnd::Beyond) || matches!(end, EdgeEnd::Node(key) if shown.contains(key));
    let mut wanted: Vec<(usize, EdgeEnd)> = Vec::new();
    let mut open = Vec::new();
    for (index, row) in graph.rows.iter().enumerate() {
        for edge in &row.edges {
            // One to a row above, or to one that is not loaded, never ends.
            let is_above = graph.rows[..=index].iter().any(|above| edge.end == EdgeEnd::Node(above.key));
            if is_shown(&edge.end) && !is_above {
                wanted.push((index, edge.end));
            } else {
                open.push(index);
            }
        }
    }
    wanted.sort();
    ends.sort();
    assert_eq!(ends, wanted, "the lines are not the edges");
    let mut still_open: Vec<usize> = live.into_values().flatten().collect();
    still_open.sort_unstable();
    open.sort_unstable();
    assert_eq!(still_open, open, "the lines that go on are not the edges that do");
}
