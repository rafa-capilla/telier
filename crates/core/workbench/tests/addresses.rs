//! Panes by their address: a name is a pane's own only in its workspace.

mod fixture;

use fixture::Fixture;
use workbench::arranging::{Arrival, Target};
use workbench::geometry::Edge;
use workbench::saved::{Layout, PaneSpec, Project, Workspace};

fn one_pane(workspace: &str, kind: &str, name: &str) -> Workspace {
    let pane = PaneSpec { kind: kind.into(), name: name.into() };
    Workspace { name: workspace.into(), layout: Some(Layout::Pane { pane }) }
}

#[test]
fn an_address_is_read_from_where_it_is_used() {
    let mut fixture = Fixture::new();
    let project = Project {
        name: "telier".into(),
        workspaces: vec![one_pane("dev", "terminal", "shell"), one_pane("docs", "terminal", "shell")],
        ..Project::default()
    };
    fixture.with_ports(|workbench, ports| workbench.open_project(project, ports)).unwrap();
    let loose = fixture.workbench.loose_group();
    fixture
        .with_ports(|workbench, ports| workbench.open_workspace(loose, one_pane("notes", "text", "shell"), None, ports))
        .unwrap();
    let resolve = |address: &str, from| fixture.workbench.resolve(address, from).unwrap();
    let in_dev = resolve("telier:dev:shell", None);
    let in_docs = resolve("telier:docs:shell", None);
    let loose_shell = resolve(":notes:shell", None);
    assert_eq!([in_dev, in_docs, loose_shell].iter().collect::<std::collections::BTreeSet<_>>().len(), 3);
    // From a pane of dev: its workspace, then its project.
    let dev = fixture.workbench.locate(in_dev);
    assert_eq!(resolve("shell", dev), in_dev);
    assert_eq!(resolve("docs:shell", dev), in_docs);
    assert!(fixture.workbench.resolve("notes:shell", dev).is_err());
    assert_eq!(fixture.workbench.address_of(loose_shell).as_deref(), Some(":notes:shell"));
    assert_eq!(fixture.workbench.address_of(in_docs).as_deref(), Some("telier:docs:shell"));
}

#[test]
fn a_pane_moved_where_its_name_is_taken_gets_another() {
    let mut fixture = Fixture::new();
    let loose = fixture.workbench.loose_group();
    for name in ["first", "second"] {
        let workspace = one_pane(name, "terminal", "shell");
        fixture.with_ports(|workbench, ports| workbench.open_workspace(loose, workspace, None, ports)).unwrap();
    }
    let (first, second) = (
        fixture.workbench.resolve(":first:shell", None).unwrap(),
        fixture.workbench.resolve(":second:shell", None).unwrap(),
    );
    fixture
        .with_ports(|workbench, ports| {
            workbench.move_pane(second, Target::Pane(first), Arrival::Beside(Edge::Right), ports)
        })
        .unwrap();
    assert_eq!(fixture.workbench.address_of(first).as_deref(), Some(":first:shell"));
    assert_eq!(fixture.workbench.address_of(second).as_deref(), Some(":first:ter-1"));
}
