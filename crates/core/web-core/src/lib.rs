//! What a pane of the web has, whatever engine shows its pages: the addresses,
//! the tabs and their history, what was visited and downloaded, and what is
//! kept of it to open it again. It does no input or output; each engine puts
//! its own pages in the tabs.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod address;
pub mod downloads;
pub mod following;
pub mod frame;
pub mod history;
pub mod menu;
pub mod opening;
pub mod state;
pub mod tab;
pub mod view;
pub mod visited;
