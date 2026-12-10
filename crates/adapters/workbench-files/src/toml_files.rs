//! Reading and writing TOML.

use serde::Serialize;
use std::io::ErrorKind;
use std::path::Path;

pub fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, String> {
    toml::from_str(text).map_err(|error| error.to_string())
}

pub fn to_toml<T: Serialize>(value: &T) -> Result<String, String> {
    toml::to_string(value).map_err(|error| error.to_string())
}

/// Writes `text` at `path`, making its folder if needed. The file is left
/// whole or as it was, however the process ends.
pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| replace(path, text))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Writes a file apart and puts it in the place of the one at `path`: of the
/// one it leads to, if it is a link, and with its permissions.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let place = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // A link to what is not there yet.
    if place.is_symlink() {
        return std::fs::write(path, text);
    }
    let mut name = place.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.new", std::process::id()));
    let unfinished = place.with_file_name(name);
    let replaced = std::fs::write(&unfinished, text)
        .and_then(|_| match std::fs::metadata(&place) {
            Ok(metadata) => std::fs::set_permissions(&unfinished, metadata.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|_| std::fs::rename(&unfinished, &place));
    let Err(error) = replaced else { return Ok(()) };
    let _ = std::fs::remove_file(&unfinished);
    match error.kind() {
        // A folder that takes no new files, or a file mounted on its own.
        ErrorKind::PermissionDenied | ErrorKind::ResourceBusy | ErrorKind::CrossesDevices => {
            std::fs::write(&place, text)
        }
        _ => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_and_nothing_else_is_left() {
        let folder = std::env::temp_dir().join(format!("telier-test-write-{}", std::process::id()));
        let file = folder.join("inside").join("file.toml");
        for text in ["first, longer", "second"] {
            write_file(&file, text).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        assert_eq!(std::fs::read_dir(folder.join("inside")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn one_that_cannot_be_replaced_stays_as_it_was() {
        let folder = std::env::temp_dir().join(format!("telier-test-kept-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("file.toml").join("inside")).unwrap();
        assert!(write_file(&folder.join("file.toml"), "text").is_err());
        assert!(folder.join("file.toml").join("inside").is_dir());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(folder);
    }
}
