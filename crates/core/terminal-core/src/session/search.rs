//! The search bar: what is typed in it and where in the matches it is.

use crate::engine::{Engine, Found};

#[derive(Default)]
pub struct SearchBar {
    pub query: String,
    pub found: Found,
}

/// What a key does in the search bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchKey {
    Close,
    /// To the next match, older (up) or newer.
    Step {
        older: bool,
    },
    Erase,
    Type(String),
}

impl SearchBar {
    /// Applies a key; false if it closes the bar.
    pub fn key(&mut self, key: SearchKey, engine: &mut dyn Engine) -> bool {
        match key {
            SearchKey::Close => {
                engine.search("");
                engine.clear_selection();
                return false;
            }
            SearchKey::Step { older } => engine.search_step(older),
            SearchKey::Erase => {
                self.query.pop();
                self.search_again(engine);
            }
            SearchKey::Type(text) => {
                self.query.push_str(&text);
                self.search_again(engine);
            }
        }
        true
    }

    fn search_again(&self, engine: &mut dyn Engine) {
        engine.search(&self.query);
        engine.search_step(true);
    }
}
