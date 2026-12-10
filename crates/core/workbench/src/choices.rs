//! What there is to open, as the `workshop` panel and the host's menu show
//! it: New Workspace, opening a folder as a project, the projects (recent
//! first), the loose workspaces and the workspace templates.

/// What a row of the list opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    New,
    Folder,
    Project(String),
    Workspace(String),
}

/// A row: what it says, what it is (`project`, `no project`, `template`;
/// empty for the actions) and what it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub tag: &'static str,
    pub choice: Choice,
}

/// The tag of a project's row.
pub const PROJECT: &str = "project";
/// The tag of a loose workspace's row.
pub const NO_PROJECT: &str = "no project";
pub const TEMPLATE: &str = "template";

/// How many rows the actions take, at the top.
pub const ACTIONS: usize = 2;

fn row(label: &str, tag: &'static str, choice: Choice) -> Row {
    Row { label: label.to_string(), tag, choice }
}

/// The rows, from what there is: the actions, then the projects (the
/// recent ones first), the loose workspaces and the templates.
pub fn rows(recent: &[String], projects: &[String], loose: &[String], templates: &[String]) -> Vec<Row> {
    let mut out = vec![row("New Workspace", "", Choice::New), row("Open a folder as a project…", "", Choice::Folder)];
    let recent: Vec<&String> = recent.iter().filter(|name| projects.contains(name)).collect();
    let rest = projects.iter().filter(|project| !recent.contains(project));
    out.extend(
        recent.iter().copied().chain(rest).map(|project| row(project, PROJECT, Choice::Project(project.clone()))),
    );
    out.extend(loose.iter().map(|workspace| row(workspace, NO_PROJECT, Choice::Workspace(workspace.clone()))));
    out.extend(
        templates
            .iter()
            .filter(|template| !loose.contains(template))
            .map(|template| row(template, TEMPLATE, Choice::Workspace(template.clone()))),
    );
    out
}

/// The row `step` (±1) away from `at`, within the list.
pub fn next_item(rows: &[Row], at: usize, step: isize) -> usize {
    (at as isize + step).clamp(0, rows.len().saturating_sub(1) as isize) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn recent_projects_come_first_and_only_once() {
        let listed =
            rows(&strings(&["b", "gone"]), &strings(&["a", "b"]), &strings(&["notes"]), &strings(&["dev", "notes"]));
        let got: Vec<(&str, &str)> = listed.iter().map(|row| (row.label.as_str(), row.tag)).collect();
        assert_eq!(
            got,
            [
                ("New Workspace", ""),
                ("Open a folder as a project…", ""),
                ("b", PROJECT),
                ("a", PROJECT),
                ("notes", NO_PROJECT),
                ("dev", TEMPLATE)
            ]
        );
        assert_eq!(listed[4].choice, Choice::Workspace("notes".into()));
    }

    #[test]
    fn moving_stays_in_the_list() {
        let listed = rows(&[], &strings(&["a"]), &[], &[]);
        assert_eq!(next_item(&listed, 1, 1), 2);
        assert_eq!(next_item(&listed, 2, 1), 2);
        assert_eq!(next_item(&listed, 0, -1), 0);
    }
}
