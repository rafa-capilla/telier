//! Moving a saved workspace between projects, or in and out of them: what
//! changes in each. Where they are kept is up to the adapters.

use crate::names::free_name;
use crate::saved::{LooseWorkspace, Project, Workspace};

impl Project {
    /// Takes a workspace out. If it was the one in front, the first is.
    pub fn take_workspace(&mut self, name: &str) -> Option<Workspace> {
        let index = self.workspaces.iter().position(|workspace| workspace.name == name)?;
        let taken = self.workspaces.remove(index);
        if self.active.as_deref() == Some(name) {
            self.active = self.workspaces.first().map(|workspace| workspace.name.clone());
        }
        Some(taken)
    }

    /// Puts a workspace last, with another name if one of them has its own.
    pub fn add_workspace(&mut self, workspace: Workspace) {
        let name = free_name(&workspace.name, |candidate| self.workspaces.iter().any(|other| other.name == candidate));
        self.workspaces.push(Workspace { name, ..workspace });
    }

    /// A workspace of this project as a loose one, whose panes go on
    /// starting where they did.
    pub fn loosened(&self, workspace: Workspace) -> LooseWorkspace {
        LooseWorkspace { folder: self.roots.first().cloned(), named: true, workspace }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(names: &[&str]) -> Project {
        let workspace = |name: &&str| Workspace { name: name.to_string(), layout: None };
        let workspaces = names.iter().map(workspace).collect();
        Project { name: "p".into(), roots: vec!["/p".into()], active: Some(names[0].into()), workspaces }
    }

    fn names(project: &Project) -> Vec<&str> {
        project.workspaces.iter().map(|workspace| workspace.name.as_str()).collect()
    }

    #[test]
    fn taking_one_out() {
        let mut from = project(&["main", "dev"]);
        assert_eq!(from.take_workspace("other"), None);
        let taken = from.take_workspace("main").unwrap();
        assert_eq!((names(&from), from.active.as_deref()), (vec!["dev"], Some("dev")));
        assert_eq!(from.loosened(taken).folder, Some("/p".into()));
        from.take_workspace("dev").unwrap();
        assert_eq!((names(&from), &from.active), (vec![], &None));
    }

    #[test]
    fn putting_one_in_keeps_the_names_apart() {
        let mut to = project(&["main"]);
        to.add_workspace(Workspace { name: "main".into(), layout: None });
        to.add_workspace(Workspace { name: "dev".into(), layout: None });
        assert_eq!((names(&to), to.active.as_deref()), (vec!["main", "main 2", "dev"], Some("main")));
    }
}
