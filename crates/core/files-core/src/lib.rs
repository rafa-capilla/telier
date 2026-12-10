//! The tree of folders without its input and output: what a folder has, the
//! rows shown, the selection, what to watch on the disk and when to read it
//! again, and painting it. Watching, reading and the clock are traits ([`ports`]), which
//! the tree panel implements.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod following;
pub mod listing;
pub mod ports;
pub mod session;
pub mod tree;
pub mod view;
