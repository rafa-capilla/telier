//! Changing what is open, and showing it: what the window starts with,
//! opening, switching and closing projects, workspaces and panes.

use super::{App, Start};
use crate::placement::Placement;
use std::time::Instant;
use winit::event_loop::ActiveEventLoop;
use workbench::closing::AfterClosing;
use workbench::open::PaneKey;
use workbench::opening::{NewPane, PanePlace};
use workbench::saved::Project;

impl App {
    /// Opens what the window starts with.
    pub fn start(&mut self, start: Start) -> Result<(), String> {
        let restored = matches!(start, Start::Last);
        // It opens no file: the one it makes is to be written.
        let is_new = matches!(start, Start::Pane { .. });
        match start {
            Start::Last => {
                let session = workbench_files::load_session();
                let restored =
                    self.change(|workbench, ports| workbench.restore(session, workbench_files::load_project, ports));
                match restored {
                    true => self.remember_open_projects(),
                    false => self.change(|workbench, ports| workbench.open_workshop(&[], ports))?,
                }
            }
            Start::Pane { kind, arguments, name } => {
                let pane = NewPane { kind: &kind, arguments: &arguments, name: name.as_deref(), folder: None };
                self.change(|workbench, ports| workbench.open_pane(pane, PanePlace::Column(0), ports))?;
            }
            Start::Project(project) => self.open_project(project)?,
            Start::Workspace(workspace, file) => {
                self.change(|workbench, ports| {
                    let group = workbench.loose_group();
                    workbench.open_loose(group, workspace, file, ports)
                })?;
            }
        }
        if !is_new {
            self.autosave.take_files_as_written(&self.workbench);
        }
        self.autosave.take_session_as_written(&self.workbench);
        if restored && !self.workbench.refused_states() {
            self.autosave.session_is_ours = true;
        }
        self.refresh();
        Ok(())
    }

    /// Puts the projects open first among the recent ones, the one most to
    /// the right first.
    pub(super) fn remember_open_projects(&mut self) {
        let mut recent = workbench_files::load_recent();
        for group in self.workbench.groups() {
            if let Some(project) = &group.project {
                recent.touch(&project.name);
            }
        }
        workbench_files::save_recent(&recent);
    }

    /// Brings workspace `index` of the group in front to the front.
    pub(super) fn switch_workspace(&mut self, index: usize) {
        self.finish_renaming(true);
        if self.change(|workbench, ports| workbench.switch_workspace(index, ports)) {
            self.pointer.forget_drag();
            self.refresh();
        }
    }

    /// Brings group `index` to the front.
    pub(super) fn switch_group(&mut self, index: usize) {
        self.finish_renaming(true);
        if self.change(|workbench, ports| workbench.switch_group(index, ports)) {
            self.pointer.forget_drag();
            self.refresh();
        }
    }

    /// Opens a pane where `placement` says; one in a separate window gets
    /// it when the loop is next idle ([`Self::sync_separate_windows`]). A
    /// kind that is a dialog (`dialog` in its description, as the settings)
    /// is always the window's dialog, wherever it is asked for, and only
    /// one: if one of its kind is open, that one.
    pub fn open_pane(&mut self, pane: NewPane<'_>, placement: Placement) -> Result<PaneKey, String> {
        let placement = match self.panels.kinds().is_dialog(pane.kind) {
            true => {
                let dialog = self.workbench.dialog().map(|dialog| dialog.key);
                if let Some(key) =
                    dialog.filter(|&key| self.workbench.pane(key).is_some_and(|open| open.kind == pane.kind))
                {
                    return Ok(key);
                }
                Placement::Dialog
            }
            false => placement,
        };
        let key = match placement {
            Placement::Tiled(place) => self.change(|workbench, ports| workbench.open_pane(pane, place, ports))?,
            Placement::Floating(mode) => self.change(|workbench, ports| workbench.open_floating(pane, mode, ports))?,
            Placement::Window(tie) => self.change(|workbench, ports| workbench.open_separate(pane, tie, ports))?,
            Placement::Over(under) => self.change(|workbench, ports| workbench.open_over(pane, under, ports))?,
            Placement::Dialog => self.change(|workbench, ports| workbench.open_dialog(pane, ports))?,
        };
        self.refresh();
        Ok(key)
    }

    /// Shows the workshop, launched with `arguments`.
    pub(super) fn open_workshop(&mut self, arguments: &[String]) -> Result<(), String> {
        self.finish_renaming(true);
        self.change(|workbench, ports| workbench.open_workshop(arguments, ports))?;
        self.refresh();
        Ok(())
    }

    pub(super) fn open_project(&mut self, project: Project) -> Result<(), String> {
        let name = project.name.clone();
        // Before what is open is taken as written.
        self.autosave.write_now(&self.workbench);
        self.change(|workbench, ports| workbench.open_project(project, ports))?;
        let mut recent = workbench_files::load_recent();
        recent.touch(&name);
        workbench_files::save_recent(&recent);
        self.autosave.take_files_as_written(&self.workbench);
        self.refresh();
        Ok(())
    }

    /// Opens a saved workspace by name, in `group` or, without one, where
    /// a workspace from outside goes.
    pub(super) fn open_saved_workspace(&mut self, name: &str, group: Option<usize>) -> Result<(), String> {
        let (workspace, file) = workbench_files::load_workspace(name)?;
        self.change(|workbench, ports| {
            let group = group.unwrap_or_else(|| workbench.group_for_a_workspace());
            workbench.open_loose(group, workspace, file, ports)
        })?;
        self.refresh();
        Ok(())
    }

    /// Shows what is left after closing something, or ends.
    pub(super) fn after_closing(&mut self, after: AfterClosing, event_loop: &ActiveEventLoop) {
        match after {
            AfterClosing::GoOn => self.refresh(),
            AfterClosing::Exit => {
                self.cleanup();
                event_loop.exit();
            }
        }
    }

    pub(super) fn close_pane(&mut self, key: PaneKey, event_loop: &ActiveEventLoop) {
        self.text_areas.remove(&key);
        let after = self.change(|workbench, ports| workbench.close_pane(key, ports));
        self.after_closing(after, event_loop);
    }

    /// The panel of a pane went away by itself: its pane closes. If it was
    /// the workshop, with nothing else open, and it fell, it opens again
    /// instead of ending the host, unless it keeps falling.
    pub(super) fn panel_ended(&mut self, key: PaneKey, event_loop: &ActiveEventLoop) {
        let is_workshop = self.workbench.workshop() == Some(key);
        let has_fallen = is_workshop && self.panels.get_mut(key).is_some_and(|process| process.has_fallen());
        self.text_areas.remove(&key);
        let mut after = self.change(|workbench, ports| workbench.close_pane(key, ports));
        if has_fallen && after == AfterClosing::Exit {
            eprintln!("telier: the workshop fell");
            if !self.workshop_falls.fell(Instant::now()) {
                self.failure = Some("the workshop keeps falling".into());
            } else if let Err(error) = self.change(|workbench, ports| workbench.open_workshop(&[], ports)) {
                self.failure = Some(error);
            } else {
                after = AfterClosing::GoOn;
            }
        }
        self.after_closing(after, event_loop);
    }
}
