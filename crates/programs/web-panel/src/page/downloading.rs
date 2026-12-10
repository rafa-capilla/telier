//! The downloads of the pages: following them, saving them and stopping
//! them.

use super::Pages;
use crate::engine::tab_of_page;
use crate::saving::save;
use std::path::Path;
use web_core::downloads::Progress;
use web_core::following::Stays;
use web_engine_protocol::{FromEngine, PageId, ToEngine, FIRST_OF_ENGINE};

impl Pages {
    /// What happens with a download. Returns whether it was that.
    pub(super) fn download(&self, event: &FromEngine) -> bool {
        match event {
            FromEngine::DownloadBegan { page, id, name } => {
                self.stay(*page);
                let taken = self.view().downloads.begin(id, name);
                if !taken {
                    self.view().notice = Some("too many downloads: one was stopped".into());
                    self.stop_in_engine(id);
                }
            }
            FromEngine::DownloadWentOn { id, received, total, .. } if self.is_going(id) => {
                let progress = Progress::Going { received: *received, total: *total };
                self.view().downloads.set(id, progress);
            }
            FromEngine::DownloadEnded { id, path, .. } => {
                let name = self.view().downloads.get(id).map(|download| download.name.clone());
                match name.filter(|_| self.is_going(id)) {
                    Some(name) => self.save(id, path, name),
                    // It was not wanted.
                    None => drop(std::fs::remove_file(path)),
                }
            }
            FromEngine::DownloadStopped { id, .. } if self.is_going(id) => {
                self.view().downloads.set(id, Progress::Stopped("stopped".into()));
            }
            FromEngine::DownloadWentOn { .. } | FromEngine::DownloadStopped { .. } => {}
            _ => return false,
        }
        if let FromEngine::DownloadEnded { page, .. } | FromEngine::DownloadStopped { page, .. } = &event {
            self.close_only_download(*page);
        }
        self.waker.wake();
        true
    }

    /// A page that downloads what it was going to is where it was; if that
    /// is nowhere, it only opened for it, and has no tab. It is not closed
    /// until then: the download would go with it.
    fn stay(&self, page: PageId) {
        let Some(id) = tab_of_page(&self.view(), page).map(|tab| tab.id) else { return };
        let mut view = self.view();
        if view.began_download(id, page >= FIRST_OF_ENGINE) == Stays::OnlyDownload {
            let current = view.tab_mut(id).and_then(|tab| tab.current.take());
            view.engine.only_download.extend(current);
            drop(view);
            self.close(id);
        }
    }

    fn close_only_download(&self, page: PageId) {
        let mut view = self.view();
        let pages = &mut view.engine.only_download;
        if let Some(index) = pages.iter().position(|current| current.page == page) {
            pages.remove(index).close();
        }
    }

    fn is_going(&self, id: &str) -> bool {
        self.view().downloads.get(id).is_some_and(|download| download.is_going())
    }

    fn save(&self, id: &str, path: &str, name: String) {
        let (pages, id, path) = (self.clone(), id.to_string(), path.to_string());
        // To another disk, it may take a while.
        std::thread::spawn(move || {
            let saved = system_folders::downloads_folder()
                .ok_or_else(|| "there is no folder for it".to_string())
                .and_then(|to| save(Path::new(&path), &to, &name).map_err(|error| error.to_string()));
            let progress = match saved {
                Ok(path) => Progress::Saved(path),
                Err(error) => Progress::Stopped(format!("cannot be saved: {error}")),
            };
            pages.view().downloads.set(&id, progress);
            pages.waker.wake();
        });
    }

    /// Stops a download, or forgets one that ended.
    pub fn dismiss_download(&self, id: &str) {
        match self.is_going(id) {
            true => self.stop_in_engine(id),
            false => self.view().downloads.dismiss(id),
        }
    }

    fn stop_in_engine(&self, id: &str) {
        let client = self.view().engine.client.clone();
        client.iter().for_each(|client| client.send(&ToEngine::StopDownload { page: 0, id: id.to_string() }));
    }
}
