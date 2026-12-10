//! Moving a saved workspace to another project, into one or out of it. What
//! a window has open does not move, neither the workspace nor the projects.

use crate::locks::{claim_unopened, Claim};
use crate::paths::FileKind;
use workbench::names::{check_file_name, free_name};
use workbench::saved::{LooseWorkspace, Project};

/// Where a saved workspace is: in a project, or loose, by its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceHome {
    pub project: Option<String>,
    pub name: String,
}

/// Something changed, not written yet, and held meanwhile.
struct Source {
    _claim: Claim,
    /// The project without it; a loose one leaves nothing.
    left: Option<Project>,
}

impl Source {
    fn take(from: &WorkspaceHome) -> Result<(Self, LooseWorkspace), String> {
        let Some(name) = &from.project else {
            let claim = claim_unopened(FileKind::Workspace, &from.name)?;
            return Ok((Self { _claim: claim, left: None }, FileKind::Workspace.load(&from.name)?));
        };
        let claim = claim_unopened(FileKind::Project, name)?;
        let mut project: Project = FileKind::Project.load(name)?;
        let workspace = project
            .take_workspace(&from.name)
            .ok_or_else(|| format!("there is no workspace '{}' in '{name}'", from.name))?;
        let moved = project.loosened(workspace);
        Ok((Self { _claim: claim, left: Some(project) }, moved))
    }

    /// Writes it without what was taken.
    fn finish(self, from: &WorkspaceHome) -> Result<(), String> {
        match (&from.project, &self.left) {
            (Some(name), Some(project)) => FileKind::Project.save(name, project).map(drop),
            _ => {
                let path = FileKind::Workspace.path(&from.name)?;
                std::fs::remove_file(&path).map_err(|error| format!("cannot remove {}: {error}", path.display()))
            }
        }
    }
}

fn put_in_project(name: &str, moved: LooseWorkspace) -> Result<(), String> {
    let _claim = claim_unopened(FileKind::Project, name)?;
    let mut project: Project = FileKind::Project.load(name)?;
    project.add_workspace(moved.workspace);
    FileKind::Project.save(name, &project).map(drop)
}

fn put_loose(mut moved: LooseWorkspace) -> Result<(), String> {
    check_file_name(&moved.workspace.name)?;
    // One just made may be open and have no file yet.
    let is_taken = |name: &str| {
        FileKind::Workspace.exists(name)
            || FileKind::WorkspaceTemplate.exists(name)
            || crate::locks::holder(FileKind::Workspace, name).is_some()
    };
    moved.workspace.name = free_name(&moved.workspace.name, is_taken);
    let _claim = claim_unopened(FileKind::Workspace, &moved.workspace.name)?;
    FileKind::Workspace.save(&moved.workspace.name, &moved).map(drop)
}

/// Moves a workspace to the project `to`, or out of any. It is written there
/// before it goes from where it was, so that it is never lost.
pub fn move_workspace(from: &WorkspaceHome, to: Option<&str>) -> Result<(), String> {
    if from.project.as_deref() == to {
        return Ok(());
    }
    let (source, moved) = Source::take(from)?;
    match to {
        Some(project) => put_in_project(project, moved)?,
        None => put_loose(moved)?,
    }
    source.finish(from)
}
