//! Following what happens in the pages.

use super::Pages;
use crate::engine::{entries, is_ephemeral_page, tab_of_page, Current, Tab, View};
use std::io::Read;
use std::sync::mpsc::Receiver;
use web_core::frame::Frame;
use web_core::menu::Place;
use web_core::state::openable;
use web_core::tab::{Dialog, TabId};
use web_engine_protocol::{FromEngine, Menu, PageId, ToEngine};

impl Pages {
    pub(super) fn follow(&self, events: Receiver<FromEngine>) {
        let pages = self.clone();
        std::thread::spawn(move || {
            for event in events {
                pages.happened(event);
            }
            let mut view = pages.view();
            view.engine.client = None;
            view.engine.only_download.clear();
            view.downloads.stop_all();
            let front = view.front().id;
            for tab in view.tabs_mut().iter_mut().filter(|tab| tab.current.is_some()) {
                tab.lose_page("the browser closed: F5 opens it again", &system_folders::runtime_folder());
                (tab.opening, tab.travelling) = (false, false);
                // The others open again when they are seen.
                if tab.id != front {
                    tab.problem = None;
                }
            }
            drop(view);
            pages.waker.wake();
        });
    }

    fn happened(&self, event: FromEngine) {
        if self.download(&event) {
            return;
        }
        match event {
            FromEngine::Picture { page, path, width, height } => self.picture(page, &path, width, height),
            FromEngine::Opened { page, opener } => self.window_opened(page, opener),
            FromEngine::Behind { page, url, from } => self.open_behind(page, &url, &from),
            FromEngine::Closed { page } => self.page_closed(page),
            FromEngine::Copied { text, .. } => {
                self.view().engine.copied = Some(text);
                return;
            }
            FromEngine::Pointer { page, shape } => self.change(page, |tab| tab.pointer = shape),
            FromEngine::Loading { page, loading } => self.follow_tab(page, |view, id| view.loading(id, loading)),
            FromEngine::Address { page, url } => self.follow_tab(page, |view, id| view.arrived_at(id, &url)),
            FromEngine::History { page, urls, current } => {
                self.follow_tab(page, |view, id| view.history(id, &urls, current, entries));
            }
            FromEngine::Title { page, title } => self.follow_tab(page, |view, id| view.titled(id, title)),
            FromEngine::Failed { page, why, .. } => self.follow_tab(page, |view, id| view.failed(id, &why)),
            FromEngine::Dialog { page, message, is_question, is_prompt, proposed } => {
                self.change(page, |tab| tab.dialog = Some(Dialog { message, is_question, is_prompt, proposed }));
            }
            FromEngine::Menu { page, menu } => self.change(page, |tab| tab.menu = Some(place_of(menu))),
            FromEngine::Files { page, wanted } => self.choose_files(page, wanted),
            FromEngine::Tooltip { page, text } => self.change(page, |tab| tab.tooltip = text),
            FromEngine::Editing { page, editing } => self.change(page, |tab| {
                (tab.editing, tab.composing) = (editing, None);
            }),
            FromEngine::Composing { page, area } => self.change(page, |tab| {
                tab.composing = Some((area.x, area.y, area.width, area.height));
            }),
            FromEngine::DialogClosed { page } => self.change(page, |tab| tab.dialog = None),
            FromEngine::Crashed { page } => {
                self.change(page, |tab| {
                    if let Some(current) = &tab.current {
                        current.close();
                    }
                    tab.lose_page("the page crashed: F5 opens it again", &system_folders::runtime_folder());
                    (tab.opening, tab.travelling) = (false, false);
                });
            }
            FromEngine::DownloadBegan { .. }
            | FromEngine::DownloadWentOn { .. }
            | FromEngine::DownloadEnded { .. }
            | FromEngine::DownloadStopped { .. } => {}
        }
        self.waker.wake();
    }

    fn id_of(&self, page: PageId) -> Option<TabId> {
        tab_of_page(&self.view(), page).map(|tab| tab.id)
    }

    /// Changes the view by what is told of a page, if a tab still has it.
    fn follow_tab(&self, page: PageId, change: impl FnOnce(&mut View, TabId)) {
        let Some(id) = self.id_of(page) else { return };
        change(&mut self.view(), id);
    }

    /// Changes the tab that has a page, if any still does.
    fn change(&self, page: PageId, change: impl FnOnce(&mut Tab)) {
        let Some(id) = self.id_of(page) else { return };
        if let Some(tab) = self.view().tab_mut(id) {
            change(tab);
        }
    }

    fn picture(&self, page: PageId, path: &str, width: u32, height: u32) {
        let found = tab_of_page(&self.view(), page).map(|tab| (tab.id, tab.current.clone()));
        let Some((id, Some(current))) = found else { return };
        let mut bytes = vec![0; width as usize * height as usize * 4];
        let read = std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut bytes));
        current.send(ToEngine::PictureRead { page });
        match read {
            Ok(()) => {
                // Blue first, and the opacity last, which is of no use.
                let pixels =
                    bytes.as_chunks::<4>().0.iter().map(|pixel| u32::from_le_bytes(*pixel) & 0x00ff_ffff).collect();
                self.view().set_frame(id, Frame { width: width as usize, pixels });
            }
            Err(error) => eprintln!("telier-web: ignoring a picture: {error}"),
        }
    }

    /// A page opened a window: it is a new tab, in front if its opener is.
    fn window_opened(&self, page: PageId, opener: PageId) {
        let (client, found, shown, can_add) = {
            let view = self.view();
            let Some(client) = view.engine.client.clone() else { return };
            let found = tab_of_page(&view, opener).map(|tab| tab.id).zip(is_ephemeral_page(&view, opener));
            let shown = found.is_some_and(|(id, _)| id == view.front().id);
            (client, found, shown, view.can_add())
        };
        // Of a page that is no tab's any more, it is not known what it sees.
        let Some((opener, ephemeral)) = found else {
            return Current { client, page, ephemeral: true }.close();
        };
        let current = Current { client, page, ephemeral };
        if !can_add {
            eprintln!("telier-web: a window that a page opened: too many tabs");
            return current.close();
        }
        let tab = Tab { current: Some(current.clone()), ephemeral, ..Tab::default() };
        self.change_tabs(|view| {
            let shown = shown && view.front().id == opener;
            view.add(tab, shown)
        });
        self.fit(page);
    }

    /// A page closed itself, or could not be opened.
    fn page_closed(&self, page: PageId) {
        let found = tab_of_page(&self.view(), page).map(|tab| (tab.id, tab.failed, tab.problem.clone()));
        match found {
            Some((id, true, problem)) => {
                if let Some(tab) = self.view().tab_mut(id) {
                    tab.lose_page(&problem.unwrap_or_default(), &system_folders::runtime_folder());
                }
            }
            Some((id, false, _)) => self.close(id),
            None => {}
        }
    }
}

/// The point of a menu. A link is one that can be opened.
fn place_of(menu: Menu) -> Place {
    let Menu { x, y, link, from, image, selected, editable, can_undo, can_redo } = menu;
    let link = if openable(&link).is_some() { link } else { String::new() };
    Place { x, y, link, image, from, has_selection: !selected.is_empty(), editable, can_undo, can_redo }
}
