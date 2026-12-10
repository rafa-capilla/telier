//! Filters, folded merges and the main line.

use crate::lanes::contract::graph_of;
use crate::model::CommitId;
use crate::visible::*;

/// `m` merges `s` (two commits) into the line m-a-b-c.
fn merged() -> crate::model::Graph {
    graph_of(&[("m", &["a", "s"]), ("a", &["b"]), ("s", &["t"]), ("t", &["b"]), ("b", &["c"]), ("c", &[])], false)
}

fn shown(graph: &crate::model::Graph, view: &View) -> Vec<String> {
    let visible = VisibleGraph::build(graph, view);
    let name = |row: &VisibleRow| graph.entries()[row.place].commit.id.0.to_string();
    let end = |edge: &Edge| match edge.end {
        EdgeEnd::Beyond => "?".to_string(),
        EdgeEnd::Node(key) => {
            let id = graph.place(key).map_or("unloaded".into(), |place| graph.entries()[place].commit.id.0.clone());
            format!("{}{id}", if edge.is_direct { "-" } else { "~" })
        }
    };
    visible.rows.iter().map(|row| name(row) + &row.edges.iter().map(end).collect::<String>()).collect()
}

#[test]
fn everything() {
    assert_eq!(shown(&merged(), &View::default()), ["m-a-s", "a-b", "s-t", "t-b", "b-c", "c"]);
}

#[test]
fn a_filter_joins_with_the_nearest_shown() {
    let view = View { filter: "SUBJECT T".into(), ..View::default() };
    assert_eq!(shown(&merged(), &view), ["t"]);
    let graph = graph_of(&[("aa", &["b"]), ("b", &["ab"]), ("ab", &[])], false);
    assert_eq!(shown(&graph, &View { filter: "subject a".into(), ..View::default() }), ["aa~ab", "ab"]);
}

#[test]
fn hidden_towards_what_is_not_loaded() {
    let graph = graph_of(&[("aa", &["b"]), ("b", &["gone"])], true);
    assert_eq!(shown(&graph, &View { filter: "subject a".into(), ..View::default() }), ["aa?"]);
}

#[test]
fn a_folded_merge_hides_only_what_it_brought() {
    let view = View { folded: [CommitId::new("m")].into(), ..View::default() };
    assert_eq!(shown(&merged(), &view), ["m-a~b", "a-b", "b-c", "c"]);
    assert_eq!(VisibleGraph::build(&merged(), &view).rows[0].folded, 2);
}

#[test]
fn the_main_line() {
    let view = View { main_line: Some(CommitId::new("m")), ..View::default() };
    assert_eq!(shown(&merged(), &view), ["m-a~b", "a-b", "b-c", "c"]);
}

#[test]
fn growing_keeps_the_rows() {
    let whole = merged();
    let commits: Vec<_> = whole.entries().iter().map(|entry| entry.commit.clone()).collect();
    let (mut graph, mut visible) = (crate::model::Graph::default(), VisibleGraph::default());
    for page in commits.chunks(2) {
        graph.extend(page.to_vec(), true);
        assert!(visible.update(&graph, &View::default(), true));
    }
    assert_eq!(visible.rows, VisibleGraph::build(&whole, &View::default()).rows);
}
