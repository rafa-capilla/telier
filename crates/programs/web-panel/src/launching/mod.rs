//! What this system has for finding the engine and launching it, and for
//! opening what is not for the pane.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{launch_engine, open_outside};
#[cfg(windows)]
pub use windows::{launch_engine, open_outside};
