//! The icons of files and folders, without input or output: which drawing a
//! name has, and painting it. Only the name is looked at, and whether the
//! file is a script, which whoever shows it finds out. Whoever shows files asks for them by [`Icons`], and does
//! not know where they come from; a pack (`icon-packs/README.md`) is one
//! way, [`PackIcons`].

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

mod drawing;
mod names;
mod raster;

use color_theme::Theme;
pub use drawing::Drawings;
pub use names::{Names, Table};
use pixel_canvas::Canvas;
pub use raster::PackIcons;

/// What an icon is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry<'a> {
    File(&'a str),
    /// A file that starts with `#!`.
    Script(&'a str),
    Folder {
        name: &'a str,
        open: bool,
    },
}

pub trait Icons {
    /// Paints the icon of `entry` in a square of `side` pixels, with its
    /// corner at `place`.
    fn paint(&mut self, canvas: &mut Canvas, entry: &Entry, place: (i32, i32), side: u32, theme: Theme);
}
