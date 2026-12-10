//! The text panel without its window or its files: editing a text, where a
//! line goes when the text changes under it, its rows on screen, and
//! Markdown as blocks to show it formatted.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod editing;
pub mod following;
pub mod layout;
pub mod markdown;
