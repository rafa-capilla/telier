//! Choosing files with the system's own window, and the only crate that
//! knows how it is asked for: on Linux, the portal of the desktop (D-Bus); on
//! Windows, its common dialog. Another system is another module here, and
//! nothing else changes.

#[cfg(not(any(target_os = "linux", windows)))]
mod elsewhere;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(not(any(target_os = "linux", windows)))]
pub use elsewhere::{choose, choose_folder};
#[cfg(target_os = "linux")]
pub use linux::{choose, choose_folder};
#[cfg(windows)]
pub use windows::{choose, choose_folder};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub title: String,
    pub several: bool,
    /// Of any kind, if there are none.
    pub extensions: Vec<String>,
}
