//! What the pane knows of its engine, and of the pages it has there.

use crate::client::Client;
use cef_installing::{Progress, Release};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use web_core::history::Entry;
use web_engine_protocol::{PageId, ToEngine};

pub type Tab = web_core::tab::Tab<Current>;
pub type View = web_core::view::View<Current, Engine>;

/// How it is with what the engine runs on (CEF).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Install {
    /// Nothing to say.
    #[default]
    None,
    /// It is not there, and the user is asked.
    Asking,
    /// Another pane is installing it.
    Elsewhere,
    Going(Progress),
    Failed(String),
    /// A newer one is there, for the next time.
    NewerReady,
    NewerFailed(String),
}

#[derive(Default)]
pub struct Engine {
    pub install: Install,
    pub stops_install: Arc<AtomicBool>,
    /// A newer one that can be installed.
    pub newer: Option<Release>,
    pub client: Option<Client>,
    pub last_page: PageId,
    /// Pages with no tab, that only opened for a download which is going.
    pub only_download: Vec<Current>,
    /// What the page that was asked has selected.
    pub copied: Option<String>,
}

impl Engine {
    pub fn next_page(&mut self) -> PageId {
        self.last_page += 1;
        self.last_page
    }
}

/// The page of a tab, in the engine.
#[derive(Clone)]
pub struct Current {
    pub client: Client,
    pub page: PageId,
    /// Without the profile: what it stores is forgotten.
    pub ephemeral: bool,
}

impl Current {
    pub fn send(&self, order: ToEngine) {
        self.client.send(&order);
    }

    pub fn close(&self) {
        self.send(ToEngine::Close { page: self.page });
    }
}

/// The tab that has a page.
pub fn tab_of_page(view: &View, page: PageId) -> Option<&Tab> {
    view.tabs().iter().find(|tab| tab.current.as_ref().is_some_and(|current| current.page == page))
}

/// Whether a page is without the profile; none, if it is no tab's. The tab
/// itself may say otherwise, while it opens something else.
pub fn is_ephemeral_page(view: &View, page: PageId) -> Option<bool> {
    tab_of_page(view, page)?.current.as_ref().map(|current| current.ephemeral)
}

/// Whether `url` is kept, from a page that sees the profile or an
/// `ephemeral` one.
pub fn is_kept(url: &str, ephemeral: bool) -> bool {
    web_core::state::kept_address(url, ephemeral, &system_folders::runtime_folder()).is_some()
}

const INDEX_BITS: u32 = 16;

/// The history that the engine gives, with a number for each page that says
/// where it is and is another if another page takes its place.
pub fn entries(urls: &[String]) -> Vec<Entry> {
    let number = |index: usize, url: &String| {
        // FNV-1a.
        let hash = url
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
        ((hash >> (INDEX_BITS + 1)) << INDEX_BITS | (index as u64 & ((1 << INDEX_BITS) - 1))) as i64
    };
    urls.iter().enumerate().map(|(index, url)| Entry { id: number(index, url), url: url.clone() }).collect()
}

/// How many pages forward the one with a number is.
pub fn steps_to(entry: i64, index: usize) -> i32 {
    let place = entry & ((1 << INDEX_BITS) - 1);
    place as i32 - index as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_history() {
        let urls = |text: &str| -> Vec<String> { text.chars().map(String::from).collect() };
        let (before, after) = (entries(&urls("abc")), entries(&urls("ad")));
        assert_eq!(before[0], after[0]);
        assert_ne!(before[1].id, after[1].id);
        assert_eq!([steps_to(before[0].id, 2), steps_to(before[2].id, 1)], [-2, 1]);
    }
}
