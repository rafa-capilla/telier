//! The workbench: what a window has open (projects, workspaces and their
//! panes), how it changes, and how it is saved. It does no input or output:
//! it reaches panel processes and other windows through the traits of
//! [`ports`], so that it can be tested on its own.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod addresses;
pub mod arranging;
pub mod choices;
pub mod closing;
pub mod commands;
pub mod covering;
pub mod dialog;
pub mod floating;
pub mod geometry;
pub mod moving;
pub mod names;
pub mod open;
pub mod opening;
pub mod pane_states;
pub mod ports;
pub mod relocating;
pub mod saved;
pub mod separate_windows;
pub mod snapshot;
pub mod start_folders;
pub mod tiling;
