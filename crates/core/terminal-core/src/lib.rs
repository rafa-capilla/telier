//! The terminal without its input and output: what an engine, a keyboard,
//! a mouse and a type are (the traits each adapter implements), the small
//! encoders with no dependencies, painting the screen into a buffer, and the
//! session that puts them together and decides where keys and the pointer
//! go. The PTY, the clock and the adapters (libghostty, cosmic-text, the
//! system's fonts) live in the terminal panel.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod engine;
pub mod glyphs;
pub mod keys;
pub mod mouse;
pub mod paint;
pub mod session;
pub mod sprite;
