//! Opening panes, workspaces, projects and the workshop.

use crate::arranging::{Arrival, Target};
use crate::geometry::Edge;
use crate::names::{automatic_pane_name, check_pane_name};
use crate::open::{OpenWorkspace, PaneIdentity, PaneKey, Workbench, WorkspaceGroup, WORKSHOP_KIND};
use crate::ports::{ClaimOutcome, ClaimTarget, PaneLaunch, WorkbenchPorts};
use crate::saved::{single_terminal, Layout, LooseWorkspace, Project, Session, Workspace};
use crate::tiling::{Bounds, Tile, Tiling};
use std::path::{Path, PathBuf};

/// Where a new pane goes in the workspace in front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PanePlace {
    /// At a column (clamped to the end): where no pane is cut from top to
    /// bottom.
    Column(usize),
    /// On a side of another pane.
    Beside(PaneKey, Edge),
    /// At a pane or a hole, as it arrives there.
    Arriving(Target, Arrival),
}

/// What a new pane is: its kind, what it is launched with, and its name if
/// it is given one.
#[derive(Debug, Clone, Copy)]
pub struct NewPane<'a> {
    pub kind: &'a str,
    pub arguments: &'a [String],
    pub name: Option<&'a str>,
    /// The folder it starts in; without one, the one of the project or the
    /// workspace it goes to.
    pub folder: Option<&'a str>,
}

impl<'a> NewPane<'a> {
    pub fn of_kind(kind: &'a str) -> Self {
        Self { kind, arguments: &[], name: None, folder: None }
    }
}

impl Workbench {
    /// Launches a panel, named as asked or `<kind>-<number>`, apart from
    /// the names `taken` in the workspace it goes to, and in its `folder` unless
    /// it has its own. It is in no workspace yet.
    pub(crate) fn launch_pane(
        &mut self,
        pane: NewPane<'_>,
        taken: &[String],
        folder: Option<PathBuf>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<PaneKey, String> {
        let is_taken = |name: &str| taken.iter().any(|other| other == name);
        let name = match pane.name {
            Some(name) => {
                check_pane_name(name, &ports.panels.kind_names(), is_taken)?;
                name.to_string()
            }
            None => automatic_pane_name(pane.kind, is_taken),
        };
        let key = self.last_key + 1;
        let folder = pane.folder.map(PathBuf::from).or(folder);
        let folder = folder.as_deref().and_then(Path::to_str);
        let launch = PaneLaunch { name: &name, kind: pane.kind, arguments: pane.arguments, folder };
        ports.panels.launch(key, launch)?;
        self.last_key = key;
        self.panes.insert(key, PaneIdentity { name, kind: pane.kind.to_string(), state: None });
        Ok(key)
    }

    /// Opens a pane in the workspace in front, at `place`, and gives it the
    /// focus; with none in front, in a new one.
    pub fn open_pane(
        &mut self,
        pane: NewPane<'_>,
        place: PanePlace,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<PaneKey, String> {
        // Launched first: if it cannot start, nothing else changes.
        let taken = self.names_in_front();
        let key = self.launch_pane(pane, &taken, self.folder_in_front(), ports)?;
        let workspace = self.front_workspace_or_new(ports);
        let placed = match place {
            PanePlace::Column(column) => {
                workspace.tiling.insert_column(key, column);
                true
            }
            PanePlace::Beside(target, edge) => workspace.tiling.insert_beside(key, target, edge),
            PanePlace::Arriving(target, arrival) => workspace.tiling.insert_at(key, target, arrival),
        };
        if !placed {
            workspace.tiling.insert_column(key, usize::MAX);
        }
        workspace.focus = Some(key);
        Ok(key)
    }

    /// The workspace in front, instead of the workshop; a new one if there
    /// is none.
    pub(crate) fn front_workspace_or_new(&mut self, ports: &mut WorkbenchPorts<'_>) -> &mut OpenWorkspace {
        self.close_workshop(ports);
        if self.front_workspace().is_none() {
            let group_index = match self.front_group() {
                Some(_) => self.front_group,
                None => self.loose_group(),
            };
            let (name, file) = self.new_workspace_name(group_index, ports);
            let group = &mut self.groups[group_index];
            let folder = self.start_folders.launch.clone().filter(|_| group.is_loose());
            group.workspaces.push(OpenWorkspace { file, folder, ..OpenWorkspace::new(&name, Tiling::default()) });
            group.front = group.workspaces.len() - 1;
            self.front_group = group_index;
        }
        self.front_workspace_mut().expect("a workspace in front")
    }

    /// Shows the workshop, launched with `arguments`, in place of the
    /// workspaces.
    pub fn open_workshop(&mut self, arguments: &[String], ports: &mut WorkbenchPorts<'_>) -> Result<(), String> {
        if self.workshop.is_some() {
            return Ok(());
        }
        let key = self.launch_pane(NewPane { arguments, ..NewPane::of_kind(WORKSHOP_KIND) }, &[], None, ports)?;
        self.workshop = Some(key);
        Ok(())
    }

    /// Launches the panes of a saved layout, starting in `folder`, and lays
    /// them out. Panes that
    /// cannot start are left out, and said why, and their neighbours take
    /// their place; a layout that does not cover the workspace once goes in
    /// columns. With them, the pane that had the focus.
    fn build_tiling(
        &mut self,
        layout: &Layout,
        folder: Option<&Path>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> (Tiling<PaneKey>, Option<PaneKey>) {
        let (mut tiles, mut gaps) = (Vec::new(), Vec::new());
        let mut taken: Vec<String> = Vec::new();
        let mut focus = None;
        for saved in layout.tiles() {
            let bounds = Bounds { left: saved.left, top: saved.top, right: saved.right, bottom: saved.bottom };
            let pane = &saved.pane;
            // A made-up name (`ter-3`) or a taken one gets a new one.
            let is_taken = |name: &str| taken.iter().any(|other| other == name);
            let name_is_free = check_pane_name(&pane.name, &ports.panels.kind_names(), is_taken).is_ok();
            let new_pane = NewPane { name: name_is_free.then_some(pane.name.as_str()), ..NewPane::of_kind(&pane.kind) };
            match self.launch_pane(new_pane, &taken, folder.map(Path::to_path_buf), ports) {
                Ok(key) => {
                    if let Some(id) = &saved.state {
                        self.refused_states |= !self.adopt_state(key, id, ports);
                    }
                    taken.extend(self.pane(key).map(|pane| pane.name.clone()));
                    if saved.focused {
                        focus = focus.or(Some(key));
                    }
                    tiles.push(Tile {
                        leaf: Some(key),
                        bounds,
                        pinned: saved.pinned.map(|[width, height]| (width, height)),
                    });
                }
                Err(error) => {
                    eprintln!("telier: leaving out pane '{}': {error}", pane.name);
                    gaps.push(bounds);
                }
            }
        }
        let keys: Vec<PaneKey> = tiles.iter().filter_map(|tile| tile.leaf).collect();
        tiles.extend(layout.holes().iter().map(|&[left, top, right, bottom]| Tile {
            leaf: None,
            bounds: Bounds { left, top, right, bottom },
            pinned: None,
        }));
        let tiling = Tiling::from_tiles(tiles, &gaps).unwrap_or_else(|| {
            eprintln!("telier: the panes of the layout do not cover the workspace once: they go in columns");
            let mut tiling = Tiling::default();
            for key in keys {
                tiling.insert_column(key, usize::MAX);
            }
            tiling
        });
        (tiling, focus)
    }

    /// Claims `target` for this window; when another window has it, asks
    /// that one to bring it to the front and says so.
    fn claim_or_send_away(
        target: &ClaimTarget,
        workspace: Option<&str>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<(), String> {
        match ports.claims.claim(target)? {
            ClaimOutcome::Claimed => Ok(()),
            ClaimOutcome::HeldBy(holder) => {
                ports.claims.bring_to_front_there(&holder, target, workspace);
                let what = match target {
                    ClaimTarget::Project(name) => format!("project '{name}'"),
                    ClaimTarget::LooseWorkspace(name) => format!("workspace '{name}'"),
                    ClaimTarget::PaneState(id) => format!("the state of pane '{id}'"),
                };
                Err(format!("{what} is open in another window: it is brought to the front there"))
            }
        }
    }

    /// Opens a workspace at the end of group `group_index`, and brings it
    /// to the front; a loose one keeps being saved in `file`, and its folder
    /// is the user's. Returns its index.
    pub fn open_workspace(
        &mut self,
        group_index: usize,
        workspace: Workspace,
        file: Option<String>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<usize, String> {
        self.open_loose(group_index, workspace.into(), file, ports)
    }

    /// The same, with its folder if it is loose and has one. In a project,
    /// its panes start where those of the project do.
    pub fn open_loose(
        &mut self,
        group_index: usize,
        LooseWorkspace { folder, named, workspace }: LooseWorkspace,
        file: Option<String>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> Result<usize, String> {
        if let Some(file) = &file {
            // Open here: it comes to the front.
            if let Some((found_group, found_workspace)) = self.find_loose_file(file) {
                self.switch_group(found_group, ports);
                self.switch_workspace(found_workspace, ports);
                return Ok(found_workspace);
            }
            Self::claim_or_send_away(&ClaimTarget::LooseWorkspace(file.clone()), None, ports)?;
        }
        let group = &self.groups[group_index];
        let folder = folder.or_else(|| self.start_folders.home.clone()).filter(|_| group.is_loose());
        let start_folder = group.first_root().map(Path::to_path_buf).or_else(|| folder.clone());
        // Without a layout, or with no pane that starts, it opens empty.
        let (tiling, focus) = match &workspace.layout {
            Some(layout) => self.build_tiling(layout, start_folder.as_deref(), ports),
            None => (Tiling::default(), None),
        };
        let group = &mut self.groups[group_index];
        let name = group.free_workspace_name(&workspace.name);
        let mut opened = OpenWorkspace { file, folder, named, ..OpenWorkspace::new(&name, tiling) };
        opened.focus = focus.or(opened.focus);
        group.workspaces.push(opened);
        let index = group.workspaces.len() - 1;
        group.front = index;
        self.close_workshop(ports);
        self.front_group = group_index;
        Ok(index)
    }

    /// A new loose workspace with a terminal, in front.
    pub fn new_loose_workspace(&mut self, ports: &mut WorkbenchPorts<'_>) -> Result<(), String> {
        let group = self.loose_group();
        self.new_workspace_in(group, ports)
    }

    /// A new workspace with a terminal at the end of group `group_index`,
    /// in front, named with the first number that is free. A loose one has
    /// its file from the start, so that closing it does not lose it.
    pub fn new_workspace_in(&mut self, group_index: usize, ports: &mut WorkbenchPorts<'_>) -> Result<(), String> {
        let (name, file) = self.new_workspace_name(group_index, ports);
        self.open_workspace(group_index, single_terminal(&name), file, ports).map(drop)
    }

    /// The name of a new workspace of group `group_index`, the first number
    /// that is free, and its file if it is loose: one that cannot be claimed
    /// is told, and it has none.
    fn new_workspace_name(&self, group_index: usize, ports: &mut WorkbenchPorts<'_>) -> (String, Option<String>) {
        let group = &self.groups[group_index];
        let mut number = group.workspaces.len() + 1;
        loop {
            let name = number.to_string();
            number += 1;
            if group.workspaces.iter().any(|workspace| workspace.name == name) {
                continue;
            }
            if !group.is_loose() {
                return (name, None);
            }
            match Self::claim_new_file(&name, ports) {
                Ok(true) => return (name.clone(), Some(name)),
                Ok(false) => {}
                Err(error) => {
                    eprintln!("telier: workspace '{name}' is not saved: {error}");
                    return (name, None);
                }
            }
        }
    }

    /// Takes the file of a loose workspace for a new one, if it is free.
    fn claim_new_file(name: &str, ports: &mut WorkbenchPorts<'_>) -> Result<bool, String> {
        if ports.claims.is_saved_workspace(name) {
            return Ok(false);
        }
        Ok(ports.claims.claim(&ClaimTarget::LooseWorkspace(name.to_string()))? == ClaimOutcome::Claimed)
    }

    /// Opens a project as a new tab, or brings it to the front if it is open.
    pub fn open_project(&mut self, project: Project, ports: &mut WorkbenchPorts<'_>) -> Result<(), String> {
        if let Some(group_index) = self.find_project(&project.name) {
            let group = &mut self.groups[group_index];
            if let Some(index) = project
                .active
                .as_ref()
                .and_then(|active| group.workspaces.iter().position(|workspace| &workspace.name == active))
            {
                group.front = index;
            }
            self.switch_group(group_index, ports);
            return Ok(());
        }
        let target = ClaimTarget::Project(project.name.clone());
        Self::claim_or_send_away(&target, project.active.as_deref(), ports)?;
        let without_workspaces = Project { workspaces: Vec::new(), ..project.clone() };
        self.groups.push(WorkspaceGroup { project: Some(without_workspaces), workspaces: Vec::new(), front: 0 });
        let group_index = self.groups.len() - 1;
        for workspace in project.workspaces {
            if let Err(error) = self.open_workspace(group_index, workspace, None, ports) {
                eprintln!("telier: {error}");
            }
        }
        let group = &mut self.groups[group_index];
        group.front = project
            .active
            .and_then(|active| group.workspaces.iter().position(|workspace| workspace.name == active))
            .unwrap_or(0);
        self.close_workshop(ports);
        self.front_group = group_index;
        Ok(())
    }

    /// Opens what was open in `session`, reading each project with
    /// `load_project`. Returns whether any tab opened.
    pub fn restore(
        &mut self,
        session: Session,
        load_project: impl Fn(&str) -> Result<Project, String>,
        ports: &mut WorkbenchPorts<'_>,
    ) -> bool {
        let mut opened = Vec::new();
        for saved_group in session.groups {
            match saved_group.project {
                Some(name) => match load_project(&name).and_then(|project| self.open_project(project, ports)) {
                    Ok(()) => opened.push(self.find_project(&name)),
                    Err(error) => {
                        eprintln!("telier: {error}");
                        opened.push(None);
                    }
                },
                None => {
                    let group_index = self.loose_group();
                    for saved in saved_group.workspaces {
                        if let Err(error) = self.open_loose(group_index, saved.workspace, saved.file, ports) {
                            eprintln!("telier: {error}");
                        }
                    }
                    let group = &mut self.groups[group_index];
                    group.front = saved_group.active.min(group.workspaces.len().saturating_sub(1));
                    opened.push(Some(group_index));
                }
            }
        }
        self.drop_empty_loose_group(ports);
        if self.groups.is_empty() {
            return false;
        }
        self.front_group = opened
            .get(session.current)
            .copied()
            .flatten()
            .filter(|&group_index| group_index < self.groups.len())
            .unwrap_or(0);
        true
    }
}
