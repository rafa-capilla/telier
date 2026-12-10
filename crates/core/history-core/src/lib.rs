//! The history of a repository without its input and output: commits,
//! references, what is shown of them, the lanes they are drawn in, and what can
//! be done with them. Reading the repository, placing the
//! graph and the clock are traits, which the history panel implements.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod actions;
pub mod lanes;
pub mod model;
pub mod ports;
pub mod screen;
pub mod session;
pub mod visible;

#[cfg(test)]
mod visible_tests;
