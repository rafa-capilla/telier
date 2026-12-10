//! New loose workspaces, which have their file from the start.

mod fixture;

use fixture::Fixture;
use workbench::commands::{Command, TabCommand};
use workbench::opening::PanePlace;
use workbench::snapshot::ToSave;

fn new_one(fixture: &mut Fixture) -> (String, Option<String>) {
    fixture.with_ports(|workbench, ports| workbench.new_loose_workspace(ports)).unwrap();
    let workspace = fixture.workbench.front_workspace().unwrap();
    (workspace.name.clone(), workspace.file.clone())
}

#[test]
fn a_new_loose_workspace_is_saved() {
    let mut fixture = Fixture::new();
    assert_eq!(new_one(&mut fixture), ("1".into(), Some("1".into())));
    assert!(matches!(&fixture.workbench.to_save()[..], [ToSave::LooseWorkspace(file, _)] if file == "1"));
    fixture.with_ports(|workbench, ports| workbench.close_workspace(0, 0, ports));
    assert!(!fixture.claims.mine.contains("workspace 1"));
}

#[test]
fn it_does_not_take_the_name_of_another() {
    let mut fixture = Fixture::new();
    fixture.claims.saved.insert("1".into());
    fixture.claims.theirs.insert("workspace 2".into(), "/run/b.sock".into());
    assert_eq!(new_one(&mut fixture).0, "3");
    assert_eq!(new_one(&mut fixture).0, "4");
    assert!(fixture.claims.sent_away.is_empty());
}

#[test]
fn renaming_it_does_not_write_over_a_saved_one() {
    let mut fixture = Fixture::new();
    new_one(&mut fixture);
    fixture.claims.saved.insert("notes".into());
    let renamed = |fixture: &mut Fixture, name: &str| {
        fixture.with_ports(|workbench, ports| workbench.rename_front_workspace(name, ports))
    };
    assert!(renamed(&mut fixture, "notes").is_err());
    assert_eq!(renamed(&mut fixture, "ideas"), Ok(Some("1".into())));
}

#[test]
fn the_one_a_pane_makes_is_saved_too() {
    let mut fixture = Fixture::new();
    fixture.claims.saved.insert("1".into());
    fixture.open("text", PanePlace::Column(0));
    let workspace = fixture.workbench.front_workspace().unwrap();
    assert_eq!((workspace.name.as_str(), workspace.file.as_deref()), ("2", Some("2")));
}

#[test]
fn closing_it_asks_until_it_is_named() {
    let mut fixture = Fixture::new();
    new_one(&mut fixture);
    new_one(&mut fixture);
    let closing_all = Command::Tabs(TabCommand::CloseGroup(0));
    assert_eq!(fixture.workbench.unnamed_closed_by(&closing_all), [(0, 0), (0, 1)]);
    fixture.with_ports(|workbench, ports| workbench.rename_front_workspace("ideas", ports)).unwrap();
    assert!(fixture.workbench.front_workspace().unwrap().named);
    assert_eq!(fixture.workbench.unnamed_closed_by(&closing_all), [(0, 0)]);
    let forgotten = fixture.with_ports(|workbench, ports| workbench.forget_file((0, 0), ports));
    assert_eq!(forgotten.as_deref(), Some("1"));
    assert!(!fixture.claims.mine.contains("workspace 1"));
    assert!(fixture.workbench.unnamed_closed_by(&closing_all).is_empty());
    assert!(
        matches!(&fixture.workbench.to_save()[..], [ToSave::LooseWorkspace(file, saved)] if file == "ideas" && saved.named)
    );
}
