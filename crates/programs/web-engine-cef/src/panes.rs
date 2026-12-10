//! The panes that use this engine, of any window, and their pages. It ends a
//! little after the last one leaves.

use crate::handlers::PageClient;
use crate::keeping::keeping;
use crate::page::{Page, Teller};
use crate::picture::Shared;
use crate::tasks;
use cef::*;
use local_sockets::{Connection, Listener, Outbox};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_engine_protocol::{line, parse, FromEngine, PageId, ToEngine, FIRST_OF_ENGINE};

/// How long it stays with no panes.
const IDLE: Duration = Duration::from_secs(3);
/// How often it is looked whether the pages are closed, to end.
const CLOSING: Duration = Duration::from_millis(50);

type PaneId = u64;

#[derive(Default)]
struct State {
    pages: HashMap<(PaneId, PageId), Arc<Page>>,
    /// Every page whose browser is there, or is being made, also those that
    /// no pane wants any more: CEF cannot end before them.
    alive: Vec<Arc<Page>>,
    /// Those that are there.
    panes: Vec<PaneId>,
    /// What is being downloaded, and how to stop it.
    downloads: HashMap<u32, (PaneId, DownloadItemCallback)>,
    /// Those whose pane asked for it, or left.
    stopped: Vec<u32>,
    /// Where it is left until it is whole.
    downloads_folder: PathBuf,
    arrivals: u64,
    /// How many pages there have been: each has a file of its own.
    opened: u64,
    ending: bool,
}

#[derive(Clone, Default)]
pub struct Panes(Arc<Mutex<State>>);

impl Panes {
    /// Never kept while CEF is called: it may call back.
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// With the folder where what is downloaded is left.
    pub fn new(downloads_folder: PathBuf) -> Self {
        Self(Arc::new(Mutex::new(State { downloads_folder, ..State::default() })))
    }

    /// Takes the panes that come.
    pub fn serve(&self, listener: Listener) {
        let panes = self.clone();
        std::thread::spawn(move || {
            for (pane, connection) in (1..).zip(listener.incoming()) {
                match connection.and_then(|connection| Ok((Outbox::new(connection.try_clone()?)?, connection))) {
                    Ok((outbox, reader)) => panes.clone().hear(pane, outbox, reader),
                    Err(error) => eprintln!("telier-web-cef: a pane: {error}"),
                }
            }
        });
        self.end_if_idle();
    }

    fn hear(self, pane: PaneId, outbox: Outbox, reader: Connection) {
        let mut state = self.state();
        state.panes.push(pane);
        state.arrivals += 1;
        drop(state);
        // Never waiting for the pane: the others use this thread too. If it
        // is gone, it is told apart.
        let tell: Teller = Arc::new(move |event: &FromEngine| {
            let _ = outbox.send(line(event), keeping(event));
        });
        std::thread::spawn(move || {
            for text in BufReader::new(reader).lines().map_while(Result::ok) {
                let Some(order) = parse::<ToEngine>(&text) else {
                    eprintln!("telier-web-cef: an order that is not understood");
                    continue;
                };
                let (panes, tell) = (self.clone(), tell.clone());
                tasks::later(move || panes.order(pane, order, tell));
            }
            tasks::later(move || self.gone(pane));
        });
    }

    fn order(&self, pane: PaneId, order: ToEngine, tell: Teller) {
        let key = (pane, order.page());
        match order {
            ToEngine::Open { page, url, ephemeral, width, height, scale } => {
                let is_open = self.state().pages.contains_key(&key);
                if is_open || self.state().ending {
                    return;
                }
                if let Err(error) = self.open(pane, page, &url, ephemeral, (width, height), scale, tell.clone()) {
                    self.forget(pane, page);
                    tell(&FromEngine::Failed { page, url, why: error.to_string() });
                    tell(&FromEngine::Closed { page });
                }
            }
            ToEngine::StopDownload { id, .. } => {
                let number = id.rsplit('-').next().and_then(|number| number.parse().ok());
                number.into_iter().for_each(|number| self.stop_download(pane, number));
            }
            order => {
                let is_close = matches!(order, ToEngine::Close { .. });
                let page = match is_close {
                    true => self.state().pages.remove(&key),
                    false => self.state().pages.get(&key).cloned(),
                };
                if let Some(page) = page {
                    page.order(order);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open(
        &self,
        pane: PaneId,
        id: PageId,
        url: &str,
        ephemeral: bool,
        size: (u32, u32),
        scale: f64,
        tell: Teller,
    ) -> anyhow::Result<()> {
        let page = self.page(pane, Some(id), size, scale, tell)?;
        let context = if ephemeral { Some(new_context()?) } else { None };
        create(&page, url, context)
    }

    /// A page for `pane`, to be given a browser; with a number of the
    /// engine's if it has none.
    pub fn page(
        &self,
        pane: PaneId,
        id: Option<PageId>,
        size: (u32, u32),
        scale: f64,
        tell: Teller,
    ) -> anyhow::Result<Arc<Page>> {
        let number = {
            let mut state = self.state();
            state.opened += 1;
            state.opened
        };
        let name = format!("telier-web-{}-{number}.picture", std::process::id());
        let shared = Shared::new(system_folders::runtime_folder().join(name))?;
        let id = id.unwrap_or(FIRST_OF_ENGINE + number);
        let page = Page::new((self.clone(), pane), id, size, scale, shared, tell);
        let mut state = self.state();
        state.pages.insert((pane, id), page.clone());
        state.alive.push(page.clone());
        drop(state);
        Ok(page)
    }

    /// A page is gone.
    pub fn forget(&self, pane: PaneId, id: PageId) {
        let mut state = self.state();
        state.pages.remove(&(pane, id));
        state.alive.retain(|page| (page.pane, page.id) != (pane, id));
    }

    pub fn downloads_folder(&self) -> PathBuf {
        self.state().downloads_folder.clone()
    }

    /// How a download of `pane` can be stopped, every time CEF says it. It
    /// is now, if it was asked already.
    pub fn downloading(&self, pane: PaneId, number: u32, callback: &DownloadItemCallback) {
        let stops = {
            let mut state = self.state();
            state.downloads.insert(number, (pane, callback.clone()));
            state.stopped.contains(&number) || !state.panes.contains(&pane)
        };
        if stops {
            callback.cancel();
        }
    }

    pub fn downloaded(&self, number: u32) {
        let mut state = self.state();
        state.downloads.remove(&number);
        state.stopped.retain(|other| *other != number);
    }

    fn stop_download(&self, pane: PaneId, number: u32) {
        let callback = {
            let mut state = self.state();
            state.stopped.push(number);
            state.downloads.get(&number).filter(|(its, _)| *its == pane).map(|(_, callback)| callback.clone())
        };
        callback.iter().for_each(ImplDownloadItemCallback::cancel);
    }

    fn gone(&self, pane: PaneId) {
        let pages: Vec<Arc<Page>> = {
            let mut state = self.state();
            state.panes.retain(|other| *other != pane);
            let of_pane: Vec<_> = state.pages.keys().filter(|key| key.0 == pane).copied().collect();
            of_pane.iter().filter_map(|key| state.pages.remove(key)).collect()
        };
        let downloads: Vec<DownloadItemCallback> = self
            .state()
            .downloads
            .values()
            .filter(|(its, _)| *its == pane)
            .map(|(_, callback)| callback.clone())
            .collect();
        downloads.iter().for_each(ImplDownloadItemCallback::cancel);
        pages.iter().for_each(|page| page.close());
        self.end_if_idle();
    }

    /// Ends, if no pane comes in a while.
    fn end_if_idle(&self) {
        let panes = self.clone();
        let arrivals = self.state().arrivals;
        tasks::after(IDLE, move || {
            let is_idle = {
                let state = panes.state();
                state.panes.is_empty() && state.arrivals == arrivals && !state.ending
            };
            if is_idle {
                panes.end();
            }
        });
    }

    /// Closes what is open, and ends.
    pub fn end(&self) {
        let pages: Vec<Arc<Page>> = {
            let mut state = self.state();
            state.ending = true;
            state.pages.clear();
            state.alive.clone()
        };
        pages.iter().for_each(|page| page.close());
        // The browsers take a little to go.
        wait_for(pages, 100);
    }
}

/// Gives a page its browser, at `url`; with the profile if there is no other
/// `context`.
pub fn create(page: &Arc<Page>, url: &str, mut context: Option<RequestContext>) -> anyhow::Result<()> {
    let window = WindowInfo::default().set_as_windowless(Default::default());
    let mut client = PageClient::new(page.clone());
    let made = browser_host_create_browser(
        Some(&window),
        Some(&mut client),
        Some(&url.into()),
        Some(&settings()),
        None,
        context.as_mut(),
    );
    anyhow::ensure!(made != 0, "the engine does not open it");
    Ok(())
}

/// How every page is.
pub fn settings() -> BrowserSettings {
    BrowserSettings { windowless_frame_rate: 60, background_color: 0xffff_ffff, ..Default::default() }
}

/// Where a page that does not see the profile is: in memory, and not another
/// page's, unless it opened it.
fn new_context() -> anyhow::Result<RequestContext> {
    request_context_create_context(Some(&RequestContextSettings::default()), None)
        .ok_or_else(|| anyhow::anyhow!("there is nowhere to open it without the profile"))
}

fn wait_for(pages: Vec<Arc<Page>>, tries: u32) {
    if tries == 0 || pages.iter().all(|page| page.is_gone()) {
        quit_message_loop();
        return;
    }
    tasks::after(CLOSING, move || wait_for(pages, tries - 1));
}
