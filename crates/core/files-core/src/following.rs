//! Keeping up with the disk: which folders are watched, when each is read
//! again and in which lane.
//!
//! - Notices make it fast, and reading makes it right. Everything is read
//!   again every [`POLL`], or less often if it takes long
//!   ([`POLL_SHARE`]), whatever the watcher says: there are folders (of the
//!   network, of FUSE, of containers) that are watched without an error and
//!   never say anything.
//! - A notice only marks its folder as changed; it is read whole. The first
//!   change is read at once and the next ones [`PAUSE`] after the last
//!   reading ended; one that arrives meanwhile leaves another pending, so
//!   the last reading always comes after the last notice.
//! - A folder is always watched before it is read. One that may have been
//!   replaced by another of the same name is watched anew; and once a folder
//!   is, so is everything unfolded below, which nobody watched meanwhile.
//! - Everything goes in one lane, one after another, until something takes
//!   longer than [`SLOW`]. Then its lane is stuck: what was watched there is
//!   watched again in the next lane, and what hangs waits for the disk
//!   without anyone else waiting for it.

use crate::listing::{EntryKind, Listing};
use crate::ports::{DiskLanes, Done, Found, Notice, Operation};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PAUSE: Duration = Duration::from_millis(50);
pub const POLL: Duration = Duration::from_secs(1);
/// A folder rests at least this many times what its last reading took, until
/// it is read again without a notice.
pub const POLL_SHARE: u32 = 20;
pub const SLOW: Duration = Duration::from_secs(2);
pub const MOST_LANES: usize = 8;

#[derive(Debug, Default)]
struct Followed {
    /// Whether the folder that has this path now is the one watched.
    watched: bool,
    /// The lane it was last watched in.
    lane: Option<usize>,
    /// Something changed since the last reading began.
    changed: bool,
    /// The number of the operation it waits for.
    waits_for: Option<u64>,
    /// Not read again before this.
    rests_until: Duration,
    /// When to read it though nobody says it changed.
    poll_at: Duration,
    /// What it has to be looked at, with what it seems
    /// ([`Listing::to_look_at`]).
    to_look_at: Vec<(OsString, EntryKind)>,
}

impl Followed {
    fn doubt(&mut self) {
        self.changed = true;
        self.watched = false;
    }

    /// When it has to be read, or what it has looked at.
    fn due(&self) -> Option<Duration> {
        match (self.waits_for.is_some(), self.changed, self.to_look_at.is_empty()) {
            (true, _, _) => None,
            (false, _, false) => Some(Duration::ZERO),
            (false, true, true) => Some(self.rests_until),
            (false, false, true) => Some(self.poll_at),
        }
    }
}

#[derive(Debug)]
struct Running {
    folder: PathBuf,
    number: u64,
    since: Duration,
    is_reading: bool,
    asked_to_watch: bool,
    stuck: bool,
}

#[derive(Debug, Default)]
pub struct Following {
    folders: BTreeMap<PathBuf, Followed>,
    /// What each lane is doing.
    lanes: Vec<Option<Running>>,
    last_number: u64,
}

/// What an operation says of the tree.
#[derive(Debug, PartialEq, Eq)]
pub enum Learnt {
    Contents(PathBuf, Result<Listing, String>),
    Kinds(PathBuf, Vec<(OsString, EntryKind)>),
}

impl Following {
    /// Follows exactly these folders: stops with the rest, and new ones are
    /// read as soon as possible.
    pub fn follow(&mut self, folders: &BTreeSet<PathBuf>, lanes: &mut dyn DiskLanes) {
        self.folders.retain(|folder, followed| {
            let stays = folders.contains(folder);
            if let Some(lane) = followed.lane.filter(|_| !stays) {
                lanes.unwatch(lane, folder);
            }
            stays
        });
        for folder in folders {
            if !self.folders.contains_key(folder) {
                self.folders.insert(folder.clone(), Followed { changed: true, ..Followed::default() });
            }
        }
    }

    pub fn notice(&mut self, notice: &Notice) {
        match notice {
            Notice::Overflow => self.doubt_all(),
            Notice::Changed(path) => {
                if let Some(parent) = path.parent().and_then(|parent| self.folders.get_mut(parent)) {
                    parent.changed = true;
                }
                if let Some(followed) = self.folders.get_mut(path) {
                    followed.doubt();
                }
            }
        }
    }

    /// `folder` has to be read again after its pause, though nobody says it
    /// changed.
    pub fn read_again(&mut self, folder: &Path) {
        if let Some(followed) = self.folders.get_mut(folder) {
            followed.changed = true;
        }
    }

    /// Everything has to be watched and read again.
    pub fn doubt_all(&mut self) {
        self.folders.values_mut().for_each(Followed::doubt);
    }

    /// An operation ended: what it says, unless nobody asks any more.
    pub fn finish(&mut self, done: Done, now: Duration) -> Option<Learnt> {
        let lane = self.lanes.get_mut(done.lane)?;
        let running = lane.take_if(|running| running.number == done.number)?;
        let followed = self.folders.get_mut(&running.folder)?;
        // Of a folder that was folded and unfolded meanwhile.
        if followed.waits_for != Some(running.number) {
            return None;
        }
        followed.waits_for = None;
        match done.found {
            Found::Look(kinds) => Some(Learnt::Kinds(running.folder, kinds)),
            Found::Read { watched, contents } => {
                followed.rests_until = now + PAUSE;
                followed.poll_at = now + POLL.max(now.saturating_sub(running.since) * POLL_SHARE);
                // If it was doubted meanwhile, or its lane got stuck, it has
                // to be watched again.
                if running.asked_to_watch {
                    followed.watched = watched && !followed.changed && !running.stuck;
                }
                followed.to_look_at = contents.as_ref().map(Listing::to_look_at).unwrap_or_default();
                if running.asked_to_watch {
                    self.doubt_below(&running.folder);
                }
                Some(Learnt::Contents(running.folder, contents))
            }
        }
    }

    fn doubt_below(&mut self, folder: &Path) {
        let after = self.folders.range_mut(folder.to_path_buf()..).skip(1);
        for (_, inside) in after.take_while(|(path, _)| path.starts_with(folder)) {
            inside.doubt();
        }
    }

    /// Starts what is due, as far as there are lanes, and finds out which
    /// are stuck.
    pub fn advance(&mut self, now: Duration, lanes: &mut dyn DiskLanes) {
        for (index, lane) in self.lanes.iter_mut().enumerate() {
            let Some(running) = lane.as_mut().filter(|running| !running.stuck) else { continue };
            if running.since + SLOW <= now {
                running.stuck = true;
                // Its watcher may be what hangs, and then it says nothing.
                let there = self.folders.values_mut().filter(|followed| followed.lane == Some(index));
                there.for_each(Followed::doubt);
            }
        }
        while let Some(lane) = self.free_lane() {
            let Some((due, folder)) = self.next_folder() else { return };
            if due > now {
                return;
            }
            self.start(lane, &folder, now, lanes);
        }
    }

    /// The first lane that does nothing, if those before it are stuck.
    fn free_lane(&self) -> Option<usize> {
        let first = self.lanes.iter().position(|lane| !lane.as_ref().is_some_and(|running| running.stuck));
        let lane = first.unwrap_or(self.lanes.len());
        let is_free = self.lanes.get(lane).is_none_or(Option::is_none);
        (is_free && lane < MOST_LANES).then_some(lane)
    }

    /// The folder that is due first, apart from those that would hang with
    /// another: the same, or inside.
    fn next_folder(&self) -> Option<(Duration, PathBuf)> {
        let hangs = |folder: &Path| self.stuck_readings().any(|stuck| folder.starts_with(stuck));
        let due = self.folders.iter().filter_map(|(folder, followed)| Some((followed.due()?, folder)));
        let (due, folder) = due.filter(|(_, folder)| !hangs(folder)).min()?;
        Some((due, folder.clone()))
    }

    fn start(&mut self, lane: usize, folder: &Path, now: Duration, lanes: &mut dyn DiskLanes) {
        let Some(followed) = self.folders.get_mut(folder) else { return };
        self.last_number += 1;
        let entries = std::mem::take(&mut followed.to_look_at);
        let is_reading = entries.is_empty();
        let watch = is_reading && !followed.watched;
        followed.waits_for = Some(self.last_number);
        let operation = if is_reading {
            followed.changed = false;
            if watch {
                if let Some(before) = followed.lane.replace(lane).filter(|before| *before != lane) {
                    lanes.unwatch(before, folder);
                }
            }
            Operation::Read { folder: folder.to_path_buf(), watch }
        } else {
            Operation::Look { folder: folder.to_path_buf(), entries }
        };
        if self.lanes.len() <= lane {
            self.lanes.resize_with(lane + 1, || None);
        }
        let folder = folder.to_path_buf();
        let number = self.last_number;
        self.lanes[lane] =
            Some(Running { folder, number, since: now, is_reading, asked_to_watch: watch, stuck: false });
        lanes.start(lane, number, operation);
    }

    /// The folders that do not answer.
    pub fn stuck_readings(&self) -> impl Iterator<Item = &Path> {
        let running = self.lanes.iter().flatten();
        running.filter(|running| running.stuck && running.is_reading).map(|running| running.folder.as_path())
    }

    /// When [`Following::advance`] has to be called again, if nothing
    /// happens before.
    pub fn next_due(&self) -> Option<Duration> {
        let running = self.lanes.iter().flatten().filter(|running| !running.stuck);
        let slow = running.map(|running| running.since + SLOW).min();
        let due = self.free_lane().and_then(|_| self.next_folder()).map(|(due, _)| due);
        slow.into_iter().chain(due).min()
    }
}
