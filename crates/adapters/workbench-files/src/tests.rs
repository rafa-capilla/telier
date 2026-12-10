use crate::*;
use workbench::saved::{Layout, SessionGroup, SessionWorkspace, Split};
use workbench::saved::{Project, ProjectTemplate, Session, Workspace};

const DEV: &str = r#"
name = "dev"

[layout]
split = "columns"
sizes = [3, 2]

[[layout.children]]
pane = { type = "terminal", name = "shell" }

[[layout.children]]
split = "rows"
children = [
  { pane = { type = "diff", name = "diff" } },
  { pane = { type = "terminal", name = "logs" } },
]
"#;

#[test]
fn a_workspace_parses_and_round_trips() {
    let workspace: Workspace = parse(DEV).unwrap();
    assert_eq!(workspace.name, "dev");
    let names: Vec<&str> = workspace.layout.as_ref().unwrap().panes().iter().map(|pane| pane.name.as_str()).collect();
    assert_eq!(names, ["shell", "diff", "logs"]);
    let Some(Layout::Split { split, sizes, children }) = &workspace.layout else { panic!("a split") };
    assert_eq!((*split, sizes.as_slice(), children.len()), (Split::Columns, &[3.0, 2.0][..], 2));
    let back: Workspace = parse(&to_toml(&workspace).unwrap()).unwrap();
    assert_eq!(back, workspace);
}

#[test]
fn a_project_round_trips() {
    let project = Project {
        name: "telier".into(),
        roots: vec!["/p/telier".into()],
        active: Some("dev".into()),
        workspaces: vec![parse(DEV).unwrap(), Workspace { name: "empty".into(), layout: None }],
    };
    let back: Project = parse(&to_toml(&project).unwrap()).unwrap();
    assert_eq!(back, project);
    let template: ProjectTemplate = parse(r#"workspaces = ["dev", "review"]"#).unwrap();
    assert_eq!(template.workspaces, ["dev", "review"]);
}

#[test]
fn a_session_round_trips() {
    let session = Session {
        current: 1,
        groups: vec![
            SessionGroup { project: Some("telier".into()), ..Default::default() },
            SessionGroup {
                project: None,
                active: 1,
                workspaces: vec![
                    SessionWorkspace { file: None, workspace: parse::<Workspace>(DEV).unwrap().into() },
                    SessionWorkspace { file: Some("notes".into()), workspace: parse::<Workspace>(DEV).unwrap().into() },
                ],
            },
        ],
    };
    let back: Session = parse(&to_toml(&session).unwrap()).unwrap();
    assert_eq!(back, session);
    assert_eq!(parse::<Session>("").unwrap(), Session::default());
}

#[test]
fn bad_files() {
    assert!(parse::<Workspace>("layout = 3").is_err());
    assert!(parse::<Workspace>("name = \"x\"\n[layout]\nsplit = \"diagonal\"\nchildren = []\n").is_err());
    assert!(parse::<Workspace>("name = \"x\"\n[layout]\npane = { type = \"terminal\" }\n").is_err());
}
