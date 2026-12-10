//! The pages of a pane's tabs: opening them, going through their history,
//! showing and closing them.

mod choosing;
mod downloading;
mod following;
mod installing;

use crate::client::{profile_folder, Client, MISSING};
use crate::engine::{is_ephemeral_page, is_kept, steps_to, tab_of_page, Current, Tab, View};
use panel_toolkit::Waker;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_core::address::Address;
use web_core::history::Step;
use web_core::opening::{behind, is_ephemeral, Way};
use web_core::state::openable;
use web_core::tab::TabId;
use web_engine_protocol::{PageId, ToEngine};

/// The pages of a pane. Its clones are the same pane.
#[derive(Clone)]
pub struct Pages {
    view: Arc<Mutex<View>>,
    /// One page is opened at a time.
    opening: Arc<Mutex<()>>,
    /// So is the window to choose files.
    choosing: Arc<Mutex<()>>,
    waker: Waker,
    sessions: bool,
    /// Whether newer engines are looked for.
    updates: bool,
}

impl Pages {
    pub fn new(view: Arc<Mutex<View>>, waker: Waker, sessions: bool, updates: bool) -> Self {
        Self { view, opening: Arc::default(), choosing: Arc::default(), waker, sessions, updates }
    }

    fn view(&self) -> MutexGuard<'_, View> {
        self.view.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Opens `address` in the tab in front, without waiting.
    pub fn open(&self, address: Address) {
        let id = self.view().front().id;
        self.open_in(id, address, Way::New);
    }

    /// Opens `address` in tab `id`, without waiting. A file goes in a page
    /// with no profile, so that what an agent writes never sees the user's
    /// sessions.
    fn open_in(&self, id: TabId, address: Address, way: Way) {
        let ephemeral = is_ephemeral(&address, way, self.sessions);
        if let Some(tab) = self.view().tab_mut(id) {
            let has_page_like = tab.current.as_ref().is_some_and(|current| current.ephemeral == ephemeral);
            tab.start_opening(&address, way, ephemeral, has_page_like, &system_folders::runtime_folder());
        }
        self.waker.wake();
        let pages = self.clone();
        std::thread::spawn(move || {
            let _turn = pages.opening.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let result = pages.open_now(id, &address, way, ephemeral);
            if let (Err(problem), Some(tab)) = (result, pages.view().tab_mut(id)) {
                tab.could_not_open(problem);
            }
            pages.waker.wake();
        });
    }

    fn open_now(&self, id: TabId, address: &Address, way: Way, ephemeral: bool) -> Result<(), String> {
        let client = self.client()?;
        let (before, page, (width, height), scale, shown) = {
            let mut view = self.view();
            let Some(tab) = view.tab(id) else { return Ok(()) };
            let (before, shown) = (tab.current.clone(), view.front().id == id);
            (before, view.engine.next_page(), view.size, view.screen_scale, shown)
        };
        let url = address.url();
        match before {
            // To a page that is new, its history is only the tab's.
            Some(current) if current.ephemeral == ephemeral && way == Way::New => {
                current.send(ToEngine::Navigate { page: current.page, url });
            }
            before => {
                let current = Current { client, page, ephemeral };
                if !self.give(id, &current) {
                    // The tab closed meanwhile.
                    return Ok(());
                }
                current.send(ToEngine::Open { page, url, ephemeral, width, height, scale });
                current.send(ToEngine::Show { page, shown });
                // It may have changed since.
                self.fit(page);
                before.iter().for_each(Current::close);
            }
        }
        Ok(())
    }

    /// Tab `id` has a page, new. Returns whether there is such a tab.
    fn give(&self, id: TabId, current: &Current) -> bool {
        let mut view = self.view();
        let Some(tab) = view.tab_mut(id) else { return false };
        tab.current = Some(current.clone());
        (tab.loading, tab.failed, tab.dialog) = (false, false, None);
        tab.leave_place();
        true
    }

    fn client(&self) -> Result<Client, String> {
        let client = self.view().engine.client.clone();
        if let Some(client) = client {
            return Ok(client);
        }
        let profile = profile_folder().ok_or("there is no folder for the profile")?;
        let connected = Client::connect(&profile);
        if connected.as_ref().is_err_and(|error| error == MISSING) {
            self.ask_to_install();
        }
        let (client, events) = connected?;
        self.view().engine.client = Some(client.clone());
        self.follow(events);
        self.look_for_newer();
        Ok(client)
    }

    /// The page in front takes the size of the pane.
    pub fn resize(&self) {
        let page = self.view().front().current.as_ref().map(|current| current.page);
        page.into_iter().for_each(|page| self.fit(page));
    }

    /// A page takes the size of the pane, and gives pictures if it is in
    /// front.
    fn fit(&self, page: PageId) {
        let view = self.view();
        let Some(tab) = tab_of_page(&view, page) else { return };
        let ((width, height), scale) = (view.size, view.screen_scale);
        if let Some(current) = &tab.current {
            current.send(ToEngine::Resize { page, width, height, scale });
            current.send(ToEngine::Show { page, shown: view.front().id == tab.id });
        }
    }

    /// Changes the tabs with `change`, and shows the one left in front: only
    /// it gives pictures, and it is opened if it was waiting to be seen.
    pub fn change_tabs<Output>(&self, change: impl FnOnce(&mut View) -> Output) -> Output {
        let (output, before, front) = {
            let mut view = self.view();
            let before = view.front().id;
            let output = change(&mut view);
            (output, before, view.front().id)
        };
        if before != front {
            let hidden = self.view().tab(before).and_then(|tab| tab.current.clone());
            if let Some(current) = hidden {
                current.send(ToEngine::Show { page: current.page, shown: false });
            }
            self.resize();
            self.open_if_waiting();
        }
        self.waker.wake();
        output
    }

    /// Opens the address of the tab in front, if it is not open.
    pub fn open_if_waiting(&self) {
        let waits = {
            let view = self.view();
            view.front().is_waiting()
        };
        if waits {
            self.open_again();
        }
    }

    /// Opens the address of the tab in front, where it is.
    pub fn open_again(&self) {
        let (id, url, ephemeral) = {
            let view = self.view();
            let front = view.front();
            (front.id, front.url.clone(), front.ephemeral)
        };
        if let Some(address) = openable(&url) {
            self.open_in(id, address, Way::Again { ephemeral });
        }
    }

    /// Opens what a page asks behind it: it goes by the page and `from`, where
    /// who asks in it was; nothing, if it is no tab's any more.
    pub fn open_behind(&self, page: PageId, url: &str, from: &str) {
        let (id, address, way) = {
            let mut view = self.view();
            let Some(ephemeral) = is_ephemeral_page(&view, page) else { return };
            let Some((address, way)) = behind(url, from, ephemeral).filter(|_| view.can_add()) else { return };
            let tab = Tab { url: address.url(), ephemeral, ..Tab::default() };
            (view.add(tab, false), address, way)
        };
        self.open_in(id, address, way);
    }

    /// What is selected in the page in front; it waits a little for it.
    pub fn selected(&self) -> Option<String> {
        let current = self.view().front().current.clone()?;
        self.view().engine.copied = None;
        current.send(ToEngine::Copy { page: current.page });
        for _ in 0..60 {
            let copied = self.view().engine.copied.take();
            if copied.is_some() {
                return copied;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    pub fn close(&self, id: TabId) {
        let closed = self.change_tabs(|view| view.close(id));
        if let Some(current) = closed.and_then(|tab| tab.current) {
            current.close();
        }
    }

    /// Goes one page forward or back.
    pub fn travel(&self, forward: bool) {
        let (id, step, current, index) = {
            let mut view = self.view();
            let tab = view.front_mut();
            if tab.travelling {
                return;
            }
            let (url, ephemeral) = (tab.url.clone(), tab.ephemeral);
            let index = tab.history.index();
            let step = tab.history.step(forward, &url, |url| is_kept(url, ephemeral));
            (tab.id, step, tab.current.clone(), index)
        };
        match (step, current) {
            (Some(Step::Entry(entry)), Some(current)) => {
                let steps = steps_to(entry, index);
                current.send(ToEngine::Travel { page: current.page, steps });
            }
            (Some(Step::Address(url)), _) => match openable(&url) {
                Some(address) => self.open_in(id, address, Way::Again { ephemeral: false }),
                None => eprintln!("telier-web: not an address: {url}"),
            },
            _ => {}
        }
    }
}
