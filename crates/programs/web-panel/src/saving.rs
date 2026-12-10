//! Putting what was downloaded in the folder of the user.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Moves `file` into `folder` as `name`, or `name (2)`… if there is one:
/// nothing is replaced.
pub fn save(file: &Path, folder: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    for number in 1..1000 {
        let path = match number {
            1 => folder.join(name),
            _ => folder.join(format!("{stem} ({number}){extension}")),
        };
        // Taken first, so that no other takes it meanwhile.
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
            Ok(_) => {}
        }
        let moved = match std::fs::rename(file, &path) {
            Err(error) if error.kind() == ErrorKind::CrossesDevices => {
                std::fs::copy(file, &path).and_then(|_| std::fs::remove_file(file))
            }
            moved => moved,
        };
        if let Err(error) = moved {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
        return Ok(path);
    }
    Err(std::io::Error::other("there are too many with that name"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_replaced() {
        let folder = std::env::temp_dir().join(format!("telier-test-downloads-{}", std::process::id()));
        let target = folder.join("to");
        std::fs::create_dir_all(&folder).unwrap();
        let mut names = Vec::new();
        for text in ["one", "two", "three"] {
            let file = folder.join("file");
            std::fs::write(&file, text).unwrap();
            let saved = save(&file, &target, "a.tar").unwrap();
            assert_eq!(std::fs::read_to_string(&saved).unwrap(), text);
            assert!(!file.exists());
            names.push(saved.file_name().unwrap().to_string_lossy().into_owned());
        }
        assert_eq!(names, ["a.tar", "a (2).tar", "a (3).tar"]);
        // What cannot be moved leaves nothing.
        assert!(save(&folder.join("missing"), &target, "b").is_err());
        assert!(!target.join("b").exists());
        let _ = std::fs::remove_dir_all(folder);
    }
}
