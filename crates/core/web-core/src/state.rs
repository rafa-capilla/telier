//! What a pane has open, as it is kept to open it again: its tabs, each
//! with the addresses of its history.

use crate::address::Address;
use crate::visited::Visited;
use panel_protocol::MAX_STATE;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub tabs: Vec<SavedTab>,
    /// The tab in front.
    pub front: usize,
    #[serde(default, skip_serializing_if = "Visited::is_empty")]
    pub visited: Visited,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    pub addresses: Vec<String>,
    /// The address it is at.
    pub current: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

impl State {
    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    /// As text; if it is too long to be kept, without what was visited
    /// first, or what each tab went through.
    pub fn text(&self) -> String {
        let text = |state: &Self| serde_json::to_string(state).unwrap_or_default();
        let whole = text(self);
        if whole.len() <= MAX_STATE {
            return whole;
        }
        if !self.visited.is_empty() {
            let visited = self.visited.half();
            return Self { visited, ..self.clone() }.text();
        }
        let tabs = self.tabs.iter().map(SavedTab::without_history).collect();
        text(&Self { tabs, front: self.front, visited: Visited::default() })
    }
}

impl SavedTab {
    /// Where it is, if it can be opened.
    pub fn address(&self) -> Option<Address> {
        openable(self.addresses.get(self.current)?)
    }

    fn without_history(&self) -> Self {
        let addresses = self.addresses.get(self.current).cloned().into_iter().collect();
        Self { addresses, current: 0, title: self.title.clone() }
    }
}

/// `url` if it is of the web or a file, as a whole.
pub fn openable(url: &str) -> Option<Address> {
    let is_whole = url.contains("://");
    Address::of_url(url).ok().filter(|_| is_whole)
}

/// `url` as it is kept, from a page that sees the profile or an `ephemeral`
/// one. Not what is in the `passing` folder, delivered with no file of its
/// own, which goes with the window; nor a page of the web reached without the profile, which would
/// open with it.
pub fn kept_address(url: &str, ephemeral: bool, passing: &Path) -> Option<Address> {
    let address = openable(url)?;
    match &address {
        Address::Web(_) => (!ephemeral).then_some(address),
        Address::File(path) => {
            let path = Path::new(path);
            let is_passing = path.starts_with(passing);
            (!is_passing).then_some(address)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSING: &str = if cfg!(windows) { "C:/run/user/1" } else { "/run/user/1" };
    const A_FILE: &str = if cfg!(windows) { "file:///C:/u/a%20b.pdf" } else { "file:///home/u/a%20b.pdf" };

    fn kept_address(url: &str, ephemeral: bool) -> Option<Address> {
        super::kept_address(url, ephemeral, Path::new(PASSING))
    }

    fn tab(url: &str) -> SavedTab {
        SavedTab { addresses: vec![url.into()], current: 0, title: "a title".into() }
    }

    #[test]
    fn the_address_comes_back() {
        for url in ["https://example.com/a?b=1#c", A_FILE] {
            let state = State { tabs: vec![tab(url)], front: 0, visited: Visited::default() };
            let again = State::parse(&state.text()).unwrap();
            assert_eq!(again, state);
            assert_eq!(again.tabs[0].address(), kept_address(url, false));
        }
        // As the first version kept it.
        let first = r#"{"tabs":[{"addresses":["https://a.b"],"current":0}],"front":0}"#;
        assert!(State::parse(first).unwrap().tabs[0].address().is_some());
    }

    #[test]
    fn too_long_for_the_host() {
        let long = format!("https://a.b/{}", "x".repeat(MAX_STATE / 3));
        let tab = SavedTab {
            addresses: vec![long.clone(), long.clone(), long.clone(), "https://c.d/".into()],
            current: 3,
            title: String::new(),
        };
        let text = State { tabs: vec![tab], front: 0, visited: Visited::default() }.text();
        assert!(text.len() < MAX_STATE);
        assert_eq!(State::parse(&text).unwrap().tabs[0].addresses, ["https://c.d/"]);
    }

    #[test]
    fn what_was_visited_first_is_let_go() {
        let mut visited = Visited::default();
        for number in 0..500 {
            visited.visit(&format!("https://a.b/{number}/{}", "x".repeat(1500)), "");
        }
        let text = State { tabs: vec![tab("https://a.b/")], front: 0, visited }.text();
        assert!(text.len() < MAX_STATE);
        let state = State::parse(&text).unwrap();
        assert_eq!((state.visited.suggestions("a.b/499").len(), state.visited.suggestions("a.b/0/").len()), (1, 0));
        assert_eq!(state.tabs, [tab("https://a.b/")]);
    }

    #[test]
    fn what_is_not_kept() {
        let received = Path::new(PASSING).join("telier-1-received/a.html");
        for url in ["", "about:blank", "chrome://settings", "data:text/html,a", "javascript:alert(1)"] {
            assert_eq!(kept_address(url, false), None, "{url}");
        }
        let received = format!("/{}", received.display().to_string().replace('\\', "/").trim_start_matches('/'));
        assert_eq!(kept_address(&format!("file://{received}"), true), None);
        assert_eq!(kept_address("https://example.com", true), None);
        assert!(kept_address(A_FILE, true).is_some());
    }

    #[test]
    fn what_cannot_be_opened_is_not() {
        for text in [
            "",
            "{}",
            r#"{"tabs":[],"front":0}"#,
            r#"{"tabs":[{"addresses":["https://a.b"],"current":1}],"front":0}"#,
            r#"{"tabs":[{"addresses":["javascript:alert(1)"],"current":0}],"front":0}"#,
            r#"{"tabs":[{"addresses":["chrome://settings"],"current":0}],"front":0}"#,
        ] {
            assert_eq!(State::parse(text).and_then(|state| state.tabs.first()?.address()), None, "{text}");
        }
    }
}
