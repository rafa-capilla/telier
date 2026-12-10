//! Where a pane is, for the outside: `project:workspace:pane`, with the
//! project empty for a loose workspace (`:notes:shell`). A pane's name is
//! its own only in its workspace; an address may leave out what it shares
//! with whoever uses it, as a path does: `shell` is in their workspace, and
//! `dev:shell` in their project.

use crate::names::automatic_pane_name;
use crate::open::{PaneKey, Workbench, WorkspacePlace};

/// An address as written, split in its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneAddress<'a> {
    /// The project: none to take it from where the address is used, `Some(None)`
    /// for the loose workspaces.
    pub project: Option<Option<&'a str>>,
    pub workspace: Option<&'a str>,
    pub pane: &'a str,
}

impl<'a> PaneAddress<'a> {
    pub fn parse(text: &'a str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(':').collect();
        let address = match parts.as_slice() {
            [pane] => PaneAddress { project: None, workspace: None, pane },
            [workspace, pane] => PaneAddress { project: None, workspace: Some(workspace), pane },
            [project, workspace, pane] => {
                let project = (!project.is_empty()).then_some(*project);
                PaneAddress { project: Some(project), workspace: Some(workspace), pane }
            }
            _ => return Err(format!("'{text}' is not a pane: pane, workspace:pane or project:workspace:pane")),
        };
        match address.pane.is_empty() || address.workspace.is_some_and(str::is_empty) {
            true => Err(format!("'{text}' is not a pane: a part is missing")),
            false => Ok(address),
        }
    }
}

impl Workbench {
    /// The pane at `address`, used from the workspace at `from`; without
    /// one, from the workspace in front.
    pub fn resolve(&self, address: &str, from: Option<WorkspacePlace>) -> Result<PaneKey, String> {
        let parsed = PaneAddress::parse(address)?;
        let from = from.or_else(|| Some((self.front_group, self.front_group()?.front)));
        let group = match parsed.project {
            None => from.map(|(group, _)| group),
            Some(Some(project)) => self.find_project(project),
            Some(None) => self.groups.iter().position(|group| group.project.is_none()),
        };
        let group = group.and_then(|index| Some((index, self.groups.get(index)?)));
        let place = match (group, parsed.workspace) {
            (Some((index, group)), Some(name)) => {
                group.workspaces.iter().position(|workspace| workspace.name == name).map(|found| (index, found))
            }
            (Some(_), None) => from,
            (None, _) => None,
        };
        let workspace = place.and_then(|place| self.workspace_at(place));
        let found = workspace.and_then(|workspace| {
            workspace.keys().into_iter().find(|&key| self.pane(key).is_some_and(|pane| pane.name == parsed.pane))
        });
        found.ok_or_else(|| format!("no pane '{address}'"))
    }

    /// The whole address of a pane in a workspace.
    pub fn address_of(&self, key: PaneKey) -> Option<String> {
        let (group, workspace) = self.locate(key)?;
        let group = &self.groups[group];
        let project = group.project.as_ref().map_or("", |project| project.name.as_str());
        let workspace = &group.workspaces[workspace].name;
        Some(format!("{project}:{workspace}:{}", self.pane(key)?.name))
    }

    /// The names of the panes of the workspace at `place`, but `but`.
    pub(crate) fn names_in(&self, place: Option<WorkspacePlace>, but: Option<PaneKey>) -> Vec<String> {
        let Some(workspace) = place.and_then(|place| self.workspace_at(place)) else { return Vec::new() };
        let keys = workspace.keys().into_iter().filter(|&key| Some(key) != but);
        keys.filter_map(|key| Some(self.pane(key)?.name.clone())).collect()
    }

    /// The names in the workspace in front.
    pub(crate) fn names_in_front(&self) -> Vec<String> {
        let front = self.front_group().map(|group| (self.front_group, group.front));
        self.names_in(front, None)
    }

    /// A pane that came to another workspace where its name is taken gets
    /// one made up.
    pub(crate) fn rename_if_taken(&mut self, key: PaneKey) {
        let others = self.names_in(self.locate(key), Some(key));
        let Some(pane) = self.panes.get(&key) else { return };
        if others.contains(&pane.name) {
            let name = automatic_pane_name(&pane.kind, |name| others.iter().any(|other| other == name));
            if let Some(pane) = self.panes.get_mut(&key) {
                pane.name = name;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_leaves_out_what_it_shares() {
        assert_eq!(PaneAddress::parse("shell"), Ok(PaneAddress { project: None, workspace: None, pane: "shell" }));
        assert_eq!(
            PaneAddress::parse("dev 2:shell"),
            Ok(PaneAddress { project: None, workspace: Some("dev 2"), pane: "shell" })
        );
        assert_eq!(
            PaneAddress::parse("telier:dev:shell"),
            Ok(PaneAddress { project: Some(Some("telier")), workspace: Some("dev"), pane: "shell" })
        );
        assert_eq!(
            PaneAddress::parse(":notes:shell"),
            Ok(PaneAddress { project: Some(None), workspace: Some("notes"), pane: "shell" })
        );
        for wrong in ["", "dev:", ":shell", "a:b:c:d", "::shell"] {
            assert!(PaneAddress::parse(wrong).is_err(), "{wrong}");
        }
    }
}
