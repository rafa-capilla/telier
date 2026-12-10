//! Where a tab has been: what its browser remembers, and around it what was
//! there before, which a page that is new to the browser does not have.

/// How many addresses are kept on each side.
const KEPT: usize = 50;

/// A page the browser remembers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: i64,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    past: Vec<String>,
    /// What the browser has, and which it shows.
    entries: Vec<Entry>,
    index: usize,
    future: Vec<String>,
}

/// How to go to another page of the history.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The browser has it.
    Entry(i64),
    /// It is to be opened again.
    Address(String),
}

impl History {
    /// The history of a tab to open at `addresses[current]`.
    pub fn around(addresses: &[String], current: usize) -> Self {
        let past = addresses.iter().take(current).cloned().collect();
        let future = addresses.iter().skip(current + 1).cloned().collect();
        Self { past, future, ..Self::default() }
    }

    /// The browser's list, as it is now. Going somewhere new forgets what
    /// was ahead.
    pub fn update(&mut self, entries: Vec<Entry>, index: usize) {
        if let (Some(before), Some(now)) = (self.entries.last(), entries.last()) {
            // Somewhere new is at the end; a page that replaces itself stays
            // where it was.
            let is_new = now.id != before.id && index + 1 == entries.len();
            let replaced = entries.len() == self.entries.len() && index == self.index;
            if is_new && !replaced {
                self.future.clear();
            }
        }
        self.index = index.min(entries.len().saturating_sub(1));
        self.entries = entries;
    }

    /// The address that the engine is at.
    pub fn current(&self) -> Option<&str> {
        self.entries.get(self.index).map(|entry| entry.url.as_str())
    }

    /// Which of the engine's it is at.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0 || !self.past.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.entries.len() || !self.future.is_empty()
    }

    /// Goes one page back or forward. When the browser does not have it,
    /// what it has, at `current` if it has nothing, goes to the other side,
    /// but for what is not to be `kept`.
    pub fn step(&mut self, forward: bool, current: &str, kept: impl Fn(&str) -> bool) -> Option<Step> {
        let next = if forward { self.index.checked_add(1) } else { self.index.checked_sub(1) };
        if let Some(entry) = next.and_then(|next| self.entries.get(next)) {
            return Some(Step::Entry(entry.id));
        }
        let address = match forward {
            true if !self.future.is_empty() => self.future.remove(0),
            true => return None,
            false => self.past.pop()?,
        };
        let urls = self.urls(current).into_iter().filter(|url| kept(url));
        match forward {
            true => self.past.extend(urls),
            false => drop(self.future.splice(0..0, urls)),
        }
        (self.entries, self.index) = (Vec::new(), 0);
        Some(Step::Address(address))
    }

    fn urls(&self, current: &str) -> Vec<String> {
        match self.entries.is_empty() {
            true => vec![current.to_string()],
            false => self.entries.iter().map(|entry| entry.url.clone()).collect(),
        }
    }

    /// Its page goes, to open another address after it.
    pub fn leave(&mut self, current: &str, kept: impl Fn(&str) -> bool) {
        let urls = self.urls(current);
        self.past.extend(urls.into_iter().take(self.index + 1).filter(|url| kept(url)));
        self.future.clear();
        (self.entries, self.index) = (Vec::new(), 0);
    }

    /// Its page went, and the same address is to be opened again.
    pub fn lose_page(&mut self, kept: impl Fn(&str) -> bool) {
        let entries = std::mem::take(&mut self.entries);
        let urls = |entries: &[Entry]| -> Vec<String> {
            entries.iter().map(|entry| entry.url.clone()).filter(|url| kept(url)).collect()
        };
        let index = std::mem::take(&mut self.index);
        self.past.extend(urls(&entries[..index.min(entries.len())]));
        self.future.splice(0..0, urls(entries.get(index + 1..).unwrap_or_default()));
    }

    /// Every address that is to be `kept`, in order (those around were
    /// already), and the one it is at;
    /// nothing if that one is not.
    pub fn addresses(&self, current: &str, kept: impl Fn(&str) -> bool) -> Option<(Vec<String>, usize)> {
        let urls = self.urls(current);
        let at = urls.get(self.index)?;
        if !kept(at) {
            return None;
        }
        let before: Vec<&String> = self.past.iter().chain(urls[..self.index].iter().filter(|url| kept(url))).collect();
        let after = urls[self.index + 1..].iter().filter(|url| kept(url)).chain(&self.future);
        let before = &before[before.len().saturating_sub(KEPT)..];
        let current = before.len();
        let all = before.iter().copied().chain([at]).chain(after.take(KEPT)).cloned().collect();
        Some((all, current))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(text: &str) -> Vec<Entry> {
        text.chars().map(|letter| Entry { id: letter as i64, url: letter.to_string() }).collect()
    }

    fn all(history: &History) -> (String, usize) {
        let (addresses, current) = history.addresses("", |_| true).unwrap();
        (addresses.concat(), current)
    }

    fn restored() -> History {
        let texts: Vec<String> = "abc".chars().map(String::from).collect();
        let mut history = History::around(&texts, 1);
        history.update(entries("b"), 0);
        history
    }

    #[test]
    fn the_browser_goes_where_it_can() {
        let mut history = History::default();
        history.update(entries("abc"), 1);
        assert!(history.can_go_back() && history.can_go_forward());
        assert_eq!(history.step(false, "b", |_| true), Some(Step::Entry('a' as i64)));
        assert_eq!(history.step(true, "b", |_| true), Some(Step::Entry('c' as i64)));
        history.update(entries("abc"), 0);
        assert_eq!(history.step(false, "a", |_| true), None);
    }

    #[test]
    fn what_was_restored_is_around_it() {
        let mut history = restored();
        assert_eq!(all(&history), ("abc".into(), 1));
        assert_eq!(history.step(false, "b", |_| true), Some(Step::Address("a".into())));
        history.update(entries("a"), 0);
        assert_eq!(all(&history), ("abc".into(), 0));
        assert!(!history.can_go_back());
        assert_eq!(history.step(true, "a", |_| true), Some(Step::Address("b".into())));
        history.update(entries("b"), 0);
        assert_eq!(history.step(true, "b", |_| true), Some(Step::Address("c".into())));
        history.update(entries("c"), 0);
        assert_eq!(all(&history), ("abc".into(), 2));
    }

    #[test]
    fn somewhere_new_forgets_what_was_ahead() {
        let mut history = restored();
        history.update(entries("bx"), 1);
        assert_eq!(all(&history), ("abx".into(), 2));
        // Back, and somewhere new: as long as before.
        let mut history = restored();
        history.future = vec!["z".into()];
        history.entries = entries("bx");
        history.index = 0;
        history.update(entries("by"), 1);
        assert_eq!(all(&history), ("aby".into(), 2));
    }

    #[test]
    fn moving_or_replacing_itself_does_not() {
        let mut history = restored();
        history.update(entries("r"), 0);
        assert_eq!(all(&history), ("arc".into(), 1));
        let mut history = restored();
        history.entries = entries("bx");
        history.index = 1;
        history.update(entries("bx"), 0);
        assert_eq!(all(&history), ("abxc".into(), 1));
    }

    #[test]
    fn a_page_that_goes() {
        let mut history = restored();
        history.update(entries("b"), 0);
        history.lose_page(|_| true);
        assert_eq!(history.addresses("b", |_| true).unwrap().0.concat(), "abc");
        history.leave("b", |_| true);
        assert_eq!(history.addresses("n", |_| true).unwrap().0.concat(), "abn");
        assert!(!history.can_go_forward());
    }

    #[test]
    fn what_is_not_kept_is_left_out() {
        let mut history = History::default();
        history.update(entries("axb"), 2);
        let no_x = |url: &str| url != "x";
        assert_eq!(history.addresses("", no_x), Some((vec!["a".into(), "b".into()], 1)));
        history.update(entries("axb"), 1);
        assert_eq!(history.addresses("", no_x), None);
        history.update(entries("axb"), 2);
        history.leave("", no_x);
        assert_eq!(history.past, ["a", "b"]);
    }

    #[test]
    fn it_has_an_end() {
        let many: Vec<String> = (0..500).map(|number| number.to_string()).collect();
        let (addresses, current) = History::around(&many, 250).addresses("250", |_| true).unwrap();
        assert_eq!((addresses.len(), current), (2 * KEPT + 1, KEPT));
        assert_eq!(addresses[current], "250");
    }
}
