//! What the tree needs of the system: watching and reading folders, each
//! lane in a thread of its own, the time and an alarm. Apart from the panel
//! so that it builds and is tested on every system.

pub mod clock;
#[cfg(test)]
mod disk_tests;
pub mod lanes;
pub mod mailbox;
mod reading;
mod watching;
