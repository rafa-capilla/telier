//! CEF (Chromium as a library), which the engine of the web panes runs on:
//! finding the one that is installed, downloading it when the user says so,
//! and knowing of newer ones. The engine runs on any that is not older than
//! the one it was built with: what it uses of CEF is versioned there.

mod downloading;
mod folder;
mod release;

pub use downloading::{install, Progress};
pub use folder::{forget_older, lock, mark_failed, usable, Installed, Lock};
pub use release::{pinned, Release};

use std::time::Duration;

/// How often it is looked whether there is a newer one.
const BETWEEN_LOOKS: Duration = Duration::from_secs(24 * 60 * 60);

/// A newer one than the one that is used, if there is and it is time to look:
/// once a day. Nothing of the user is sent.
pub fn newer() -> Result<Option<Release>, String> {
    let Some(installed) = usable().filter(|installed| !installed.is_given) else { return Ok(None) };
    if !folder::is_time_to_look(BETWEEN_LOOKS) {
        return Ok(None);
    }
    let text = downloading::index()?;
    folder::looked();
    Ok(release::newest(&text).filter(|newest| newest.version > installed.version && !folder::has_failed(&newest.build)))
}
