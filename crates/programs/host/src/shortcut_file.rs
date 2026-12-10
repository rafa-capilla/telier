//! The keys chosen for the shortcuts in the settings, kept between runs as
//! the window's state is: in `$XDG_STATE_HOME/telier/shortcuts.toml`.

use crate::input::shortcuts::ShortcutKeys;
use std::path::PathBuf;

fn path() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("shortcuts.toml"))
}

/// The keys chosen; none if the file is missing, and none, with a warning,
/// if it cannot be read.
pub fn load() -> ShortcutKeys {
    let Some(text) = path().and_then(|path| std::fs::read_to_string(path).ok()) else { return ShortcutKeys::default() };
    toml::from_str(&text).unwrap_or_else(|error| {
        eprintln!("telier: cannot read the shortcuts, the default ones are used: {error}");
        ShortcutKeys::default()
    })
}

/// Saves the keys chosen; a failure is reported and ignored.
pub fn save(keys: &ShortcutKeys) {
    let Some(path) = path() else { return };
    let written = toml::to_string(keys)
        .map_err(|error| error.to_string())
        .and_then(|text| workbench_files::write_file(&path, &text).map_err(|error| error.to_string()));
    if let Err(error) = written {
        eprintln!("telier: cannot save the shortcuts: {error}");
    }
}
