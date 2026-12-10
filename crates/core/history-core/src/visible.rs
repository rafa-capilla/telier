//! What is shown of a graph: filters, folded merges and the main line.

use crate::model::{Commit, CommitId, Graph, NodeKey};
use std::collections::{BTreeMap, HashSet};

/// What to show of a graph.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// Only commits with this text in the subject or the author, or whose
    /// identifier starts with it.
    pub filter: String,
    /// The merges whose branch, the commits that only they brought, is
    /// hidden.
    pub folded: HashSet<CommitId>,
    /// Only this commit and its first parents, one after another.
    pub main_line: Option<CommitId>,
}

impl View {
    fn shows_all(&self) -> bool {
        self.filter.is_empty() && self.folded.is_empty() && self.main_line.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EdgeEnd {
    Node(NodeKey),
    /// Somewhere that is not loaded.
    Beyond,
}

/// From a commit to a parent, or, if that is hidden, to the first one shown
/// going from it by first parents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub end: EdgeEnd,
    pub is_direct: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRow {
    /// Its place among the entries of the graph.
    pub place: usize,
    pub key: NodeKey,
    /// Each to a different end.
    pub edges: Vec<Edge>,
    /// How many commits the merge hides, if it is folded.
    pub folded: usize,
}

#[derive(Debug, Clone, Default)]
pub struct VisibleGraph {
    pub rows: Vec<VisibleRow>,
}

impl VisibleGraph {
    /// Follows `graph`, which only grew since the last time with the same
    /// `view`. Returns whether the rows there were are still the same.
    pub fn update(&mut self, graph: &Graph, view: &View, is_same_view: bool) -> bool {
        if is_same_view && view.shows_all() {
            for place in self.rows.len()..graph.entries().len() {
                let entry = &graph.entries()[place];
                let mut row = VisibleRow { place, key: entry.key, edges: Vec::new(), folded: 0 };
                entry.parents.iter().for_each(|parent| add_edge(&mut row.edges, EdgeEnd::Node(*parent), true));
                self.rows.push(row);
            }
            return true;
        }
        *self = Self::build(graph, view);
        false
    }

    pub fn build(graph: &Graph, view: &View) -> Self {
        let (is_shown, folded) = shown_places(graph, view);
        let anchors = anchors(graph, &is_shown);
        let mut rows = Vec::new();
        for (place, entry) in graph.entries().iter().enumerate().filter(|(place, _)| is_shown[*place]) {
            let mut edges = Vec::new();
            for parent in &entry.parents {
                match graph.place(*parent) {
                    None => add_edge(&mut edges, EdgeEnd::Node(*parent), true),
                    Some(parent_place) => {
                        if let Some(end) = anchors[parent_place] {
                            add_edge(&mut edges, end, is_shown[parent_place]);
                        }
                    }
                }
            }
            let folded = folded.get(&place).copied().unwrap_or(0);
            rows.push(VisibleRow { place, key: entry.key, edges, folded });
        }
        Self { rows }
    }
}

fn add_edge(edges: &mut Vec<Edge>, end: EdgeEnd, is_direct: bool) {
    match edges.iter_mut().find(|edge| edge.end == end) {
        Some(edge) => edge.is_direct |= is_direct,
        None => edges.push(Edge { end, is_direct }),
    }
}

/// Where an edge to each place ends: there if it is shown, or else where its
/// first parent does.
fn anchors(graph: &Graph, is_shown: &[bool]) -> Vec<Option<EdgeEnd>> {
    let mut anchors = vec![None; is_shown.len()];
    // Parents go after their children.
    for (place, entry) in graph.entries().iter().enumerate().rev() {
        anchors[place] = if is_shown[place] {
            Some(EdgeEnd::Node(entry.key))
        } else {
            entry.parents.first().and_then(|parent| match graph.place(*parent) {
                Some(parent_place) => anchors[parent_place],
                None => Some(EdgeEnd::Beyond),
            })
        };
    }
    anchors
}

/// Which places are shown, and how many each folded merge hides.
fn shown_places(graph: &Graph, view: &View) -> (Vec<bool>, BTreeMap<usize, usize>) {
    let mut is_shown = vec![true; graph.entries().len()];
    if let Some(tip) = &view.main_line {
        is_shown.fill(false);
        let mut next = graph.key_of(tip).and_then(|key| graph.place(key));
        while let Some(place) = next {
            is_shown[place] = true;
            next = graph.entries()[place].parents.first().and_then(|parent| graph.place(*parent));
        }
    }
    let mut folded = BTreeMap::new();
    for merge in &view.folded {
        if let Some(place) = graph.key_of(merge).and_then(|key| graph.place(key)) {
            let brought = brought_by(graph, place);
            folded.insert(place, brought.len());
            brought.into_iter().for_each(|place| is_shown[place] = false);
        }
    }
    let wanted = view.filter.to_lowercase();
    if !wanted.is_empty() {
        for (place, entry) in graph.entries().iter().enumerate() {
            is_shown[place] = is_shown[place] && matches(&entry.commit, &wanted);
        }
    }
    (is_shown, folded)
}

/// `wanted` is in lower case.
fn matches(commit: &Commit, wanted: &str) -> bool {
    commit.id.0.starts_with(wanted)
        || commit.subject.to_lowercase().contains(wanted)
        || commit.author.name.to_lowercase().contains(wanted)
}

/// The commits reached from a merge by its other parents and not by the
/// first one, as far as they are loaded.
fn brought_by(graph: &Graph, merge: usize) -> Vec<usize> {
    let parents = &graph.entries()[merge].parents;
    // Those to visit, in order: whether the first parent reaches them.
    let mut pending: BTreeMap<usize, bool> = BTreeMap::new();
    for (index, parent) in parents.iter().enumerate() {
        if let Some(place) = graph.place(*parent) {
            *pending.entry(place).or_insert(false) |= index == 0;
        }
    }
    let mut brought = Vec::new();
    while pending.values().any(|by_first| !by_first) {
        let Some((place, by_first)) = pending.pop_first() else { break };
        if !by_first {
            brought.push(place);
        }
        for parent in &graph.entries()[place].parents {
            if let Some(parent_place) = graph.place(*parent) {
                *pending.entry(parent_place).or_insert(false) |= by_first;
            }
        }
    }
    brought
}
