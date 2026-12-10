//! Sending content from a panel over OPCP, to a target of the instance that
//! launched it (`OPCP_PARENT`). All of it may wait for the disk or for the
//! receiver: it is not for the thread that paints.

#[cfg(not(target_os = "linux"))]
mod elsewhere;
#[cfg(target_os = "linux")]
mod linux;

#[cfg(not(target_os = "linux"))]
pub use elsewhere::{deliver, media_type};
#[cfg(target_os = "linux")]
pub use linux::{deliver, media_type};
