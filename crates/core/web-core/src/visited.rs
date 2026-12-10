//! What was visited in a pane, to suggest it while an address is typed. It
//! is the pane's: no other sees it, and it goes with it.

use serde::{Deserialize, Serialize};

/// How many places are remembered, and suggested.
const KEPT: usize = 500;
pub const SUGGESTED: usize = 6;
/// The longest address remembered.
const LONGEST: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// How many times.
    pub visits: u32,
}

/// The places, the last visited first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Visited(Vec<Place>);

impl Visited {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn visit(&mut self, url: &str, title: &str) {
        if url.len() > LONGEST {
            return;
        }
        let before = self.0.iter().position(|place| place.url == url).map(|index| self.0.remove(index));
        let mut place = before.unwrap_or_else(|| Place { url: url.to_string(), title: String::new(), visits: 0 });
        place.visits = place.visits.saturating_add(1);
        self.0.insert(0, place);
        self.0.truncate(KEPT);
        self.name(url, title);
    }

    /// The title of a place, known after arriving.
    pub fn name(&mut self, url: &str, title: &str) {
        if let Some(place) = self.0.iter_mut().find(|place| place.url == url).filter(|_| !title.is_empty()) {
            place.title = title.chars().take(200).collect();
        }
    }

    /// Only the places that `are_kept`, as many as there can be.
    pub fn only(mut self, are_kept: impl Fn(&str) -> bool) -> Self {
        self.0.retain(|place| are_kept(&place.url) && place.url.len() <= LONGEST);
        self.0.truncate(KEPT);
        self
    }

    /// The half visited last.
    pub fn half(&self) -> Self {
        Self(self.0[..self.0.len() / 2].to_vec())
    }

    /// The places with every word of `typed` in their address or title:
    /// first those whose address starts so, then the most visited, then the
    /// last.
    pub fn suggestions(&self, typed: &str) -> Vec<Place> {
        let typed = typed.trim().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(bool, &Place)> = self
            .0
            .iter()
            .filter_map(|place| {
                let (url, title) = (place.url.to_lowercase(), place.title.to_lowercase());
                let all = words.iter().all(|word| url.contains(word) || title.contains(word));
                all.then(|| (!url.starts_with(&typed) && !shortened(&url).starts_with(shortened(&typed)), place))
            })
            .collect();
        // Stable: those that are equal stay as they were, the last first.
        found.sort_by_key(|(starts_otherwise, place)| (*starts_otherwise, std::cmp::Reverse(place.visits)));
        found.into_iter().take(SUGGESTED).map(|(_, place)| place.clone()).collect()
    }
}

/// `url` as it is typed, without what nobody types.
fn shortened(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.strip_prefix("www.").unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visited() -> Visited {
        let mut visited = Visited::default();
        visited.visit("https://www.rust-lang.org/learn", "Learn Rust");
        visited.visit("https://docs.rs/serde", "serde - Rust");
        visited.visit("https://example.com/rust", "");
        visited.visit("https://docs.rs/serde", "");
        visited
    }

    fn urls(visited: &Visited, typed: &str) -> Vec<String> {
        visited.suggestions(typed).into_iter().map(|place| place.url).collect()
    }

    #[test]
    fn what_starts_so_comes_first() {
        let all = ["https://www.rust-lang.org/learn", "https://docs.rs/serde", "https://example.com/rust"];
        assert_eq!(urls(&visited(), "rust"), all);
        assert_eq!(urls(&visited(), "https://www.rust"), all[..1]);
        assert_eq!(urls(&visited(), "www.rust"), all[..1]);
    }

    #[test]
    fn every_word_in_the_address_or_the_title() {
        assert_eq!(urls(&visited(), " SERDE  docs "), ["https://docs.rs/serde"]);
        assert_eq!(urls(&visited(), "learn rust"), ["https://www.rust-lang.org/learn"]);
        assert!(urls(&visited(), "serde nothing").is_empty());
        assert!(urls(&visited(), "  ").is_empty());
    }

    #[test]
    fn a_place_is_once() {
        let visited = visited();
        assert_eq!(visited.0.len(), 3);
        assert_eq!((visited.0[0].visits, visited.0[0].title.as_str()), (2, "serde - Rust"));
    }

    #[test]
    fn it_has_an_end() {
        let mut visited = Visited::default();
        (0..2000).for_each(|number| visited.visit(&format!("https://a.b/{number}"), ""));
        visited.visit(&format!("https://a.b/{}", "x".repeat(LONGEST)), "");
        assert_eq!((visited.0.len(), visited.0[0].url.as_str()), (KEPT, "https://a.b/1999"));
        assert_eq!(visited.half().0.len(), KEPT / 2);
        assert_eq!(visited.suggestions("a.b").len(), SUGGESTED);
        assert!(visited.only(|_| false).is_empty());
    }
}
