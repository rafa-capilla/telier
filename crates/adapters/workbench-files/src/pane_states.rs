//! What each pane had open, a file per pane, in a folder only the user can
//! read: there may be private addresses in it.

use crate::locks::Claimed;
use crate::paths::FileKind;
use crate::toml_files::parse;
use std::hash::{BuildHasher, RandomState};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use workbench::pane_states::is_state_id;
use workbench::saved::{Project, Session, Workspace};

fn folder() -> Result<PathBuf, String> {
    Ok(system_folders::state_folder().ok_or("no home folder")?.join("panes"))
}

fn path_in(folder: &Path, id: &str) -> Result<PathBuf, String> {
    match is_state_id(id) {
        true => Ok(folder.join(id)),
        false => Err(format!("'{id}' is not the identifier of a pane")),
    }
}

/// A new identifier, unlike any other.
pub fn new_state_id() -> String {
    // The keys of each are random.
    let half = || RandomState::new().hash_one((std::process::id(), std::time::SystemTime::now()));
    format!("{:016x}{:016x}", half(), half())
}

/// What the pane of `id` had open, if it had something.
pub fn load_state(id: &str) -> Result<Option<String>, String> {
    load_in(&folder()?, id)
}

pub fn save_state(id: &str, state: &str) -> Result<(), String> {
    save_in(&folder()?, id, state)
}

pub fn remove_state(id: &str) -> Result<(), String> {
    remove_in(&folder()?, id)
}

/// Removes what panes had open that nothing leads to any more, as when the
/// host ended badly: no session, project or workspace names it and no
/// window has it. If any of those cannot be read or understood, or the
/// session has nothing, nothing.
pub fn remove_lost_states(socket: &Path) -> Result<(), String> {
    let session = crate::paths::session_path().and_then(|path| std::fs::read_to_string(path).ok());
    // Usual, and nothing to tell.
    if session.is_some_and(|text| has_nothing(&text)) {
        return Ok(());
    }
    let mut files: Vec<(PathBuf, Check)> =
        crate::paths::session_path().into_iter().map(|path| (path, check_session as Check)).collect();
    // What it names can still be recovered by hand.
    files.extend(crate::paths::unreadable_session_path().map(|path| (path, unchecked as Check)));
    for (kind, check) in [(FileKind::Project, check_project as Check), (FileKind::Workspace, check_workspace as Check)]
    {
        let folder = kind.folder().ok_or("no home folder")?;
        files.extend(folder_entries(&folder)?.into_iter().map(|path| {
            let is_one = path.extension().is_some_and(|extension| extension == "toml");
            (path, if is_one { check } else { unchecked })
        }));
    }
    let mut named = String::new();
    for (file, check) in files {
        match std::fs::read_to_string(&file) {
            Ok(text) => {
                check(&text).map_err(|error| format!("{}: {error}", file.display()))?;
                named.push_str(&text);
            }
            Err(error) if error.kind() == ErrorKind::NotFound && !file.is_symlink() => {}
            Err(error) => return Err(format!("cannot read {}: {error}", file.display())),
        }
    }
    let claim = |id: &str| match crate::locks::claim_state(id, socket) {
        Ok(Claimed::Mine(claim)) => Some(claim),
        _ => None,
    };
    remove_lost_in(&folder()?, &named, claim)
}

/// Whether a file is whole, so that what it does not name is lost.
type Check = fn(&str) -> Result<(), String>;

/// Whether a session is whole and nothing was open in it.
fn has_nothing(text: &str) -> bool {
    parse::<Session>(text).is_ok_and(|session| session.groups.is_empty())
}

fn check_session(text: &str) -> Result<(), String> {
    parse::<Session>(text).map(drop)
}

fn check_project(text: &str) -> Result<(), String> {
    parse::<Project>(text).map(drop)
}

fn check_workspace(text: &str) -> Result<(), String> {
    parse::<Workspace>(text).map(drop)
}

fn unchecked(_text: &str) -> Result<(), String> {
    Ok(())
}

fn folder_entries(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let failed = |error: std::io::Error| format!("cannot read {}: {error}", folder.display());
    match std::fs::read_dir(folder) {
        Ok(entries) => entries.map(|entry| entry.map(|entry| entry.path()).map_err(failed)).collect(),
        Err(error) if error.kind() == ErrorKind::NotFound && !folder.is_symlink() => Ok(Vec::new()),
        Err(error) => Err(failed(error)),
    }
}

/// Removes from `folder` what is not `named`, if it can be claimed.
fn remove_lost_in<Claim>(folder: &Path, named: &str, claim: impl Fn(&str) -> Option<Claim>) -> Result<(), String> {
    for path in folder_entries(folder)? {
        // With `.new`, one that was not finished.
        let Some(id) = path.file_stem().and_then(|name| name.to_str()).filter(|id| is_state_id(id)) else { continue };
        let is_unfinished = path.extension().is_some();
        if named.contains(id) && !is_unfinished {
            continue;
        }
        // Held while it is removed, so that no window takes it.
        let Some(_claim) = claim(id) else { continue };
        std::fs::remove_file(&path).map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
    }
    Ok(())
}

fn load_in(folder: &Path, id: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path_in(folder, id)?) {
        Ok(state) => Ok(Some(state)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read what pane {id} had open: {error}")),
    }
}

fn save_in(folder: &Path, id: &str, state: &str) -> Result<(), String> {
    let path = path_in(folder, id)?;
    // Whole or as it was, however the process ends.
    let unfinished = path.with_extension("new");
    system_folders::make_private_folder(folder)
        .and_then(|_| std::fs::write(&unfinished, state))
        .and_then(|_| std::fs::rename(&unfinished, &path))
        .map_err(|error| format!("cannot keep what pane {id} has open: {error}"))
}

fn remove_in(folder: &Path, id: &str) -> Result<(), String> {
    match std::fs::remove_file(path_in(folder, id)?) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("cannot remove what pane {id} had open: {error}"))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_replaced_and_removed() {
        let folder = std::env::temp_dir().join(format!("telier-test-{}", new_state_id()));
        let (id, other) = (new_state_id(), new_state_id());
        assert!(is_state_id(&id) && id != other);
        assert_eq!(load_in(&folder, &id), Ok(None));
        save_in(&folder, &id, "first").unwrap();
        save_in(&folder, &id, "second").unwrap();
        assert_eq!(load_in(&folder, &id), Ok(Some("second".into())));
        assert_eq!(load_in(&folder, &other), Ok(None));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        remove_in(&folder, &id).unwrap();
        remove_in(&folder, &id).unwrap();
        assert_eq!(load_in(&folder, &id), Ok(None));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn what_nothing_leads_to_is_removed() {
        let folder = std::env::temp_dir().join(format!("telier-test-{}", new_state_id()));
        let [named, held, lost] = std::array::from_fn(|_| new_state_id());
        assert_eq!(remove_lost_in(&folder, "", |_| Some(())), Ok(()));
        for id in [&named, &held, &lost] {
            save_in(&folder, id, "state").unwrap();
        }
        let unfinished = folder.join(format!("{named}.new"));
        std::fs::write(&unfinished, "").unwrap();
        std::fs::write(folder.join("something else"), "").unwrap();
        remove_lost_in(&folder, &format!("state = \"{named}\""), |id| (id != held).then_some(())).unwrap();
        let mut left: Vec<String> = folder_entries(&folder)
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into())
            .collect();
        left.sort();
        let mut expected = vec![named, held, "something else".to_string()];
        expected.sort();
        assert_eq!(left, expected);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_file_that_is_not_whole_is_told() {
        let group = "current = 0\n[[groups]]\nproject = \"p\"\nactive = 0\n";
        assert_eq!(check_session(group), Ok(()));
        let cut = "current = 0\n[[groups]]\nacti";
        assert!(check_session(cut).is_err());
        assert!(!has_nothing(cut) && !has_nothing(group));
        assert!(has_nothing("") && has_nothing("current = 0\n"));
        assert_eq!((check_project("name = \"p\""), check_workspace("name = \"w\"")), (Ok(()), Ok(())));
        assert!(check_project("").is_err() && check_workspace("name = ").is_err());
    }

    #[test]
    fn an_identifier_never_leaves_the_folder() {
        for id in ["", "..", "../../etc/passwd", "/etc/passwd", &"A".repeat(32)] {
            assert!(load_in(Path::new("/nowhere"), id).is_err());
            assert!(save_in(Path::new("/nowhere"), id, "").is_err());
            assert!(remove_in(Path::new("/nowhere"), id).is_err());
        }
    }
}
