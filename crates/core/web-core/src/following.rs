//! What a tab is left as by what its engine tells of its page.

use crate::history::Entry;
use crate::tab::TabId;
use crate::view::View;

/// Whether it is not what every page starts as.
pub fn is_somewhere(url: &str) -> bool {
    !matches!(url, "" | "about:blank")
}

/// What is done with the page of a tab that started a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stays {
    /// It is where it was.
    There,
    /// It only opened for it: its tab goes, and the page when it ends.
    OnlyDownload,
}

impl<Page, Engine> View<Page, Engine> {
    pub fn loading(&mut self, id: TabId, loading: bool) {
        let Some(tab) = self.tab_mut(id) else { return };
        tab.loading = loading;
        match loading {
            true => (tab.failed, tab.problem) = (false, None),
            false => {
                // Also what was stopped, or is a download, opens no more.
                (tab.opening, tab.travelling) = (false, false);
                if is_somewhere(&tab.url) {
                    self.arrived(id);
                }
            }
        }
    }

    pub fn arrived_at(&mut self, id: TabId, url: &str) {
        let Some(tab) = self.tab_mut(id) else { return };
        if !is_somewhere(url) {
            return;
        }
        (tab.opening, tab.travelling) = (false, false);
        let is_new = tab.url != url;
        tab.url = url.to_string();
        // Within the same page, which does not load.
        if is_new && !tab.loading {
            self.arrived(id);
        }
    }

    /// The list of its page, with what tells each of `urls` apart.
    pub fn history(&mut self, id: TabId, urls: &[String], current: usize, entries: impl Fn(&[String]) -> Vec<Entry>) {
        let Some(tab) = self.tab_mut(id) else { return };
        // Of a page that the tab is leaving, nothing; what every page
        // starts as is not one.
        if tab.travelling || !urls.get(current).is_some_and(|url| is_somewhere(url)) {
            return;
        }
        let blanks = usize::from(urls.len() > 1 && current > 0 && !is_somewhere(&urls[0]));
        tab.history.update(entries(&urls[blanks..]), current - blanks);
        if !tab.opening {
            tab.url.clone_from(&urls[current]);
        }
    }

    pub fn titled(&mut self, id: TabId, title: String) {
        let Some(tab) = self.tab_mut(id) else { return };
        // Until it arrives, it is of where it was.
        if title.is_empty() || tab.opening {
            return;
        }
        tab.title = title;
        if tab.arrived_at == tab.url {
            self.arrived(id);
        }
    }

    pub fn failed(&mut self, id: TabId, why: &str) {
        let Some(tab) = self.tab_mut(id) else { return };
        (tab.failed, tab.problem) = (true, Some(format!("it cannot be opened: {why}")));
        (tab.opening, tab.travelling) = (false, false);
    }

    /// Its page downloads what it was going to: it is where it was; if that
    /// is nowhere, and the page opened by itself, it only opened for it.
    pub fn began_download(&mut self, id: TabId, opened_itself: bool) -> Stays {
        let Some(tab) = self.tab_mut(id) else { return Stays::There };
        match tab.history.current().map(str::to_string) {
            Some(url) if tab.opening => (tab.opening, tab.travelling, tab.url) = (false, false, url),
            Some(_) => {}
            None if opened_itself => return Stays::OnlyDownload,
            None => (tab.opening, tab.travelling) = (false, false),
        }
        Stays::There
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::Tab;
    use std::path::Path;

    type View = super::View<(), ()>;

    fn entries(urls: &[String]) -> Vec<Entry> {
        urls.iter().enumerate().map(|(index, url)| Entry { id: index as i64, url: url.clone() }).collect()
    }

    fn strings(urls: &[&str]) -> Vec<String> {
        urls.iter().map(ToString::to_string).collect()
    }

    /// A view with a tab that is opening an address.
    fn opening(url: &str) -> (View, TabId) {
        let mut view = View::new(Path::new("/run/user/1"));
        let id = view.add(Tab { url: url.into(), opening: true, ..Tab::default() }, true);
        (view, id)
    }

    fn visits(view: &View, what: &str) -> u32 {
        view.visited().suggestions(what).iter().map(|place| place.visits).sum()
    }

    #[test]
    fn a_page_that_loads_is_visited_once() {
        let (mut view, id) = opening("https://a.b/");
        view.loading(id, true);
        view.arrived_at(id, "https://a.b/");
        view.titled(id, "a title".into());
        view.history(id, &strings(&["https://a.b/"]), 0, entries);
        view.loading(id, false);
        let tab = view.front();
        assert!(!tab.opening && !tab.loading && tab.title == "a title");
        assert_eq!(visits(&view, "title"), 1);
        // Within the same page.
        view.arrived_at(id, "https://a.b/#part");
        assert_eq!((view.front().url.as_str(), visits(&view, "a.b")), ("https://a.b/#part", 2));
    }

    #[test]
    fn while_it_loads_it_is_not_there_yet() {
        let (mut view, id) = opening("https://a.b/");
        view.loading(id, true);
        // It redirects, and then it fails: neither was visited.
        view.arrived_at(id, "https://c.d/");
        assert_eq!(visits(&view, "c.d"), 0);
        view.failed(id, "no answer");
        view.loading(id, false);
        assert_eq!(visits(&view, "c.d"), 0);
    }

    #[test]
    fn what_every_page_starts_as_is_nowhere() {
        let (mut view, id) = opening("https://a.b/");
        view.arrived_at(id, "about:blank");
        view.titled(id, "about:blank".into());
        view.history(id, &strings(&["about:blank"]), 0, entries);
        let tab = view.front();
        assert!(tab.opening && tab.title.is_empty() && tab.url == "https://a.b/");
        assert_eq!(tab.history.current(), None);
        // Nor is it in the list of a window that a page opened.
        view.history(id, &strings(&["about:blank", "https://a.b/"]), 1, entries);
        assert_eq!((view.front().history.current(), view.front().history.index()), (Some("https://a.b/"), 0));
    }

    #[test]
    fn the_list_of_a_page_that_is_left_is_not_the_tabs() {
        let (mut view, id) = opening("https://a.b/");
        view.front_mut().travelling = true;
        view.history(id, &strings(&["https://old/"]), 0, entries);
        assert_eq!(view.front().history.current(), None);
        view.arrived_at(id, "https://a.b/");
        view.history(id, &strings(&["https://a.b/"]), 0, entries);
        assert_eq!(view.front().history.current(), Some("https://a.b/"));
    }

    #[test]
    fn one_that_fails_is_not_visited_until_it_loads() {
        let (mut view, id) = opening("https://a.b/");
        view.loading(id, true);
        view.failed(id, "no such name");
        view.loading(id, false);
        assert!(view.front().failed && !view.front().opening);
        assert_eq!(view.front().problem.as_deref(), Some("it cannot be opened: no such name"));
        assert_eq!(visits(&view, "a.b"), 0);
        view.loading(id, true);
        assert!(!view.front().failed && view.front().problem.is_none());
        view.loading(id, false);
        assert_eq!(visits(&view, "a.b"), 1);
    }

    #[test]
    fn a_download_leaves_the_page_where_it_was() {
        let (mut view, id) = opening("https://a.b/");
        view.arrived_at(id, "https://a.b/");
        view.history(id, &strings(&["https://a.b/"]), 0, entries);
        (view.front_mut().opening, view.front_mut().url) = (true, "https://a.b/file.zip".into());
        assert_eq!(view.began_download(id, false), Stays::There);
        assert!(!view.front().opening && view.front().url == "https://a.b/");
    }

    #[test]
    fn a_page_that_only_opened_for_a_download() {
        let (mut view, id) = opening("https://a.b/file.zip");
        assert_eq!(view.began_download(id, true), Stays::OnlyDownload);
        // The user opened it: its tab stays.
        assert_eq!(view.began_download(id, false), Stays::There);
        assert!(!view.front().opening);
    }

    #[test]
    fn a_tab_that_is_gone() {
        let (mut view, id) = opening("https://a.b/");
        view.close(id);
        view.loading(id, true);
        view.arrived_at(id, "https://c.d/");
        view.titled(id, "title".into());
        view.failed(id, "why");
        view.history(id, &strings(&["https://c.d/"]), 0, entries);
        assert_eq!(view.began_download(id, true), Stays::There);
        assert_eq!(view.front().url, "");
    }
}
