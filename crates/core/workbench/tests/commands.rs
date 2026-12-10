//! The workbench's commands, and what each says to show again.

mod fixture;

use fixture::Fixture;
use workbench::closing::AfterClosing;
use workbench::commands::{Applied, NewPanePlace, PaneCommand, TabCommand};
use workbench::geometry::Edge;
use workbench::opening::PanePlace;

#[test]
fn commands_say_what_to_show_again() {
    let mut fixture = Fixture::new();
    let new = |place| PaneCommand::New { kind: "terminal".into(), place };
    assert_eq!(fixture.apply(new(NewPanePlace::Beside(None))), Ok(Applied::Shown));
    let first = fixture.workbench.focused().unwrap();
    assert_eq!(fixture.apply(new(NewPanePlace::Beside(Some(first)))), Ok(Applied::Shown));
    let second = fixture.workbench.focused().unwrap();
    assert_eq!(fixture.apply(PaneCommand::Focus(first)), Ok(Applied::Focus));
    assert_eq!(fixture.apply(PaneCommand::Focus(first)), Ok(Applied::Nothing));
    assert_eq!(fixture.apply(PaneCommand::TogglePinned(second)), Ok(Applied::Shown));
    assert_eq!(fixture.apply(PaneCommand::Close(second)), Ok(Applied::Closed(AfterClosing::GoOn)));
    assert_eq!(fixture.names_in_front(), ["ter-1"]);
    let error = fixture.apply(PaneCommand::New { kind: "nonsense".into(), place: NewPanePlace::Beside(None) });
    assert!(error.unwrap_err().contains("'nonsense'"));
    assert_eq!(fixture.apply(TabCommand::NewWorkspace(0)), Ok(Applied::Shown));
    assert_eq!(fixture.apply(TabCommand::ReorderWorkspaces { group: 0, from: 1, to: 0 }), Ok(Applied::Tabs));
}

#[test]
fn a_new_pane_in_the_place_of_another_closes_it_and_takes_the_focus() {
    let mut fixture = Fixture::new();
    let first = fixture.open("terminal", PanePlace::Column(usize::MAX));
    fixture.open("text", PanePlace::Beside(first, Edge::Right));
    let place = NewPanePlace::Replacing(first);
    assert_eq!(fixture.apply(PaneCommand::New { kind: "diff".into(), place }), Ok(Applied::Shown));
    assert_eq!(fixture.names_in_front(), ["dif-1", "tex-1"]);
    let focused = fixture.workbench.focused().and_then(|key| fixture.workbench.pane(key));
    assert_eq!(focused.map(|pane| pane.name.as_str()), Some("dif-1"));
    assert!(!fixture.panels.running.contains(&first));
}
