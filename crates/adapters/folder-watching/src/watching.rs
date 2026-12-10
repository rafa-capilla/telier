//! Watching the folders of a lane with notify: on some systems each on its
//! own, and on others a whole tree at once.

use crate::mailbox::Mailbox;
use files_core::ports::Notice;
use files_core::session::Event;
use notify::event::{EventKind, ModifyKind};
use notify::{Config, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Whether a watch takes everything below. On Windows a folder that is
/// watched keeps those above it from being renamed, so only the uppermost
/// may be; on macOS the system watches whole trees anyway, and each one more
/// starts all over. On Linux it would be a watch for every folder of the
/// disk, so each is watched alone.
const WHOLE_TREES: bool = cfg!(any(windows, target_os = "macos"));

/// The folders that somebody wants to know of.
type Wanted = Arc<Mutex<HashSet<PathBuf>>>;

pub struct FolderWatches {
    /// With `None`, the system gives no way to watch, and nothing can be.
    watcher: Option<RecommendedWatcher>,
    wanted: Wanted,
    /// Those that are watched, among the wanted: the rest are below them.
    tops: BTreeSet<PathBuf>,
    whole_trees: bool,
}

impl FolderWatches {
    pub fn new(mailbox: &Mailbox) -> Self {
        Self::with(mailbox, WHOLE_TREES)
    }

    fn with(mailbox: &Mailbox, whole_trees: bool) -> Self {
        // Only what appears, goes or changes its name. Left to see the rest,
        // it would see the tree reading the folder, and read it again for
        // that, without end.
        let kinds = EventKindMask::CREATE | EventKindMask::REMOVE | EventKindMask::MODIFY_NAME;
        let wanted = Wanted::default();
        let (mailbox, heard) = (mailbox.clone(), wanted.clone());
        let handler = move |result: notify::Result<notify::Event>| {
            for notice in notices(result) {
                if concerns(&notice, &heard) {
                    mailbox.put(Event::Notice(notice));
                }
            }
        };
        let watcher = RecommendedWatcher::new(handler, Config::default().with_event_kinds(kinds));
        if let Err(error) = &watcher {
            eprintln!("files: cannot watch the disk, folders are only read from time to time: {error}");
        }
        Self { watcher: watcher.ok(), wanted, tops: BTreeSet::new(), whole_trees }
    }

    /// Watches `folder` as it is now, whatever had its path before. Returns
    /// whether it could.
    pub fn watch(&mut self, folder: &Path) -> bool {
        self.stop(folder);
        // Before watching, so that nothing is missed.
        self.want(folder);
        if self.whole_trees && self.is_below_a_top(folder) {
            return true;
        }
        let mode = if self.whole_trees { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        let Some(watcher) = &mut self.watcher else { return false };
        if watcher.watch(folder, mode).is_err() {
            return false;
        }
        self.tops.insert(folder.to_path_buf());
        if self.whole_trees {
            let below: Vec<PathBuf> = self.tops.iter().filter(|top| *top != folder).cloned().collect();
            for top in below.into_iter().filter(|top| is_reached(folder, top)) {
                self.stop(&top);
            }
        }
        true
    }

    pub fn unwatch(&mut self, folder: &Path) {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).remove(folder);
        self.stop(folder);
    }

    fn want(&self, folder: &Path) {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).insert(folder.to_path_buf());
    }

    fn stop(&mut self, folder: &Path) {
        if self.tops.remove(folder) {
            if let Some(watcher) = &mut self.watcher {
                // It may have gone with its folder.
                let _ = watcher.unwatch(folder);
            }
        }
    }

    fn is_below_a_top(&self, folder: &Path) -> bool {
        self.tops.iter().any(|top| is_reached(top, folder))
    }
}

/// Whether watching the whole tree of `top` sees what happens in `folder`:
/// it is below it, and by no link, which a watch does not cross.
fn is_reached(top: &Path, folder: &Path) -> bool {
    let Ok(inside) = folder.strip_prefix(top) else { return false };
    let mut path = top.to_path_buf();
    inside.iter().all(|name| {
        path.push(name);
        std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_dir())
    })
}

/// Whether somebody wants to know of it: of the folder it is in, or of
/// itself.
fn concerns(notice: &Notice, wanted: &Wanted) -> bool {
    let Notice::Changed(path) = notice else { return true };
    let wanted = wanted.lock().unwrap_or_else(PoisonError::into_inner);
    wanted.contains(path) || path.parent().is_some_and(|parent| wanted.contains(parent))
}

fn notices(result: notify::Result<notify::Event>) -> Vec<Notice> {
    match result {
        Ok(event) if event.need_rescan() => vec![Notice::Overflow],
        // On Windows, what is written in a file passes as any change at all.
        Ok(event) if event.kind == EventKind::Modify(ModifyKind::Any) => Vec::new(),
        Ok(event) => event.paths.into_iter().map(Notice::Changed).collect(),
        // A folder that went while it was watched, on Windows.
        Err(error) if !error.paths.is_empty() => error.paths.into_iter().map(Notice::Changed).collect(),
        Err(error) => {
            eprintln!("files: the watcher failed: {error}");
            vec![Notice::Overflow]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::Flag;

    #[test]
    fn what_notify_says() {
        let event = notify::Event::new(EventKind::Any).add_path("/a".into()).add_path("/b".into());
        assert_eq!(notices(Ok(event)), [Notice::Changed("/a".into()), Notice::Changed("/b".into())]);
        let event = notify::Event::new(EventKind::Modify(ModifyKind::Any)).add_path("/a".into());
        assert_eq!(notices(Ok(event)), []);
        let event = notify::Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert_eq!(notices(Ok(event)), [Notice::Overflow]);
        assert_eq!(notices(Err(notify::Error::generic("broken"))), [Notice::Overflow]);
        let error = notify::Error::generic("denied").add_path("/a".into());
        assert_eq!(notices(Err(error)), [Notice::Changed("/a".into())]);
    }

    #[test]
    fn only_what_is_wanted_is_heard() {
        let wanted = Wanted::default();
        wanted.lock().unwrap().insert("/p/a".into());
        let heard = |path: &str| concerns(&Notice::Changed(path.into()), &wanted);
        assert!(heard("/p/a") && heard("/p/a/file"));
        assert!(!heard("/p/a/b/file") && !heard("/p/other") && !heard("/p"));
        assert!(concerns(&Notice::Overflow, &wanted));
    }

    /// The same on every system, whichever it does by itself.
    #[test]
    fn a_whole_tree_needs_one_watch() {
        let root = std::env::temp_dir().join(format!("telier-whole-tree-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a/b")).expect("folders");
        let mut watches = FolderWatches::with(&Mailbox::new(|| {}), true);
        assert!(watches.watch(&root.join("a/b")));
        assert!(watches.watch(&root.join("a")));
        assert_eq!(watches.tops, BTreeSet::from([root.join("a")]));
        assert!(watches.watch(&root) && watches.watch(&root.join("a/b")));
        assert_eq!(watches.tops, BTreeSet::from([root.clone()]));
        watches.unwatch(&root.join("a"));
        assert_eq!(watches.wanted.lock().unwrap().len(), 2);
        watches.unwatch(&root);
        assert!(watches.tops.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
