//! The pieces of the terminal that can be swapped, by name: each kind is a
//! trait of `terminal-core`, and these are its adapters. The first of each
//! list is the default; the user picks one in `[terminal]` of the
//! configuration.

use crate::{cosmic, ghostty};
use terminal_core::glyphs::{self, Glyphs};
use terminal_core::{engine, keys, mouse};

pub const ENGINES: &[(&str, engine::Open)] = &[("ghostty", ghostty::open)];

pub const KEYS: &[(&str, keys::Open)] = &[("ghostty", ghostty::open_keys), ("basic", keys::open_basic)];

pub const MICE: &[(&str, mouse::Open)] = &[("ghostty", ghostty::open_mouse), ("basic", mouse::open_basic)];

pub const GLYPHS: &[(&str, glyphs::Open)] = &[("cosmic", cosmic::open), ("fontdue", open_fontdue)];

/// fontdue with the fonts fontconfig finds for `family`, in each style.
fn open_fontdue(family: &str) -> Result<Box<dyn Glyphs>, String> {
    let font = |style: &str| system_fonts::try_font_matching(&format!("{family}{style}"));
    let regular = font("").ok_or_else(|| format!("no font for '{family}'"))?;
    Ok(Box::new(glyphs::fontdue(regular, font(":bold"), font(":italic"), font(":bold:italic"))))
}
