//! Installing the engine's CEF, when the user says so, and what there is of
//! newer ones.

use super::Pages;
use crate::engine::Install;
use cef_installing::{install, lock, newer, pinned, usable, Progress, Release};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// How often it is looked whether another pane installed it.
const LOOK: Duration = Duration::from_millis(500);

impl Pages {
    fn set_install(&self, state: Install) {
        self.view().engine.install = state;
        self.waker.wake();
    }

    /// There is nothing to run on: the user is asked, unless another pane is
    /// installing it. It goes on when there is, whoever did it.
    pub(super) fn ask_to_install(&self) {
        {
            let mut view = self.view();
            if view.engine.install != Install::None {
                return;
            }
            view.engine.install = Install::Asking;
        }
        self.waker.wake();
        let pages = self.clone();
        std::thread::spawn(move || {
            while usable().is_none() {
                let shown = pages.view().engine.install.clone();
                // Who installs it has the lock; if it is this pane, it says so.
                if matches!(shown, Install::Asking | Install::Elsewhere) {
                    let state = if lock().is_none() { Install::Elsewhere } else { Install::Asking };
                    if state != shown && pages.view().engine.install == shown {
                        pages.set_install(state);
                    }
                }
                std::thread::sleep(LOOK);
            }
            pages.installed();
        });
    }

    /// Installs the one that the engine is built with.
    pub fn install(&self) {
        self.run_install(pinned(), Install::Failed);
    }

    /// Installs the newer one that was offered.
    pub fn install_newer(&self) {
        let offered = self.view().engine.newer.take();
        if let Some(release) = offered {
            self.run_install(release, Install::NewerFailed);
        }
    }

    fn run_install(&self, release: Release, failed: fn(String) -> Install) {
        let before = {
            let mut view = self.view();
            view.engine.stops_install.store(false, Ordering::Relaxed);
            let first = Install::Going(Progress::Downloading { received: 0, total: release.size });
            std::mem::replace(&mut view.engine.install, first)
        };
        self.waker.wake();
        let pages = self.clone();
        let stops = pages.view().engine.stops_install.clone();
        std::thread::spawn(move || {
            let mut shown = 0;
            let result = match lock() {
                Some(lock) => install(&release, &lock, |progress| {
                    // Not every time: each is painted.
                    let percent = match progress {
                        Progress::Downloading { received, total } => received * 100 / total.max(1),
                        Progress::Unpacking => 101,
                    };
                    if percent != shown {
                        shown = percent;
                        pages.set_install(Install::Going(progress));
                    }
                    !stops.load(Ordering::Relaxed)
                }),
                None => Err("another pane is installing it".into()),
            };
            match result {
                Ok(true) if before == Install::None => pages.set_install(Install::NewerReady),
                // Whoever waits for it sees it.
                Ok(true) => {}
                // What went wrong before is not what happened now.
                Ok(false) if before == Install::None => pages.set_install(before),
                Ok(false) => pages.set_install(Install::Asking),
                Err(why) => pages.set_install(failed(why)),
            }
        });
    }

    pub fn stop_install(&self) {
        self.view().engine.stops_install.store(true, Ordering::Relaxed);
    }

    /// What was said of newer ones is not shown any more.
    pub fn dismiss_newer(&self) {
        let mut view = self.view();
        view.engine.newer = None;
        if matches!(view.engine.install, Install::NewerReady | Install::NewerFailed(_)) {
            view.engine.install = Install::None;
        }
    }

    /// There is one to run on: what could not be opened, is.
    fn installed(&self) {
        {
            let mut view = self.view();
            view.engine.install = Install::None;
            for tab in view.tabs_mut().iter_mut().filter(|tab| tab.current.is_none()) {
                tab.problem = None;
            }
        }
        self.open_if_waiting();
        self.waker.wake();
    }

    /// Looks whether there is a newer one, without waiting.
    pub(super) fn look_for_newer(&self) {
        if !self.updates {
            return;
        }
        let pages = self.clone();
        std::thread::spawn(move || match newer() {
            Ok(None) => {}
            Ok(Some(release)) => {
                pages.view().engine.newer = Some(release);
                pages.waker.wake();
            }
            // It is looked for again another day.
            Err(error) => eprintln!("telier-web: whether there is a newer engine is not known: {error}"),
        });
    }
}
