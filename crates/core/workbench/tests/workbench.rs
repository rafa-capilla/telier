//! The workbench with fake ports in memory.

mod fixture;

use fixture::Fixture;

use workbench::arranging::{Arrival, Target};
use workbench::closing::AfterClosing;
use workbench::commands::PaneCommand;
use workbench::floating::FloatMode;
use workbench::geometry::Edge;
use workbench::open::PaneKey;
use workbench::opening::{NewPane, PanePlace};
use workbench::relocating::PaneLocation;
use workbench::saved::{Layout, PaneSpec, Project, Split, Workspace};
use workbench::separate_windows::{SeparatePane, WindowTie};
use workbench::snapshot::ToSave;

fn pane(kind: &str, name: &str) -> Layout {
    Layout::Pane { pane: PaneSpec { kind: kind.into(), name: name.into() } }
}

fn two_panes(name: &str) -> Workspace {
    Workspace {
        name: name.into(),
        layout: Some(Layout::Split {
            split: Split::Columns,
            sizes: vec![60.0, 40.0],
            children: vec![pane("terminal", "shell"), pane("diff", "changes")],
        }),
    }
}

#[test]
fn a_pane_opens_in_a_new_loose_workspace_when_there_is_none() {
    let mut fixture = Fixture::new();
    let first = fixture.open("terminal", PanePlace::Column(usize::MAX));
    let second = fixture.open("terminal", PanePlace::Beside(first, Edge::Bottom));
    assert_eq!(fixture.names_in_front(), ["ter-1", "ter-2"]);
    assert_eq!(fixture.workbench.focused(), Some(second));
    assert_eq!(fixture.workbench.front_group().unwrap().label(), "no project");
    assert_eq!(fixture.panels.running.len(), 2);
}

#[test]
fn a_pane_that_cannot_start_is_not_added() {
    let mut fixture = Fixture::new();
    let result = fixture
        .with_ports(|workbench, ports| workbench.open_pane(NewPane::of_kind("nonsense"), PanePlace::Column(0), ports));
    assert!(result.is_err());
    assert!(!fixture.workbench.has_panes());
    // Nor is a workspace made for it.
    assert!(fixture.workbench.groups().is_empty());
}

#[test]
fn a_workspace_stays_without_panes_and_closing_it_shows_the_workshop() {
    let mut fixture = Fixture::new();
    let key = fixture.open("terminal", PanePlace::Column(0));
    let after = fixture.with_ports(|workbench, ports| workbench.close_pane(key, ports));
    assert_eq!(after, AfterClosing::GoOn);
    let workspace = fixture.workbench.front_workspace().expect("the workspace stays");
    assert!(workspace.is_empty());
    assert_eq!(fixture.workbench.focused(), None);
    // Saved without a layout, and opened again empty.
    let session = fixture.workbench.session();
    assert_eq!(session.groups[0].workspaces[0].workspace.workspace.layout, None);
    let mut again = Fixture::new();
    assert!(again.with_ports(|workbench, ports| workbench.restore(session.clone(), |_| unreachable!(), ports)));
    assert_eq!(again.workbench.session(), session);
    let after = fixture.with_ports(|workbench, ports| workbench.close_workspace(0, 0, ports));
    assert_eq!(after, AfterClosing::GoOn);
    assert!(fixture.workbench.groups().is_empty());
    let workshop = fixture.workbench.workshop().expect("the workshop is shown");
    assert_eq!(fixture.workbench.focused(), Some(workshop));
    let after = fixture.with_ports(|workbench, ports| workbench.close_pane(workshop, ports));
    assert_eq!(after, AfterClosing::Exit);
    assert!(fixture.panels.running.is_empty());
}

#[test]
fn the_focus_goes_to_the_pane_that_takes_the_place() {
    let mut fixture = Fixture::new();
    let keys: Vec<PaneKey> = (0..3).map(|_| fixture.open("terminal", PanePlace::Column(usize::MAX))).collect();
    fixture.workbench.set_focus(keys[1]);
    fixture.with_ports(|workbench, ports| workbench.close_pane(keys[1], ports));
    assert_eq!(fixture.workbench.focused(), Some(keys[2]));
    assert!(fixture.workbench.focus_next(false));
    assert_eq!(fixture.workbench.focused(), Some(keys[0]));
}

#[test]
fn a_workspace_opens_with_its_names_also_taken_in_another() {
    let mut fixture = Fixture::new();
    let group = fixture.workbench.loose_group();
    fixture.with_ports(|workbench, ports| workbench.open_workspace(group, two_panes("dev"), None, ports)).unwrap();
    fixture.with_ports(|workbench, ports| workbench.open_workspace(group, two_panes("dev"), None, ports)).unwrap();
    let names: Vec<&str> =
        fixture.workbench.groups()[0].workspaces.iter().map(|workspace| workspace.name.as_str()).collect();
    assert_eq!(names, ["dev", "dev 2"]);
    assert_eq!(fixture.panels.launched_names, ["shell", "changes", "shell", "changes"]);
}

#[test]
fn a_project_open_in_another_window_is_sent_there() {
    let mut fixture = Fixture::new();
    fixture.claims.theirs.insert("project telier".into(), "/run/other.sock".into());
    let project = Project { name: "telier".into(), workspaces: vec![two_panes("dev")], ..Project::default() };
    let result = fixture.with_ports(|workbench, ports| workbench.open_project(project, ports));
    assert!(result.unwrap_err().contains("another window"));
    assert_eq!(fixture.claims.sent_away, [("/run/other.sock".to_string(), "project telier".to_string())]);
    assert!(!fixture.workbench.has_panes());
}

#[test]
fn a_project_is_saved_as_it_is_now_and_closing_it_lets_it_go() {
    let mut fixture = Fixture::new();
    let project = Project {
        name: "telier".into(),
        active: Some("review".into()),
        workspaces: vec![two_panes("dev"), two_panes("review")],
        ..Project::default()
    };
    fixture.with_ports(|workbench, ports| workbench.open_project(project, ports)).unwrap();
    assert_eq!(fixture.workbench.front_workspace().unwrap().name, "review");
    assert!(fixture.claims.mine.contains("project telier"));
    let Ok::<[ToSave; 1], _>([ToSave::Project(saved)]) = fixture.workbench.to_save().try_into() else {
        panic!("one project")
    };
    assert_eq!(saved.active.as_deref(), Some("review"));
    // Saved as tiles, in the same places.
    let tiles = |workspace: &Workspace| workspace.layout.as_ref().unwrap().tiles();
    assert_eq!(tiles(&saved.workspaces[0].clone().without_focus()), tiles(&two_panes("dev")));
    // With the one that has the focus, which is the first.
    let focused: Vec<bool> = tiles(&saved.workspaces[0]).iter().map(|tile| tile.focused).collect();
    assert_eq!(focused, [true, false]);
    let after = fixture.with_ports(|workbench, ports| workbench.close_group(0, ports));
    assert_eq!(after, AfterClosing::GoOn);
    assert!(fixture.claims.mine.is_empty());
    assert!(fixture.workbench.workshop().is_some());
}

#[test]
fn moving_a_pane_out_of_its_workspace_leaves_it_empty() {
    let mut fixture = Fixture::new();
    let group = fixture.workbench.loose_group();
    fixture.with_ports(|workbench, ports| workbench.open_workspace(group, two_panes("first"), None, ports)).unwrap();
    let alone = Workspace { name: "second".into(), layout: Some(pane("text", "notes")) };
    fixture.with_ports(|workbench, ports| workbench.open_workspace(group, alone, None, ports)).unwrap();
    let notes = fixture.workbench.resolve(":second:notes", None).unwrap();
    let shell = fixture.workbench.resolve(":first:shell", None).unwrap();
    fixture
        .with_ports(|workbench, ports| {
            workbench.move_pane(notes, Target::Pane(shell), Arrival::Beside(Edge::Top), ports)
        })
        .unwrap();
    let workspaces = &fixture.workbench.groups()[0].workspaces;
    assert_eq!(workspaces.len(), 2);
    assert!(workspaces[1].is_empty());
    let names: Vec<&str> =
        workspaces[0].tiling.leaves().iter().map(|key| fixture.workbench.pane(*key).unwrap().name.as_str()).collect();
    assert_eq!(names, ["notes", "changes", "shell"]);
    assert_eq!(workspaces[0].focus, Some(notes));
}

#[test]
fn renaming_a_loose_workspace_takes_its_file_along() {
    let mut fixture = Fixture::new();
    let group = fixture.workbench.loose_group();
    let opened = fixture.with_ports(|workbench, ports| {
        workbench.open_workspace(group, two_panes("notes"), Some("notes".into()), ports)
    });
    assert_eq!(opened, Ok(0));
    let old = fixture.with_ports(|workbench, ports| workbench.rename_front_workspace("ideas", ports));
    assert_eq!(old, Ok(Some("notes".to_string())));
    assert!(fixture.claims.mine.contains("workspace ideas"));
    assert!(!fixture.claims.mine.contains("workspace notes"));
    let Ok::<[ToSave; 1], _>([ToSave::LooseWorkspace(file, _)]) = fixture.workbench.to_save().try_into() else {
        panic!("one loose workspace")
    };
    assert_eq!(file, "ideas");
}

#[test]
fn a_session_opens_again() {
    let mut fixture = Fixture::new();
    let group = fixture.workbench.loose_group();
    fixture.with_ports(|workbench, ports| workbench.open_workspace(group, two_panes("dev"), None, ports)).unwrap();
    let session = fixture.workbench.session();
    let mut again = Fixture::new();
    let opened = again.with_ports(|workbench, ports| workbench.restore(session.clone(), |_| unreachable!(), ports));
    assert!(opened);
    assert_eq!(again.workbench.session(), session);
    let mut empty = Fixture::new();
    let opened = empty.with_ports(|workbench, ports| workbench.restore(Default::default(), |_| unreachable!(), ports));
    assert!(!opened);
}

#[test]
fn a_modal_pane_keeps_the_focus_until_it_closes() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(0));
    let modal = fixture.float("diff", FloatMode::Modal);
    assert_eq!(fixture.workbench.focused(), Some(modal));
    assert!(!fixture.workbench.set_focus(shell));
    assert!(!fixture.workbench.focus_next(false));
    fixture.with_ports(|workbench, ports| workbench.close_pane(modal, ports));
    assert_eq!(fixture.workbench.focused(), Some(shell));
    assert!(fixture.workbench.front_workspace().unwrap().floats.is_empty());
}

#[test]
fn a_modeless_pane_is_raised_by_the_focus_and_docks_into_the_tree() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(0));
    let first = fixture.float("text", FloatMode::Modeless);
    let second = fixture.float("text", FloatMode::Modeless);
    assert!(fixture.workbench.set_focus(shell));
    assert!(fixture.workbench.set_focus(first));
    let on_top = fixture.workbench.front_workspace().unwrap().floats.last().unwrap().key;
    assert_eq!(on_top, first);
    assert!(fixture
        .with_ports(|workbench, ports| workbench.move_pane(shell, Target::Pane(second), Arrival::Swap, ports))
        .is_err());
    fixture
        .with_ports(|workbench, ports| {
            workbench.move_pane(second, Target::Pane(shell), Arrival::Beside(Edge::Right), ports)
        })
        .unwrap();
    assert_eq!(fixture.names_in_front(), ["ter-1", "tex-2"]);
    assert!(!fixture.workbench.is_floating(second));
}

#[test]
fn a_pane_in_its_separate_window_stays_out_of_the_window_until_it_docks() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(0));
    let separate = fixture
        .with_ports(|workbench, ports| workbench.open_separate(NewPane::of_kind("text"), WindowTie::Attached, ports))
        .unwrap();
    assert_eq!(fixture.workbench.focused(), Some(shell));
    assert!(!fixture.workbench.set_focus(separate));
    assert!(!fixture.workbench.focus_next(false));
    let other = fixture.with_ports(|workbench, ports| workbench.new_workspace_in(0, ports));
    assert!(other.is_ok());
    assert_eq!(fixture.workbench.separate_panes(), [SeparatePane { key: separate, tie: WindowTie::Attached }]);
    fixture.with_ports(|workbench, ports| workbench.switch_workspace(0, ports));
    assert!(fixture
        .with_ports(|workbench, ports| workbench.move_pane(shell, Target::Pane(separate), Arrival::Swap, ports))
        .is_err());
    fixture
        .with_ports(|workbench, ports| {
            workbench.move_pane(separate, Target::Pane(shell), Arrival::Beside(Edge::Bottom), ports)
        })
        .unwrap();
    assert_eq!(fixture.names_in_front(), ["ter-1", "tex-1"]);
    assert!(fixture.workbench.separate_panes().is_empty());
}

#[test]
fn a_pane_goes_from_the_tree_to_float_to_its_window_detached_then_attached_and_back() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(0));
    let text = fixture.open("text", PanePlace::Column(1));
    let relocate =
        |fixture: &mut Fixture, to| fixture.with_ports(|workbench, ports| workbench.relocate(text, to, ports));
    assert!(!relocate(&mut fixture, PaneLocation::Tree));
    assert!(relocate(&mut fixture, PaneLocation::Floating));
    assert!(fixture.workbench.is_floating(text));
    assert_eq!(fixture.workbench.focused(), Some(text));
    assert!(relocate(&mut fixture, PaneLocation::Window(WindowTie::Detached)));
    assert_eq!(fixture.workbench.separate_panes(), [SeparatePane { key: text, tie: WindowTie::Detached }]);
    assert_eq!(fixture.workbench.focused(), Some(shell));
    // Its window attached to the main one, and still not in it.
    assert!(!relocate(&mut fixture, PaneLocation::Window(WindowTie::Detached)));
    assert!(relocate(&mut fixture, PaneLocation::Window(WindowTie::Attached)));
    assert_eq!(fixture.workbench.location(text), Some(PaneLocation::Window(WindowTie::Attached)));
    assert_eq!(fixture.workbench.focused(), Some(shell));
    assert!(relocate(&mut fixture, PaneLocation::Tree));
    assert_eq!(fixture.workbench.location(text), Some(PaneLocation::Tree));
    assert_eq!(fixture.names_in_front(), ["ter-1", "tex-1"]);
}

#[test]
fn a_pane_over_another_takes_its_place_and_gives_it_back_when_it_closes() {
    let mut fixture = Fixture::new();
    let shell = fixture.open("terminal", PanePlace::Column(0));
    let text = fixture.open("text", PanePlace::Column(1));
    let editor =
        fixture.with_ports(|workbench, ports| workbench.open_over(NewPane::of_kind("terminal"), text, ports)).unwrap();
    assert_eq!(fixture.names_in_front(), ["ter-1", "ter-2"]);
    assert_eq!(fixture.workbench.focused(), Some(editor));
    let saved = fixture.workbench.saved_workspace(fixture.workbench.front_workspace().unwrap());
    let tiles = saved.layout.unwrap().tiles();
    assert_eq!((tiles[1].pane.kind.as_str(), tiles[1].pane.name.as_str()), ("text", "tex-1"));
    fixture.with_ports(|workbench, ports| workbench.close_pane(editor, ports));
    assert_eq!(fixture.names_in_front(), ["ter-1", "tex-1"]);
    assert_eq!(fixture.workbench.focused(), Some(text));
    assert!(fixture.workbench.set_focus(shell));
}

#[test]
fn the_focus_comes_back_to_the_pane_that_had_it() {
    let mut fixture = Fixture::new();
    let keys: Vec<PaneKey> = (0..3).map(|_| fixture.open("terminal", PanePlace::Column(usize::MAX))).collect();
    for (index, key) in keys.into_iter().enumerate() {
        fixture.apply(PaneCommand::Focus(key)).unwrap();
        let session = fixture.workbench.session();
        let mut again = Fixture::new();
        assert!(again.with_ports(|workbench, ports| workbench.restore(session.clone(), |_| unreachable!(), ports)));
        let workspace = again.workbench.front_workspace().unwrap();
        assert_eq!(workspace.focus, Some(workspace.tiling.leaves()[index]));
        assert_eq!(again.workbench.session(), session);
    }
}

#[test]
fn a_floating_pane_with_the_focus_leaves_it_to_the_first() {
    let mut fixture = Fixture::new();
    fixture.open("terminal", PanePlace::Column(0));
    fixture.open("text", PanePlace::Column(usize::MAX));
    fixture.float("text", FloatMode::Modeless);
    let session = fixture.workbench.session();
    assert_eq!(session, session.clone().without_focus());
    let mut again = Fixture::new();
    again.with_ports(|workbench, ports| workbench.restore(session, |_| unreachable!(), ports));
    let workspace = again.workbench.front_workspace().unwrap();
    assert_eq!(workspace.focus, workspace.tiling.leaves().first().copied());
}
