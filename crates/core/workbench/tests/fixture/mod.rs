//! A workbench with fake ports in memory, for the tests: panels that
//! start (or not) and other windows that hold some claims.
#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap};
use workbench::commands::{Applied, Command};
use workbench::floating::FloatMode;
use workbench::geometry::Rect;
use workbench::open::{PaneKey, Workbench, WORKSHOP_KIND};
use workbench::opening::{NewPane, PanePlace};
use workbench::ports::{ClaimOutcome, ClaimTarget, PaneLaunch, PanelProcesses, WindowClaims, WorkbenchPorts};
use workbench::tiling::LayoutArea;

#[derive(Default)]
pub struct FakePanels {
    pub running: BTreeSet<PaneKey>,
    pub launched_names: Vec<String>,
    pub launched_folders: Vec<Option<String>>,
}

impl PanelProcesses for FakePanels {
    fn kind_names(&self) -> Vec<String> {
        ["terminal", "text", "diff", WORKSHOP_KIND].map(String::from).to_vec()
    }

    fn launch(&mut self, key: PaneKey, launch: PaneLaunch<'_>) -> Result<(), String> {
        if !self.kind_names().iter().any(|kind| kind == launch.kind) {
            return Err(format!("unknown panel kind '{}'", launch.kind));
        }
        self.running.insert(key);
        self.launched_folders.push(launch.folder.map(str::to_string));
        self.launched_names.push(launch.name.to_string());
        Ok(())
    }

    fn stop(&mut self, key: PaneKey) {
        self.running.remove(&key);
    }
}

#[derive(Default)]
pub struct FakeClaims {
    pub mine: BTreeSet<String>,
    /// What other windows hold, and where they are.
    pub theirs: HashMap<String, String>,
    /// The loose workspaces and templates that are saved.
    pub saved: BTreeSet<String>,
    pub sent_away: Vec<(String, String)>,
}

fn claim_name(target: &ClaimTarget) -> String {
    match target {
        ClaimTarget::Project(name) => format!("project {name}"),
        ClaimTarget::LooseWorkspace(name) => format!("workspace {name}"),
        ClaimTarget::PaneState(id) => format!("state {id}"),
    }
}

impl WindowClaims for FakeClaims {
    fn claim(&mut self, target: &ClaimTarget) -> Result<ClaimOutcome, String> {
        let name = claim_name(target);
        if let Some(holder) = self.theirs.get(&name) {
            return Ok(ClaimOutcome::HeldBy(holder.clone()));
        }
        self.mine.insert(name);
        Ok(ClaimOutcome::Claimed)
    }

    fn release(&mut self, target: &ClaimTarget) {
        self.mine.remove(&claim_name(target));
    }

    fn is_saved_workspace(&self, name: &str) -> bool {
        self.saved.contains(name)
    }

    fn bring_to_front_there(&mut self, holder: &str, target: &ClaimTarget, _workspace: Option<&str>) {
        self.sent_away.push((holder.to_string(), claim_name(target)));
    }
}

pub struct Fixture {
    pub workbench: Workbench,
    pub panels: FakePanels,
    pub claims: FakeClaims,
}

impl Fixture {
    pub fn new() -> Self {
        Self { workbench: Workbench::new(), panels: FakePanels::default(), claims: FakeClaims::default() }
    }

    /// Runs `change` on the workbench with the fake ports.
    pub fn with_ports<Output>(
        &mut self,
        change: impl FnOnce(&mut Workbench, &mut WorkbenchPorts<'_>) -> Output,
    ) -> Output {
        let mut ports = WorkbenchPorts { panels: &mut self.panels, claims: &mut self.claims };
        change(&mut self.workbench, &mut ports)
    }

    pub fn open(&mut self, kind: &str, place: PanePlace) -> PaneKey {
        self.with_ports(|workbench, ports| workbench.open_pane(NewPane::of_kind(kind), place, ports)).unwrap()
    }

    pub fn float(&mut self, kind: &str, mode: FloatMode) -> PaneKey {
        self.with_ports(|workbench, ports| workbench.open_floating(NewPane::of_kind(kind), mode, ports)).unwrap()
    }

    /// Does `command`, with the tiling in 800 × 600 pixels.
    pub fn apply(&mut self, command: impl Into<Command>) -> Result<Applied, String> {
        let room = LayoutArea { area: Rect { x: 0, y: 0, width: 800, height: 600 }, divider: 6, minimum: 40, snap: 8 };
        self.with_ports(|workbench, ports| workbench.apply(command.into(), room, ports))
    }

    pub fn names_in_front(&self) -> Vec<String> {
        let workspace = self.workbench.front_workspace().expect("a workspace in front");
        workspace.tiling.leaves().iter().map(|key| self.workbench.pane(*key).unwrap().name.clone()).collect()
    }
}
