//! What the tree needs from outside, as traits.

use crate::listing::{EntryKind, Listing};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The disk. Any operation may hang for ever (a network folder whose server
/// is gone), so each is done in a lane: one after another in the order they
/// are asked, without making anyone wait, and whatever happens in one lane
/// does not reach the others. Each lane watches on its own. What an
/// operation finds arrives as a [`Done`], and what is seen as [`Notice`]s.
pub trait DiskLanes {
    /// The lane is made if there is none by this number.
    fn start(&mut self, lane: usize, number: u64, operation: Operation);
    /// Stops watching `folder` in `lane`. Nothing arrives of it.
    fn unwatch(&mut self, lane: usize, folder: &Path);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// Reads a folder; links come as [`EntryKind::Link`], since following
    /// one may hang. With `watch`, it is watched before: without those
    /// inside, for what appears, goes or changes its name, and if it was
    /// watched already, anew, as it is now.
    Read { folder: PathBuf, watch: bool },
    /// Finds what each of these entries of `folder` is, by what it seems
    /// now: which links go to a folder, and which files start with `#!`.
    Look { folder: PathBuf, entries: Vec<(OsString, EntryKind)> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub lane: usize,
    pub number: u64,
    pub found: Found,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// Whether the folder is watched, if that was asked; and what it has, or
    /// why it cannot be read.
    Read { watched: bool, contents: Result<Listing, String> },
    /// What each entry looked at is.
    Look(Vec<(OsString, EntryKind)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// Something happened to what has this path, or had it.
    Changed(PathBuf),
    /// Notices were lost.
    Overflow,
}

/// The time since some moment; it never goes back.
pub trait Clock {
    fn now(&self) -> Duration;
}

pub struct Ports {
    pub lanes: Box<dyn DiskLanes>,
    pub clock: Box<dyn Clock>,
}
