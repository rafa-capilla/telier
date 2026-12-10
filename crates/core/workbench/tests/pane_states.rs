//! What each pane had open: its identifier, with fake ports in memory.

mod fixture;

use fixture::Fixture;
use workbench::floating::FloatMode;
use workbench::open::PaneKey;
use workbench::opening::PanePlace;
use workbench::pane_states::is_state_id;
use workbench::relocating::PaneLocation;
use workbench::saved::{Layout, Project, Workspace};
use workbench::separate_windows::WindowTie;

const FIRST: &str = "0123456789abcdef0123456789abcdef";
const SECOND: &str = "fedcba9876543210fedcba9876543210";

fn with_state(fixture: &mut Fixture, id: &str) -> PaneKey {
    let key = fixture.open("text", PanePlace::Column(usize::MAX));
    assert!(fixture.with_ports(|workbench, ports| workbench.set_state_id(key, id, ports)));
    key
}

/// With a loose workspace that only the session has, with no panes.
fn without_file() -> Fixture {
    let mut fixture = Fixture::new();
    open_loose(&mut fixture, Workspace { name: "1".into(), layout: None }, None);
    fixture
}

fn two_with_state() -> (Fixture, PaneKey, PaneKey) {
    let mut fixture = without_file();
    let first = with_state(&mut fixture, FIRST);
    let second = with_state(&mut fixture, SECOND);
    (fixture, first, second)
}

fn saved(fixture: &Fixture) -> Workspace {
    fixture.workbench.saved_workspace(fixture.workbench.front_workspace().unwrap())
}

fn states(workspace: &Workspace) -> Vec<Option<String>> {
    workspace.layout.as_ref().map_or_else(Vec::new, Layout::tiles).into_iter().map(|tile| tile.state).collect()
}

fn open_loose(fixture: &mut Fixture, workspace: Workspace, file: Option<&str>) {
    fixture
        .with_ports(|workbench, ports| {
            let group = workbench.loose_group();
            workbench.open_workspace(group, workspace, file.map(str::to_string), ports)
        })
        .unwrap();
}

#[test]
fn identifiers() {
    assert!(is_state_id(FIRST));
    for wrong in ["", "../x", &FIRST[1..], &FIRST.to_uppercase()] {
        assert!(!is_state_id(wrong));
    }
}

#[test]
fn it_is_saved_with_its_pane_and_comes_back_to_it() {
    let (mut fixture, first, second) = two_with_state();
    fixture.with_ports(|workbench, ports| workbench.relocate(first, PaneLocation::Floating, ports));
    fixture.with_ports(|workbench, ports| workbench.relocate(first, PaneLocation::Tree, ports));
    assert_eq!(states(&saved(&fixture)), [Some(SECOND.to_string()), Some(FIRST.to_string())]);
    let session = fixture.workbench.session();
    let mut again = Fixture::new();
    again.with_ports(|workbench, ports| workbench.restore(session.clone(), |_| unreachable!(), ports));
    assert_eq!(states(&saved(&again)), states(&saved(&fixture)));
    assert!(!again.workbench.refused_states());
    assert!(fixture.workbench.state_id(second).is_some());
}

#[test]
fn another_window_or_pane_that_has_it_keeps_it() {
    let (fixture, ..) = two_with_state();
    let workspace = saved(&fixture);
    let mut other = Fixture::new();
    other.claims.theirs.insert(format!("state {FIRST}"), "/run/a.sock".into());
    open_loose(&mut other, workspace.clone(), None);
    assert_eq!(states(&saved(&other)), [None, Some(SECOND.to_string())]);
    assert!(other.workbench.refused_states());
    assert!(other.claims.sent_away.is_empty());
    // A copy of the workspace, in the same window.
    open_loose(&mut other, workspace, None);
    assert_eq!(states(&saved(&other)), [None, None]);
}

#[test]
fn a_wrong_identifier_or_a_pane_in_no_workspace_gets_none() {
    let mut fixture = without_file();
    let key = fixture.open("text", PanePlace::Column(0));
    assert!(!fixture.with_ports(|workbench, ports| workbench.set_state_id(key, "../x", ports)));
    fixture.with_ports(|workbench, ports| workbench.open_workshop(&[], ports)).unwrap();
    let workshop = fixture.workbench.workshop().unwrap();
    assert!(!fixture.with_ports(|workbench, ports| workbench.set_state_id(workshop, FIRST, ports)));
    assert!(fixture.claims.mine.is_empty());
}

#[test]
fn closing_a_pane_drops_its_own() {
    let (mut fixture, first, _) = two_with_state();
    fixture.with_ports(|workbench, ports| workbench.close_pane(first, ports));
    assert_eq!(fixture.workbench.take_dropped_states(), [FIRST]);
    assert!(fixture.workbench.take_dropped_states().is_empty());
    assert_eq!(fixture.claims.mine.iter().collect::<Vec<_>>(), [&format!("state {SECOND}")]);
}

#[test]
fn closing_a_workspace_drops_them_unless_it_has_a_file() {
    let (mut fixture, ..) = two_with_state();
    let workspace = saved(&fixture);
    fixture.with_ports(|workbench, ports| workbench.close_workspace(0, 0, ports));
    assert_eq!(fixture.workbench.take_dropped_states(), [FIRST, SECOND]);
    assert!(fixture.claims.mine.is_empty());

    let mut filed = Fixture::new();
    open_loose(&mut filed, workspace.clone(), Some("notes"));
    let float = filed.float("text", FloatMode::Modeless);
    let floating = "a".repeat(32);
    filed.with_ports(|workbench, ports| workbench.set_state_id(float, &floating, ports));
    filed.with_ports(|workbench, ports| workbench.close_workspace(0, 0, ports));
    // The floating pane is not in the file.
    assert_eq!(filed.workbench.take_dropped_states(), [floating]);
    assert!(filed.claims.mine.is_empty());
}

#[test]
fn closing_a_project_keeps_them_and_a_workspace_of_it_does_not() {
    let (fixture, ..) = two_with_state();
    let project = Project { name: "p".into(), workspaces: vec![saved(&fixture)], ..Project::default() };
    let mut window = Fixture::new();
    window.with_ports(|workbench, ports| workbench.open_project(project.clone(), ports)).unwrap();
    window.with_ports(|workbench, ports| workbench.close_group(0, ports));
    assert!(window.workbench.take_dropped_states().is_empty());
    assert!(window.claims.mine.is_empty());
    window.with_ports(|workbench, ports| workbench.open_project(project, ports)).unwrap();
    assert!(!window.workbench.refused_states());
    window.with_ports(|workbench, ports| workbench.close_workspace(0, 0, ports));
    assert_eq!(window.workbench.take_dropped_states(), [FIRST, SECOND]);
}

#[test]
fn what_is_not_saved_and_what_only_the_session_has() {
    let (mut fixture, first, _) = two_with_state();
    assert!(fixture.workbench.unsaved_states().is_empty());
    assert_eq!(fixture.workbench.states_of_the_session(), [FIRST, SECOND]);
    fixture.with_ports(|workbench, ports| workbench.relocate(first, PaneLocation::Window(WindowTie::Detached), ports));
    assert_eq!(fixture.workbench.unsaved_states(), [FIRST]);
    assert_eq!(fixture.workbench.states_of_the_session(), [SECOND]);
}

#[test]
fn a_template_has_none() {
    let (fixture, ..) = two_with_state();
    assert_eq!(states(&saved(&fixture).without_states()), [None, None]);
}

#[test]
fn what_nothing_saved_leads_to_at_the_end() {
    let (mut fixture, first, _) = two_with_state();
    fixture.with_ports(|workbench, ports| workbench.relocate(first, PaneLocation::Window(WindowTie::Detached), ports));
    let made = |ids: &[&str]| ids.iter().map(ToString::to_string).collect();
    // The session has the second.
    assert_eq!(fixture.workbench.states_left(true, &made(&[FIRST, SECOND])), [FIRST]);
    // Another window's session has what it had: only what was made here goes.
    assert_eq!(fixture.workbench.states_left(false, &made(&[SECOND])), [FIRST, SECOND]);
    assert_eq!(fixture.workbench.states_left(false, &made(&[])), [FIRST]);
}
