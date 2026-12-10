//! The files that a page asks for: the user chooses them in the system's own
//! window.

use super::Pages;
use crate::engine::tab_of_page;
use file_choosing::{choose, Request};
use web_engine_protocol::{PageId, ToEngine, Wanted};

impl Pages {
    /// Asks the user, without waiting. One at a time.
    pub(super) fn choose_files(&self, page: PageId, wanted: Wanted) {
        let Some(current) = tab_of_page(&self.view(), page).and_then(|tab| tab.current.clone()) else { return };
        if wanted.folder {
            self.view().notice = Some("choosing a whole folder is not possible here yet".into());
            return;
        }
        let none = move |current: &crate::engine::Current| current.send(ToEngine::Files { page, paths: Vec::new() });
        let pages = self.clone();
        std::thread::spawn(move || {
            let Ok(_turn) = pages.choosing.try_lock() else { return none(&current) };
            let request =
                Request { title: "Choose a file".into(), several: wanted.several, extensions: wanted.extensions };
            match choose(&request) {
                Ok(paths) => {
                    let paths = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
                    current.send(ToEngine::Files { page, paths });
                }
                Err(error) => {
                    none(&current);
                    pages.view().notice = Some(format!("files cannot be chosen: {error}"));
                    pages.waker.wake();
                }
            }
        });
    }
}
