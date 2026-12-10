//! Hearing that the file shown changed on disk, from the system. Its folder
//! is watched and not the file, because many programs write a file anew,
//! and the one that was watched is gone.

use notify::event::EventKind;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use panel_toolkit::Waker;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

pub struct FileWatch {
    /// With `None`, the system gives no way to watch.
    watcher: Option<RecommendedWatcher>,
    folder: Option<PathBuf>,
    file: Arc<Mutex<PathBuf>>,
    /// The file changed since [`FileWatch::take_changed`] was asked.
    changed: Arc<AtomicBool>,
}

impl FileWatch {
    /// Wakes the panel with `waker` when the file watched changes.
    pub fn new(waker: Waker) -> Self {
        let file = Arc::new(Mutex::new(PathBuf::new()));
        let heard = file.clone();
        let changed = Arc::new(AtomicBool::new(false));
        let marked = changed.clone();
        let handler = move |result: notify::Result<notify::Event>| {
            let Ok(event) = result else { return };
            // Reading the file is heard too, on some systems.
            if matches!(event.kind, EventKind::Access(_)) {
                return;
            }
            let file = heard.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if event.paths.contains(&file) {
                marked.store(true, Ordering::Relaxed);
                waker.wake();
            }
        };
        let watcher = notify::recommended_watcher(handler);
        if let Err(error) = &watcher {
            eprintln!("text: cannot watch the disk, changes to the file are not shown: {error}");
        }
        FileWatch { watcher: watcher.ok(), folder: None, file, changed }
    }

    /// Whether the file changed since the last time asked.
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }

    /// Watches the file at `path`, and no other.
    pub fn watch(&mut self, path: &Path) {
        let Ok(path) = std::path::absolute(path) else { return };
        *self.file.lock().unwrap_or_else(PoisonError::into_inner) = path.clone();
        let folder = path.parent().map(Path::to_path_buf);
        if folder == self.folder {
            return;
        }
        let Some(watcher) = &mut self.watcher else { return };
        if let Some(old) = self.folder.take() {
            let _ = watcher.unwatch(&old);
        }
        let Some(folder) = folder else { return };
        match watcher.watch(&folder, RecursiveMode::NonRecursive) {
            Ok(()) => self.folder = Some(folder),
            Err(error) => eprintln!("text: cannot watch {}: {error}", folder.display()),
        }
    }
}
