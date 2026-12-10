//! A disk in memory, with a watcher that works like inotify: it follows the
//! folder and not its path, so a watch goes wherever its folder is moved to,
//! keeps saying the old path, and knows nothing of what takes its place. The
//! operations wait until the test lets them happen, those of each lane in
//! their order; those of a folder that hangs, until it no longer does.

use crate::listing::{Entry, EntryKind, Listing};
use crate::ports::{Clock, DiskLanes, Done, Found, Notice, Operation, Ports};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// A path as it is written in the tests, whatever the system puts between
/// folders.
pub fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

enum Asked {
    Start(u64, Operation),
    Unwatch(PathBuf),
}

#[derive(Default)]
pub struct Disk {
    /// Each folder by its number, and each file without one.
    nodes: BTreeMap<PathBuf, Option<u32>>,
    last_folder: u32,
    /// The path each folder is watched as, in each lane.
    watches: BTreeMap<(usize, u32), PathBuf>,
    /// Those that cannot be watched.
    pub unwatchable: BTreeSet<PathBuf>,
    pub unreadable: BTreeSet<PathBuf>,
    /// Those that are links, and which of them to a folder.
    pub links: BTreeSet<PathBuf>,
    pub linked_folders: BTreeSet<PathBuf>,
    /// The files that start with `#!`.
    pub scripts: BTreeSet<PathBuf>,
    pub notices: VecDeque<Notice>,
    /// Those that are watched without an error and say nothing.
    pub silent: BTreeSet<PathBuf>,
    /// With them, all they have inside.
    pub hung: BTreeSet<PathBuf>,
    /// What is asked of each lane.
    lanes: BTreeMap<usize, VecDeque<Asked>>,
    pub now: Duration,
    /// Everything asked for, in order.
    pub log: Vec<String>,
}

impl Disk {
    pub fn node(&self, path: &Path) -> Option<&Option<u32>> {
        self.nodes.get(path)
    }

    fn notify(&mut self, path: &Path) {
        let parent = path.parent().and_then(|parent| self.nodes.get(parent).copied().flatten());
        let Some(folder) = parent else { return };
        let name = path.file_name().expect("a name");
        let watches = self.watches.iter().filter(|((_, number), _)| *number == folder);
        let heard = watches.map(|(_, watched_as)| watched_as).filter(|watched_as| !self.silent.contains(*watched_as));
        self.notices.extend(heard.map(|watched_as| Notice::Changed(watched_as.join(name))));
    }

    pub fn make_folder(&mut self, path: &str) {
        self.last_folder += 1;
        self.nodes.insert(path.into(), Some(self.last_folder));
        self.notify(Path::new(path));
    }

    pub fn make_file(&mut self, path: &str) {
        self.nodes.insert(path.into(), None);
        self.notify(Path::new(path));
    }

    fn inside(&self, path: &Path) -> Vec<PathBuf> {
        self.nodes.keys().filter(|node| node.starts_with(path)).cloned().collect()
    }

    /// The folder and those inside it, the outer ones first.
    pub fn folders_inside(&self, path: &str) -> Vec<String> {
        let nodes = self.inside(Path::new(path)).into_iter().filter(|node| self.nodes[node].is_some());
        nodes.map(|node| plain(&node)).collect()
    }

    pub fn remove(&mut self, path: &str) {
        // The deepest first, as `rm -r` does.
        for node in self.inside(Path::new(path)).into_iter().rev() {
            self.notify(&node);
            if let Some(Some(folder)) = self.nodes.remove(&node) {
                // The watch of a folder that goes says so, and ends.
                let mut ended: Vec<PathBuf> = Vec::new();
                self.watches.retain(|(_, number), watched_as| {
                    if *number == folder {
                        ended.push(watched_as.clone());
                    }
                    *number != folder
                });
                self.notices.extend(ended.into_iter().filter(|path| !self.silent.contains(path)).map(Notice::Changed));
            }
        }
    }

    pub fn rename(&mut self, from: &str, to: &str) {
        self.notify(Path::new(from));
        for node in self.inside(Path::new(from)) {
            let moved = match node.strip_prefix(from).expect("inside") {
                rest if rest.as_os_str().is_empty() => PathBuf::from(to),
                rest => Path::new(to).join(rest),
            };
            let what = self.nodes.remove(&node).expect("a node");
            self.nodes.insert(moved, what);
        }
        self.notify(Path::new(to));
    }

    pub fn list(&self, folder: &Path) -> Result<Listing, String> {
        if self.unreadable.contains(folder) || !matches!(self.nodes.get(folder), Some(Some(_))) {
            return Err("cannot read it".into());
        }
        let inside = self.nodes.iter().filter(|(path, _)| path.parent() == Some(folder));
        let entry = |(path, node): (&PathBuf, &Option<u32>)| {
            let kind = if self.links.contains(path) {
                EntryKind::Link
            } else if node.is_some() {
                EntryKind::Folder
            } else {
                EntryKind::File
            };
            Entry::new(path.file_name().expect("a name"), kind)
        };
        Ok(Listing::new(inside.map(entry).collect()))
    }

    fn can_go(&self, asked: &Asked) -> bool {
        match asked {
            Asked::Start(_, Operation::Read { folder, .. } | Operation::Look { folder, .. }) => {
                !self.hung.iter().any(|hung| folder.starts_with(hung))
            }
            Asked::Unwatch(_) => true,
        }
    }

    /// Does the first operation that can be done, with what there is now.
    pub fn work(&mut self) -> Option<Done> {
        loop {
            let ready = self.lanes.iter().find(|(_, asked)| asked.front().is_some_and(|asked| self.can_go(asked)));
            let lane = *ready?.0;
            match self.lanes.get_mut(&lane)?.pop_front()? {
                Asked::Unwatch(folder) => self.unwatch(lane, &folder),
                Asked::Start(number, operation) => {
                    let found = self.perform(lane, operation);
                    return Some(Done { lane, number, found });
                }
            }
        }
    }

    fn perform(&mut self, lane: usize, operation: Operation) -> Found {
        match operation {
            Operation::Read { folder, watch } => {
                let watched = watch && self.watch(lane, &folder);
                Found::Read { watched, contents: self.list(&folder) }
            }
            Operation::Look { folder, entries } => {
                let kind = |path: &PathBuf, seems: EntryKind| match seems {
                    _ if self.linked_folders.contains(path) => EntryKind::LinkToFolder,
                    _ if self.scripts.contains(path) => EntryKind::Script,
                    EntryKind::LinkToFolder => EntryKind::Link,
                    EntryKind::Script => EntryKind::File,
                    seems => seems,
                };
                Found::Look(
                    entries.into_iter().map(|(name, seems)| (name.clone(), kind(&folder.join(&name), seems))).collect(),
                )
            }
        }
    }

    fn watch(&mut self, lane: usize, folder: &Path) -> bool {
        self.unwatch(lane, folder);
        match self.nodes.get(folder) {
            Some(Some(number)) if !self.unwatchable.contains(folder) => {
                self.watches.insert((lane, *number), folder.to_path_buf());
                true
            }
            _ => false,
        }
    }

    fn unwatch(&mut self, lane: usize, folder: &Path) {
        self.watches.retain(|(of_lane, _), watched_as| *of_lane != lane || watched_as != folder);
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
}

#[derive(Clone, Default)]
pub struct SharedDisk(pub Rc<RefCell<Disk>>);

impl DiskLanes for SharedDisk {
    fn start(&mut self, lane: usize, number: u64, operation: Operation) {
        let disk = &mut *self.0.borrow_mut();
        disk.log.push(match &operation {
            Operation::Read { folder, watch: true } => format!("{lane}: watch and read {}", plain(folder)),
            Operation::Read { folder, watch: false } => format!("{lane}: read {}", plain(folder)),
            Operation::Look { folder, .. } => format!("{lane}: look at what {} has", plain(folder)),
        });
        disk.lanes.entry(lane).or_default().push_back(Asked::Start(number, operation));
    }

    fn unwatch(&mut self, lane: usize, folder: &Path) {
        let disk = &mut *self.0.borrow_mut();
        disk.log.push(format!("{lane}: unwatch {}", plain(folder)));
        disk.lanes.entry(lane).or_default().push_back(Asked::Unwatch(folder.to_path_buf()));
    }
}

impl Clock for SharedDisk {
    fn now(&self) -> Duration {
        self.0.borrow().now
    }
}

impl SharedDisk {
    pub fn ports(&self) -> Ports {
        Ports { lanes: Box::new(self.clone()), clock: Box::new(self.clone()) }
    }
}
