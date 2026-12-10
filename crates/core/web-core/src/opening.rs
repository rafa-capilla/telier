//! Opening an address in a tab: whether it sees the profile, and what becomes
//! of where the tab was. What an agent writes to a file never sees the user's
//! sessions, and the web never opens a file.

use crate::address::Address;
use crate::state::{kept_address, openable};
use crate::tab::Tab;
use std::path::Path;

/// How an address is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// After where the tab is.
    New,
    /// Where the tab is already: its history says so. Without the profile
    /// if it was `ephemeral`.
    Again { ephemeral: bool },
}

/// Whether `address` is opened without the profile, which is used if there
/// are `sessions`.
pub fn is_ephemeral(address: &Address, way: Way, sessions: bool) -> bool {
    let forced = way == Way::Again { ephemeral: true };
    forced || !sessions || matches!(address, Address::File(_))
}

/// What a page opens behind it, if it can: never a file from the web, nor
/// with a profile that the page does not see. It goes by who asks, not by its
/// tab, which may be on its way to another place: `from` is where that was,
/// and the page is `ephemeral` or not.
pub fn behind(url: &str, from: &str, ephemeral: bool) -> Option<(Address, Way)> {
    let address = openable(url)?;
    let is_file = matches!(openable(from), Some(Address::File(_)));
    let allowed = is_file || matches!(address, Address::Web(_));
    allowed.then_some((address, Way::Again { ephemeral }))
}

impl<Page> Tab<Page> {
    /// It starts opening `address`. `has_page_like` says whether the page it
    /// has is, as the new one, `ephemeral` or not: then that page goes on, and
    /// its list with it.
    pub fn start_opening(&mut self, address: &Address, way: Way, ephemeral: bool, has_page_like: bool, passing: &Path) {
        // One that is opening will have its page, and what it opens in its list.
        let goes_on = match self.opening {
            true => self.ephemeral == ephemeral,
            false => has_page_like,
        };
        match way {
            Way::New if !goes_on => {
                let (url, was_ephemeral) = (self.url.clone(), self.ephemeral);
                self.history.leave(&url, |url| kept_address(url, was_ephemeral, passing).is_some());
            }
            Way::New => {}
            Way::Again { .. } => self.travelling = true,
        }
        if way == Way::New {
            self.title.clear();
        }
        (self.opening, self.problem, self.dialog) = (true, None, None);
        (self.url, self.ephemeral) = (address.url(), ephemeral);
    }

    /// It could not be opened.
    pub fn could_not_open(&mut self, problem: String) {
        (self.opening, self.travelling, self.problem) = (false, false, Some(problem));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSING: &str = "/run/user/1";

    fn web(url: &str) -> Address {
        Address::Web(url.into())
    }

    fn file() -> Address {
        Address::File(if cfg!(windows) { "C:\\user\\page.html" } else { "/home/user/page.html" }.into())
    }

    fn at(url: &str, ephemeral: bool) -> Tab<()> {
        Tab { url: url.into(), ephemeral, ..Tab::default() }
    }

    #[test]
    fn who_sees_the_profile() {
        let again = |ephemeral| Way::Again { ephemeral };
        for (address, way, sessions, expected) in [
            (web("https://a.b/"), Way::New, true, false),
            (web("https://a.b/"), again(false), true, false),
            (web("https://a.b/"), again(true), true, true),
            (web("https://a.b/"), Way::New, false, true),
            (file(), Way::New, true, true),
            (file(), again(false), true, true),
        ] {
            assert_eq!(is_ephemeral(&address, way, sessions), expected, "{address:?} {way:?} {sessions}");
        }
    }

    #[test]
    fn what_a_page_opens_behind() {
        let web_page = "https://a.b/";
        let (address, way) = behind("https://c.d/", web_page, false).unwrap();
        assert_eq!((address, way), (web("https://c.d/"), Way::Again { ephemeral: false }));
        for refused in ["file:///etc/passwd", "javascript:alert(1)", "chrome://settings", "", "c.d"] {
            assert_eq!(behind(refused, web_page, false), None, "{refused}");
            // Nor without the profile.
            assert_eq!(behind(refused, web_page, true), None, "{refused}");
        }
        // A file opens another, and what it opens does not see the profile.
        let file_page = &file().url();
        let (address, way) = behind(&file_page.replace("page", "other"), file_page, true).unwrap();
        assert!(matches!(address, Address::File(_)) && is_ephemeral(&address, way, true));
        let (address, way) = behind("https://c.d/", file_page, true).unwrap();
        assert!(is_ephemeral(&address, way, true));
        // Who asks from nowhere known is not a file.
        for nowhere in ["", "about:blank", "about:srcdoc", "data:text/html,x"] {
            assert_eq!(behind("file:///etc/passwd", nowhere, true), None, "{nowhere}");
        }
    }

    #[test]
    fn a_new_address_forgets_the_title_and_the_problem() {
        let mut tab = at("https://a.b/", false);
        (tab.title, tab.problem) = ("a".into(), Some("fell".into()));
        tab.start_opening(&web("https://c.d/"), Way::New, false, true, Path::new(PASSING));
        assert!(tab.opening && !tab.travelling && tab.problem.is_none());
        assert_eq!((tab.title.as_str(), tab.url.as_str()), ("", "https://c.d/"));
        // Its page goes on: what it was at is in its list, not left behind.
        assert!(!tab.history.can_go_back());
        tab.could_not_open("no engine".into());
        assert_eq!((tab.opening, tab.problem.as_deref()), (false, Some("no engine")));
    }

    #[test]
    fn another_page_leaves_the_list_behind_if_it_is_kept() {
        let mut tab = at("https://a.b/", false);
        tab.start_opening(&file(), Way::New, true, false, Path::new(PASSING));
        assert!(tab.history.can_go_back() && tab.ephemeral);
        // What is not kept, is not.
        let mut tab = at("https://a.b/", true);
        tab.start_opening(&web("https://c.d/"), Way::New, false, false, Path::new(PASSING));
        assert!(!tab.history.can_go_back());
    }

    #[test]
    fn one_that_is_opening_is_as_the_page_it_will_have() {
        let mut tab = Tab { opening: true, ..at("https://a.b/", false) };
        tab.start_opening(&web("https://c.d/"), Way::New, false, false, Path::new(PASSING));
        assert!(!tab.history.can_go_back());
        tab.start_opening(&file(), Way::New, true, true, Path::new(PASSING));
        assert!(tab.history.can_go_back());
    }

    #[test]
    fn again_keeps_the_title_and_travels() {
        let mut tab = Tab { title: "a".into(), ..at("https://a.b/", false) };
        let way = Way::Again { ephemeral: false };
        tab.start_opening(&web("https://a.b/"), way, false, false, Path::new(PASSING));
        assert!(tab.travelling && tab.title == "a" && !tab.history.can_go_back());
    }
}
