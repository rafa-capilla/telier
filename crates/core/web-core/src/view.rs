//! The tabs of a pane, and what is kept of them: shared between the panel
//! and the thread that hears the browser.

use crate::downloads::Downloads;
use crate::frame::Frame;
use crate::state::{kept_address, openable, SavedTab, State};
use crate::tab::{tab_of, Tab, TabId};
use crate::visited::Visited;
use std::path::{Path, PathBuf};

/// How many tabs a pane can have.
pub const MOST_TABS: usize = 100;
/// How many of the closed ones can come back.
const MOST_CLOSED: usize = 20;

/// `Page` is what the engine knows a page by, and `Engine`, what it keeps of
/// the pane.
pub struct View<Page, Engine> {
    pub engine: Engine,
    /// The folder of what is not kept.
    passing: PathBuf,
    /// Never empty.
    tabs: Vec<Tab<Page>>,
    front: usize,
    last_id: TabId,
    closed: Vec<SavedTab>,
    visited: Visited,
    /// What is kept, as text, until something changes.
    kept: Option<Option<String>>,
    /// Something that could not be done, to say it once.
    pub notice: Option<String>,
    pub downloads: Downloads,
    /// The page's part of the pane, in pixels, and the screen's scale.
    pub size: (u32, u32),
    pub screen_scale: f64,
}

impl<Page, Engine: Default> View<Page, Engine> {
    /// With an empty tab; what is in the folder `passing` is not kept.
    pub fn new(passing: &Path) -> Self {
        let tabs = vec![Tab::default()];
        Self {
            engine: Engine::default(),
            passing: passing.to_path_buf(),
            tabs,
            front: 0,
            last_id: 0,
            closed: Vec::new(),
            visited: Visited::default(),
            kept: None,
            notice: None,
            downloads: Downloads::default(),
            size: (0, 0),
            screen_scale: 0.0,
        }
    }
}

impl<Page, Engine> View<Page, Engine> {
    pub fn tabs(&self) -> &[Tab<Page>] {
        &self.tabs
    }

    pub fn visited(&self) -> &Visited {
        &self.visited
    }

    pub fn tabs_mut(&mut self) -> &mut [Tab<Page>] {
        self.kept = None;
        &mut self.tabs
    }

    pub fn front_index(&self) -> usize {
        self.front
    }

    pub fn front(&self) -> &Tab<Page> {
        &self.tabs[self.front]
    }

    pub fn front_mut(&mut self) -> &mut Tab<Page> {
        self.kept = None;
        &mut self.tabs[self.front]
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab<Page>> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab<Page>> {
        self.kept = None;
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// A frame of tab `id`: it changes nothing that is kept.
    pub fn set_frame(&mut self, id: TabId, frame: Frame) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.frame = frame;
        }
    }

    /// Tab `id` is at its address, with its title: it was visited, if it
    /// was not there already.
    pub fn arrived(&mut self, id: TabId) {
        self.kept = None;
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else { return };
        if tab.failed || kept_address(&tab.url, tab.ephemeral, &self.passing).is_none() {
            tab.arrived_at.clear();
        } else if tab.arrived_at == tab.url {
            self.visited.name(&tab.url, &tab.title);
        } else {
            tab.arrived_at.clone_from(&tab.url);
            self.visited.visit(&tab.url, &tab.title);
        }
    }

    /// What is kept of the pane, as text; nothing if there is nothing.
    pub fn kept(&mut self) -> Option<String> {
        if let Some(kept) = &self.kept {
            return kept.clone();
        }
        let state = self.saved();
        let is_empty = state.tabs.is_empty() && state.visited.is_empty();
        let kept = (!is_empty).then(|| state.text());
        self.kept = Some(kept.clone());
        kept
    }

    pub fn can_add(&self) -> bool {
        self.tabs.len() < MOST_TABS
    }

    /// Adds `tab` after the one in front; it is brought to the front if it
    /// is `shown`.
    pub fn add(&mut self, mut tab: Tab<Page>, shown: bool) -> TabId {
        self.kept = None;
        self.last_id += 1;
        tab.id = self.last_id;
        self.tabs.insert(self.front + 1, tab);
        if shown {
            self.front += 1;
        }
        self.last_id
    }

    /// Brings the tab at `index` to the front. Returns whether it changed.
    pub fn show(&mut self, index: usize) -> bool {
        self.kept = None;
        let changed = index < self.tabs.len() && index != self.front;
        if changed {
            self.front = index;
        }
        changed
    }

    /// The index `steps` tabs after the one in front, around.
    pub fn index_after(&self, forward: bool) -> usize {
        let count = self.tabs.len();
        (self.front + if forward { 1 } else { count - 1 }) % count
    }

    /// Takes a tab out; the last one leaves an empty one in its place.
    pub fn close(&mut self, id: TabId) -> Option<Tab<Page>> {
        self.kept = None;
        let index = self.tabs.iter().position(|tab| tab.id == id)?;
        let tab = self.tabs.remove(index);
        if let Some(saved) = tab.saved(&self.passing) {
            self.closed.push(saved);
            let excess = self.closed.len().saturating_sub(MOST_CLOSED);
            self.closed.drain(..excess);
        }
        if self.front > index || self.front == self.tabs.len() {
            self.front = self.front.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.last_id += 1;
            self.tabs.push(Tab { id: self.last_id, ..Tab::default() });
        }
        Some(tab)
    }

    /// The last tab closed, in front again. Returns whether there was one.
    pub fn reopen(&mut self) -> bool {
        self.kept = None;
        let Some(tab) = self.closed.pop().and_then(tab_of) else { return false };
        let replaces = self.front().is_empty();
        self.add(tab, true);
        if replaces {
            self.tabs.remove(self.front - 1);
            self.front -= 1;
        }
        true
    }

    /// What is kept of the pane, to open it again.
    pub fn saved(&self) -> State {
        let saved: Vec<(bool, SavedTab)> = self
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| Some((index <= self.front, tab.saved(&self.passing)?)))
            .collect();
        let front = saved.iter().filter(|(up_to_front, _)| *up_to_front).count().saturating_sub(1);
        State { tabs: saved.into_iter().map(|(_, tab)| tab).collect(), front, visited: self.visited.clone() }
    }

    /// Takes the tabs that were kept, to be opened when they are seen.
    /// Returns whether there was any.
    pub fn restore(&mut self, state: State) -> bool {
        self.kept = None;
        let front = state.front;
        self.visited = state.visited.only(|url| openable(url).is_some());
        let has_visited = !self.visited.is_empty();
        let mut tabs = Vec::new();
        let mut new_front = 0;
        for (index, saved) in state.tabs.into_iter().take(MOST_TABS).enumerate() {
            if let Some(mut tab) = tab_of(saved) {
                self.last_id += 1;
                tab.id = self.last_id;
                if index <= front {
                    new_front = tabs.len();
                }
                tabs.push(tab);
            }
        }
        if tabs.is_empty() {
            return has_visited;
        }
        (self.tabs, self.front) = (tabs, new_front);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine with nothing of its own.
    type View = super::View<(), ()>;
    type Tab = super::Tab<()>;

    fn empty() -> View {
        View::new(Path::new("/run/user/1"))
    }

    fn at(url: &str) -> Tab {
        Tab { url: url.into(), ..Tab::default() }
    }

    fn view(urls: &[&str]) -> View {
        let mut view = empty();
        view.front_mut().url = urls[0].into();
        for url in &urls[1..] {
            view.add(at(url), true);
        }
        view
    }

    fn urls(view: &View) -> Vec<&str> {
        view.tabs().iter().map(|tab| tab.url.as_str()).collect()
    }

    const URLS: [&str; 3] = ["https://a.b/", "https://c.d/", "https://e.f/"];

    #[test]
    fn tabs_open_after_the_one_in_front() {
        let mut view = view(&URLS[..2]);
        view.show(0);
        view.add(at("behind"), false);
        assert_eq!((urls(&view), view.front_index()), (vec![URLS[0], "behind", URLS[1]], 0));
        assert_eq!((view.index_after(false), view.index_after(true)), (2, 1));
        assert!(!view.show(7) && !view.show(0) && view.show(2));
    }

    #[test]
    fn closing_shows_the_one_that_takes_its_place() {
        let mut view = view(&URLS);
        view.show(1);
        let id = view.front().id;
        assert!(view.close(id).is_some() && view.close(id).is_none());
        assert_eq!(view.front().url, URLS[2]);
        let id = view.front().id;
        view.close(id);
        assert_eq!(view.front().url, URLS[0]);
        // Before the one in front.
        view.add(at("x"), true);
        let first = view.tabs()[0].id;
        view.close(first);
        assert_eq!(view.front().url, "x");
        // The last one.
        let id = view.front().id;
        view.close(id);
        assert_eq!(urls(&view), [""]);
        assert_ne!(view.front().id, id);
    }

    #[test]
    fn what_was_closed_comes_back() {
        let mut view = view(&URLS[..1]);
        assert!(!view.reopen());
        let id = view.front().id;
        view.close(id);
        assert!(view.reopen());
        // In the place of the empty one.
        assert_eq!(urls(&view), [URLS[0]]);
        assert!(view.front().is_waiting());
        let passing = view.add(Tab { ephemeral: true, ..at(URLS[1]) }, true);
        view.close(passing);
        assert!(!view.reopen());
    }

    #[test]
    fn kept_and_restored() {
        let mut view = view(&["about:blank", URLS[0], URLS[1], "", URLS[2]]);
        view.show(2);
        let state = State::parse(&view.saved().text()).unwrap();
        let mut again = empty();
        assert!(again.restore(state));
        assert_eq!((urls(&again), again.front().url.as_str()), (URLS.to_vec(), URLS[1]));
        // In front of none that is kept: the one before.
        view.show(3);
        assert_eq!(view.saved().front, 1);
        view.show(0);
        assert_eq!(view.saved().front, 0);
        assert!(!again.restore(State { tabs: Vec::new(), front: 0, visited: Visited::default() }));
        assert_eq!(again.tabs().len(), 3);
    }

    #[test]
    fn a_page_that_falls() {
        let mut view = view(&URLS[..1]);
        view.front_mut().lose_page("fell", Path::new("/run/user/1"));
        assert!(!view.front().is_waiting());
        assert_eq!(view.saved().tabs.len(), 1);
    }

    #[test]
    fn what_was_visited() {
        let mut view = view(&URLS[..1]);
        let id = view.front().id;
        view.arrived(id);
        view.front_mut().title = "a title".into();
        view.arrived(id);
        let places = view.visited().suggestions("title");
        assert_eq!((places.len(), places[0].visits), (1, 1));
        let mistyped = view.add(Tab { failed: true, ..at(URLS[2]) }, false);
        view.arrived(mistyped);
        assert!(view.visited().suggestions("e.f").is_empty());
        view.close(mistyped);
        view.closed.clear();
        let passing = view.add(Tab { ephemeral: true, ..at(URLS[1]) }, false);
        view.arrived(passing);
        assert!(view.visited().suggestions("c.d").is_empty());
        // With no tab left it is still kept, and restoring does not visit.
        view.close(passing);
        view.close(id);
        let kept = view.kept().unwrap();
        let mut again = empty();
        assert!(again.restore(State::parse(&kept).unwrap()));
        assert_eq!(again.visited().suggestions("title").len(), 1);
        again.reopen();
        assert_eq!(again.kept(), Some(kept));
    }

    #[test]
    fn what_is_kept_follows_the_changes() {
        let mut view = view(&URLS[..1]);
        let first = view.kept();
        let id = view.front().id;
        view.set_frame(id, Frame::default());
        assert_eq!(view.kept(), first);
        view.front_mut().url = URLS[1].into();
        assert_ne!(view.kept(), first);
        assert!(empty().kept().is_none());
    }
}
