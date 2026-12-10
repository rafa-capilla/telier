//! The pieces of the history that can be swapped, by name: the first of
//! each list is the default; the user picks one in `[history]` of the
//! configuration.

use crate::git::Git;
use crate::renderdag::Renderdag;
use crate::worker::Reader;
use history_core::lanes::basic::Basic;
use history_core::lanes::Lanes;
use std::path::PathBuf;

pub type OpenSource = fn(PathBuf) -> Box<dyn Reader>;
pub type OpenLanes = fn() -> Box<dyn Lanes>;

pub const SOURCES: &[(&str, OpenSource)] = &[("git", |folder| Box::new(Git::new(folder)))];

pub const LANES: &[(&str, OpenLanes)] = &[("renderdag", || Box::new(Renderdag)), ("basic", || Box::new(Basic))];
