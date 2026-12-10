//! What the host and the workshop load and save: the session, the recent
//! projects, projects and workspaces by name, a new project and the list
//! of what can be opened.

use crate::paths::{recent_path, session_path, unreadable_session_path, FileKind};
use crate::toml_files::{parse, to_toml, write_file};
use std::path::Path;
use workbench::choices::{rows, Row};
use workbench::names::{check_file_name as check_name, project_name_for as name_for};
use workbench::saved::{single_terminal, LooseWorkspace, Project, ProjectTemplate, Recent, Session, Workspace};

/// What was open last; nothing if there is no file or it cannot be read.
pub fn load_session() -> Session {
    let Some(text) = session_path().and_then(|path| std::fs::read_to_string(path).ok()) else {
        return Session::default();
    };
    parse(&text).unwrap_or_else(|error| {
        eprintln!("telier: ignoring the last session: {error}");
        // The next one takes its place.
        if let Some(kept) = unreadable_session_path() {
            match write_file(&kept, &text) {
                Ok(()) => eprintln!("telier: it is kept in {}", kept.display()),
                Err(error) => eprintln!("telier: {error}"),
            }
        }
        Session::default()
    })
}

pub fn load_recent() -> Recent {
    recent_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| parse(&text).ok())
        .unwrap_or_default()
}

pub fn save_recent(recent: &Recent) {
    let Some(path) = recent_path() else { return };
    if let Err(error) = to_toml(recent).and_then(|text| write_file(&path, &text)) {
        eprintln!("telier: cannot save the recent projects: {error}");
    }
}

pub fn load_project(name: &str) -> Result<Project, String> {
    FileKind::Project.load(name)
}

fn load_template(name: &str) -> Result<Workspace, String> {
    FileKind::WorkspaceTemplate.load(name).map(Workspace::without_states)
}

/// A workspace to open by name: a loose one, with the name of its file so
/// that it keeps being saved there, or else a template, which is not.
pub fn load_workspace(name: &str) -> Result<(LooseWorkspace, Option<String>), String> {
    if FileKind::Workspace.exists(name) {
        return Ok((FileKind::Workspace.load(name)?, Some(name.to_string())));
    }
    if FileKind::WorkspaceTemplate.exists(name) {
        return Ok((load_template(name)?.into(), None));
    }
    Err(format!("no workspace or template '{name}'"))
}

/// A new project from `dir`, named `name` or after the folder, with the
/// workspaces of `template` (or a single terminal).
pub fn new_project(folder: &Path, name: Option<&str>, template: Option<&str>) -> Result<Project, String> {
    let name = name.map_or_else(|| name_for(folder), str::to_string);
    check_name(&name)?;
    let workspaces = match template {
        Some(template_name) => {
            let template: ProjectTemplate = FileKind::ProjectTemplate.load(template_name)?;
            template
                .workspaces
                .iter()
                .map(|workspace_name| load_template(workspace_name))
                .collect::<Result<Vec<_>, _>>()?
        }
        None => vec![single_terminal("main")],
    };
    Ok(Project { name, roots: vec![folder.to_path_buf()], active: None, workspaces })
}

/// The project for a folder: the one that has it as a root, or a new one
/// named after it.
pub fn project_for(folder: &std::path::Path) -> Result<String, String> {
    let folder = system_folders::whole_path(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    for name in FileKind::Project.list() {
        if let Ok(project) = FileKind::Project.load::<Project>(&name) {
            if project.roots.contains(&folder) {
                return Ok(name);
            }
        }
    }
    let project = new_project(&folder, None, None)?;
    if FileKind::Project.exists(&project.name) {
        return Err(format!("there is already a project '{}' for another folder", project.name));
    }
    FileKind::Project.save(&project.name, &project)?;
    Ok(project.name)
}

/// The rows from what is on disk now.
pub fn load_choices() -> Vec<Row> {
    rows(
        &load_recent().projects,
        &FileKind::Project.list(),
        &FileKind::Workspace.list(),
        &FileKind::WorkspaceTemplate.list(),
    )
}
