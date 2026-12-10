//! Names: of projects, workspaces and templates, which become file names,
//! and of panes, which the outside uses to reach them.

use std::path::Path;

/// Checks a name for a project, workspace or template: it becomes a file
/// name, so no slashes, no leading dot, and not empty.
pub fn check_file_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name.chars().all(|character| character.is_alphanumeric() || matches!(character, '-' | '_' | '.' | ' '));
    match valid {
        true => Ok(()),
        false => Err(format!("'{name}' is not a valid name: letters, digits, spaces, '-', '_' and '.'")),
    }
}

/// `name`, or `name 2`, `name 3`… if it is taken.
pub fn free_name(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut candidate = name.to_string();
    let mut number = 1;
    while is_taken(&candidate) {
        number += 1;
        candidate = format!("{name} {number}");
    }
    candidate
}

/// The name a project made from `folder` gets: the folder's.
pub fn project_name_for(folder: &Path) -> String {
    folder.file_name().map_or_else(|| "home".to_string(), |name| name.to_string_lossy().into_owned())
}

/// Checks a name given to a pane: lowercase letters, digits, `-` and `_`,
/// starting with a letter, not taken, and not shaped like the names the
/// workbench makes up (`ter-1`, for any of `kinds`), so that the two never
/// clash.
pub fn check_pane_name(name: &str, kinds: &[String], is_taken: impl Fn(&str) -> bool) -> Result<(), String> {
    let valid = name.len() <= 64
        && name.starts_with(|character: char| character.is_ascii_lowercase())
        && name.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-' || character == '_'
        });
    if !valid {
        return Err(format!(
            "'{name}' is not a valid pane name: lowercase letters, digits, '-' and '_', starting with a letter"
        ));
    }
    let made_up = name.rsplit_once('-').is_some_and(|(prefix, number)| {
        kinds.iter().any(|kind| name_prefix(kind) == prefix)
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
    });
    if made_up {
        return Err(format!("'{name}' looks like a name telier makes up: choose another"));
    }
    if is_taken(name) {
        return Err(format!("a pane named '{name}' already exists"));
    }
    Ok(())
}

/// What the made-up names of the panes of `kind` start with: its first three
/// letters. Two kinds may share them; the names still differ, by their number.
fn name_prefix(kind: &str) -> String {
    kind.chars().take(3).collect()
}

/// The name a pane of `kind` gets when it is given none: the start of its
/// kind and the lowest number not taken (`ter-1`).
pub fn automatic_pane_name(kind: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let prefix = name_prefix(kind);
    (1..).map(|number| format!("{prefix}-{number}")).find(|name| !is_taken(name)).expect("a free number")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert!(check_file_name("telier").is_ok());
        assert!(check_file_name("RyD 2").is_ok());
        for bad in ["", ".hidden", "a/b", "..", &"a".repeat(65)] {
            assert!(check_file_name(bad).is_err(), "{bad} should be rejected");
        }
        assert_eq!(project_name_for(Path::new("/home/u/projects/telier")), "telier");
    }

    #[test]
    fn automatic_pane_names_count_by_kind() {
        let taken = ["ter-1", "ter-3", "dif-1"];
        let is_taken = |name: &str| taken.contains(&name);
        assert_eq!(automatic_pane_name("terminal", is_taken), "ter-2");
        assert_eq!(automatic_pane_name("diff", is_taken), "dif-2");
        assert_eq!(automatic_pane_name("text", is_taken), "tex-1");
        // A kind with the same start goes on counting.
        assert_eq!(automatic_pane_name("terraform", is_taken), "ter-2");
    }

    #[test]
    fn pane_names() {
        let free = |_: &str| false;
        let kinds = ["text".to_string(), "terminal".to_string()];
        assert!(check_pane_name("results", &kinds, free).is_ok());
        assert!(check_pane_name("docs_2-b", &kinds, free).is_ok());
        assert!(check_pane_name("results", &kinds, |name| name == "results").is_err());
        for bad in ["", "Results", "2docs", "-x", "a b", "ñ", "tex-3", "ter-12", &"a".repeat(65)] {
            assert!(check_pane_name(bad, &kinds, free).is_err(), "{bad} should be rejected");
        }
        // Only the made-up shape is reserved.
        assert!(check_pane_name("tex-notes", &kinds, free).is_ok());
        assert!(check_pane_name("draft-3", &kinds, free).is_ok());
    }
}
