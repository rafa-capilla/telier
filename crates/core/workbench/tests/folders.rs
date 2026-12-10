//! The folder each pane starts in.

mod fixture;

use fixture::Fixture;
use workbench::floating::FloatMode;
use workbench::opening::{NewPane, PanePlace};
use workbench::saved::{Layout, PaneSpec, Project, Workspace};
use workbench::separate_windows::WindowTie;
use workbench::start_folders::StartFolders;

fn project(roots: &[&str]) -> Project {
    let layout = Layout::Pane { pane: PaneSpec { kind: "terminal".into(), name: "shell".into() } };
    let workspace = Workspace { name: "main".into(), layout: Some(layout) };
    let roots = roots.iter().map(|root| root.into()).collect();
    Project { name: "dev".into(), roots, active: None, workspaces: vec![workspace] }
}

impl Fixture {
    fn open_project(&mut self, roots: &[&str]) {
        self.with_ports(|workbench, ports| workbench.open_project(project(roots), ports)).unwrap();
    }

    fn last_folder(&self) -> Option<&str> {
        self.panels.launched_folders.last().expect("a pane").as_deref()
    }
}

#[test]
fn the_panes_of_a_project_start_in_its_first_root() {
    let mut fixture = Fixture::new();
    fixture.open_project(&["/p/dev", "/p/other"]);
    // The one it opens with, and then each way to open another.
    assert_eq!(fixture.panels.launched_folders, [Some("/p/dev".to_string())]);
    let under = fixture.open("text", PanePlace::Column(0));
    assert_eq!(fixture.last_folder(), Some("/p/dev"));
    fixture.float("text", FloatMode::Modeless);
    assert_eq!(fixture.last_folder(), Some("/p/dev"));
    fixture
        .with_ports(|workbench, ports| workbench.open_separate(NewPane::of_kind("text"), WindowTie::Detached, ports))
        .unwrap();
    assert_eq!(fixture.last_folder(), Some("/p/dev"));
    fixture.with_ports(|workbench, ports| workbench.open_over(NewPane::of_kind("text"), under, ports)).unwrap();
    assert_eq!(fixture.last_folder(), Some("/p/dev"));
    fixture.with_ports(|workbench, ports| workbench.new_workspace_in(0, ports)).unwrap();
    assert_eq!(fixture.last_folder(), Some("/p/dev"));
    assert_eq!(fixture.panels.launched_folders.len(), 6);
}

#[test]
fn a_folder_of_its_own_comes_first() {
    let mut fixture = Fixture::new();
    fixture.open_project(&["/p/dev"]);
    let pane = NewPane { folder: Some("/else"), ..NewPane::of_kind("text") };
    fixture.with_ports(|workbench, ports| workbench.open_pane(pane, PanePlace::Column(0), ports)).unwrap();
    assert_eq!(fixture.last_folder(), Some("/else"));
}

#[test]
fn without_a_project_or_its_roots_a_pane_has_no_folder() {
    let mut fixture = Fixture::new();
    fixture.open("text", PanePlace::Column(0));
    assert_eq!(fixture.last_folder(), None);
    fixture.open_project(&[]);
    fixture.open("text", PanePlace::Column(0));
    assert_eq!(fixture.last_folder(), None);
    // The loose workspaces, next to a project.
    let mut fixture = Fixture::new();
    fixture.open_project(&["/p/dev"]);
    fixture.with_ports(|workbench, ports| workbench.new_loose_workspace(ports)).unwrap();
    assert_eq!(fixture.last_folder(), None);
}

fn fixture_with_folders() -> Fixture {
    let mut fixture = Fixture::new();
    let folders = StartFolders { home: Some("/home/me".into()), launch: Some("/launched".into()) };
    fixture.workbench.set_start_folders(folders);
    fixture
}

fn saved_folder(fixture: &Fixture) -> Option<std::path::PathBuf> {
    let session = fixture.workbench.session();
    session.groups.last().unwrap().workspaces.last().unwrap().workspace.folder.clone()
}

#[test]
fn a_new_loose_workspace_is_of_the_home_folder() {
    let mut fixture = fixture_with_folders();
    fixture.with_ports(|workbench, ports| workbench.new_loose_workspace(ports)).unwrap();
    fixture.open("text", PanePlace::Column(0));
    assert_eq!((fixture.last_folder(), saved_folder(&fixture)), (Some("/home/me"), Some("/home/me".into())));
}

#[test]
fn the_one_a_window_starts_with_is_of_where_it_was_launched() {
    let mut fixture = fixture_with_folders();
    fixture.open("text", PanePlace::Column(0));
    fixture.float("text", FloatMode::Modeless);
    assert_eq!((fixture.last_folder(), saved_folder(&fixture)), (Some("/launched"), Some("/launched".into())));
    // It comes back there, wherever the window is launched then.
    let session = fixture.workbench.session();
    let mut again = fixture_with_folders();
    again.workbench.set_start_folders(StartFolders { launch: Some("/else".into()), ..StartFolders::default() });
    again.with_ports(|workbench, ports| workbench.restore(session, |_| Err(String::new()), ports));
    assert_eq!(again.last_folder(), Some("/launched"));
}
