//! What there is to open, for the panels that ask: listing it, deleting what is
//! saved, and opening a folder as a project.

use super::App;
use crate::connections::ConnectionId;
use crate::project_folders::FolderFound;
use panel_protocol::{ChoiceKind, OpenChoice, PanePreview, SavedChoice, SavedWorkspace, ToPanel, WorkspacePreview};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use workbench::choices::{Choice, Row, TEMPLATE};
use workbench::saved::{LooseWorkspace, Project, Workspace};
use workbench_files::{FileKind, WorkspaceHome};

/// The rows that open something that is saved.
fn saved_choices(rows: Vec<Row>) -> Vec<OpenChoice> {
    rows.into_iter()
        .filter_map(|Row { tag, choice, .. }| {
            let (name, kind) = match choice {
                Choice::New | Choice::Folder => return None,
                Choice::Project(name) => (name, ChoiceKind::Project),
                Choice::Workspace(name) if tag == TEMPLATE => (name, ChoiceKind::Template),
                Choice::Workspace(name) => (name, ChoiceKind::Workspace),
            };
            Some(OpenChoice { name, kind })
        })
        .collect()
}

fn file_kind(kind: ChoiceKind) -> FileKind {
    match kind {
        ChoiceKind::Project => FileKind::Project,
        ChoiceKind::Workspace => FileKind::Workspace,
        ChoiceKind::Template => FileKind::WorkspaceTemplate,
    }
}

fn preview(workspace: &Workspace) -> WorkspacePreview {
    let tiles = workspace.layout.as_ref().map(workbench::saved::Layout::tiles).unwrap_or_default();
    let pane = |tile: workbench::saved::SavedTile| PanePreview {
        kind: tile.pane.kind,
        left: tile.left,
        top: tile.top,
        right: tile.right,
        bottom: tile.bottom,
    };
    WorkspacePreview { name: workspace.name.clone(), panes: tiles.into_iter().map(pane).collect() }
}

/// A folder as it is shown: with `~` for the home folder.
fn shown_folder(folder: &Path, home: &Path) -> String {
    match folder.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => Path::new("~").join(rest).to_string_lossy().into_owned(),
        Err(_) => folder.to_string_lossy().into_owned(),
    }
}

/// What there is in something saved; one whose file cannot be read is shown
/// with nothing in it.
fn with_contents(choice: OpenChoice) -> SavedChoice {
    let file = file_kind(choice.kind);
    let shown = |folder: &PathBuf| shown_folder(folder, &workbench_files::expand("~"));
    let (folder, workspaces) = match choice.kind {
        ChoiceKind::Project => match file.load::<Project>(&choice.name) {
            Ok(project) => (project.roots.first().map(shown), project.workspaces.iter().map(preview).collect()),
            Err(_) => (None, vec![]),
        },
        ChoiceKind::Workspace => match file.load::<LooseWorkspace>(&choice.name) {
            Ok(loose) => (
                loose.folder.as_ref().map_or(Some("~".into()), |folder| Some(shown(folder))),
                vec![preview(&loose.workspace)],
            ),
            Err(_) => (None, vec![]),
        },
        ChoiceKind::Template => (None, file.load::<Workspace>(&choice.name).iter().map(preview).collect()),
    };
    SavedChoice { choice, folder, workspaces }
}

impl App {
    /// Deletes something saved, and whoever asked is told how it went and
    /// what is left.
    pub(super) fn delete_choice(&self, connection: ConnectionId, request_id: Option<Value>, choice: &OpenChoice) {
        let deleted = workbench_files::delete(file_kind(choice.kind), &choice.name);
        self.tell_changed(connection, request_id, deleted, |error| ToPanel::ChoiceDeleted { error });
    }

    /// Moves a saved workspace, and whoever asked is told how it went and
    /// what there is then.
    pub(super) fn move_choice(
        &self,
        connection: ConnectionId,
        request_id: Option<Value>,
        SavedWorkspace { project, name }: SavedWorkspace,
        to: Option<&str>,
    ) {
        let moved = workbench_files::move_workspace(&WorkspaceHome { project, name }, to);
        self.tell_changed(connection, request_id, moved, |error| ToPanel::ChoiceMoved { error });
    }

    /// Tells whoever asked for a change how it went: a reply to a request,
    /// or else `message`.
    fn tell_changed(
        &self,
        connection: ConnectionId,
        request_id: Option<Value>,
        changed: Result<(), String>,
        message: impl FnOnce(Option<String>) -> ToPanel,
    ) {
        let is_changed = changed.is_ok();
        match &request_id {
            Some(request_id) => {
                self.panels.connections.reply(connection, request_id, changed.map(|()| json!({})));
            }
            None => drop(self.panels.connections.send(connection, &message(changed.err()))),
        }
        if is_changed {
            self.tell_choices(connection);
        }
    }

    pub(super) fn tell_choices(&self, connection: ConnectionId) {
        let choices = saved_choices(workbench_files::load_choices()).into_iter().map(with_contents).collect();
        self.panels.connections.send(connection, &ToPanel::Choices { choices, icons: self.panels.kinds().icons() });
    }

    /// The project of a folder was found, or it cannot be one: whoever asked
    /// is told, and it opens.
    pub(super) fn folder_found(&mut self, FolderFound { connection, request_id, project }: FolderFound) {
        let error = project.as_ref().err().cloned();
        match &request_id {
            Some(request_id) => {
                let answer = project.as_ref().map(|name| json!({ "project": name })).map_err(String::clone);
                self.panels.connections.reply(connection, request_id, answer);
            }
            None => drop(self.panels.connections.send(connection, &ToPanel::FolderTaken { error })),
        }
        let Ok(name) = project else { return };
        if let Err(error) = workbench_files::load_project(&name).and_then(|project| self.open_project(project)) {
            eprintln!("telier: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use workbench::choices::rows;

    #[test]
    fn a_folder_is_shown_from_home() {
        let shown = |folder: &str| shown_folder(Path::new(folder), Path::new("/home/a"));
        assert_eq!((shown("/home/a"), shown("/home/ab")), ("~".to_string(), "/home/ab".to_string()));
        assert_eq!(shown("/home/a/b"), Path::new("~").join("b").to_string_lossy());
    }

    #[test]
    fn a_workspace_written_by_hand_is_previewed_with_its_sides() {
        let pane = |name: &str| workbench::saved::Layout::Pane {
            pane: workbench::saved::PaneSpec { kind: "text".into(), name: name.into() },
        };
        let split = workbench::saved::Layout::Split {
            split: workbench::saved::Split::Columns,
            sizes: vec![],
            children: vec![pane("a"), pane("b")],
        };
        let previewed = preview(&Workspace { name: "main".into(), layout: Some(split) });
        let sides: Vec<_> = previewed.panes.iter().map(|pane| (pane.left, pane.right)).collect();
        assert_eq!(sides, [(0.0, 0.5), (0.5, 1.0)]);
    }

    #[test]
    fn what_is_saved_and_what_it_is() {
        let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let listed = rows(&names(&["b"]), &names(&["a", "b"]), &names(&["notes"]), &names(&["dev", "notes"]));
        let choice = |name: &str, kind| OpenChoice { name: name.into(), kind };
        assert_eq!(
            saved_choices(listed),
            [
                choice("b", ChoiceKind::Project),
                choice("a", ChoiceKind::Project),
                choice("notes", ChoiceKind::Workspace),
                choice("dev", ChoiceKind::Template),
            ]
        );
    }
}
