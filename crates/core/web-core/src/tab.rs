//! A tab: its page, if it is open, and what is seen of it.

use crate::address::Address;
use crate::frame::Frame;
use crate::history::History;
use crate::menu::Place;
use crate::state::{kept_address, SavedTab};
use std::path::Path;

/// A tab, by a number that is never another's.
pub type TabId = u64;

/// A question of the page (`alert`, `confirm`…), which stops it until it is
/// answered.
pub struct Dialog {
    pub message: String,
    /// Whether it can be refused.
    pub is_question: bool,
    /// Whether it is answered with a text (`prompt`), and which it proposes.
    pub is_prompt: bool,
    pub proposed: String,
}

/// A page of the pane, or the address of one that is not open yet. `Page` is
/// what its engine knows it by.
pub struct Tab<Page> {
    pub id: TabId,
    /// Its page, if it is open.
    pub current: Option<Page>,
    pub frame: Frame,
    pub title: String,
    pub url: String,
    pub dialog: Option<Dialog>,
    /// The menu that the page asked for, until it is open.
    pub menu: Option<Place>,
    /// What is explained of what is under the pointer.
    pub tooltip: String,
    /// Whether text can be written in the page.
    pub editing: bool,
    /// Where what is being composed is: its corner and its size.
    pub composing: Option<(i32, i32, u32, u32)>,
    /// Why there is no page.
    pub problem: Option<String>,
    pub opening: bool,
    pub loading: bool,
    /// Whether its page is, or was, without the profile.
    pub ephemeral: bool,
    pub history: History,
    /// Going to a page the browser did not remember: meanwhile, its list
    /// is not the tab's.
    pub travelling: bool,
    /// Whether what is at its address is the browser's page about an error.
    pub failed: bool,
    /// The address it was last visited at.
    pub arrived_at: String,
    /// The shape of the pointer over the page, by its CSS name.
    pub pointer: String,
}

impl<Page> Default for Tab<Page> {
    fn default() -> Self {
        Self {
            id: 0,
            current: None,
            frame: Frame::default(),
            title: String::new(),
            url: String::new(),
            dialog: None,
            menu: None,
            tooltip: String::new(),
            editing: false,
            composing: None,
            problem: None,
            opening: false,
            loading: false,
            ephemeral: false,
            history: History::default(),
            travelling: false,
            failed: false,
            arrived_at: String::new(),
            pointer: String::new(),
        }
    }
}

impl<Page> Tab<Page> {
    /// Without its page, which fell or closed. What is in the `passing` folder
    /// is not kept.
    pub fn lose_page(&mut self, problem: &str, passing: &Path) {
        let ephemeral = self.ephemeral;
        self.history.lose_page(|url| kept_address(url, ephemeral, passing).is_some());
        (self.current, self.dialog, self.loading) = (None, None, false);
        self.leave_place();
        self.problem = Some(problem.to_string());
    }

    /// What was of where the pointer and the caret were, is not any more.
    pub fn leave_place(&mut self) {
        self.pointer.clear();
        self.tooltip.clear();
        (self.menu, self.composing, self.editing) = (None, None, false);
    }

    /// What is kept of it; nothing if where it is, is not.
    pub fn saved(&self, passing: &Path) -> Option<SavedTab> {
        let kept = |url: &str| kept_address(url, self.ephemeral, passing).is_some();
        let (addresses, current) = self.history.addresses(&self.url, kept)?;
        Some(SavedTab { addresses, current, title: self.title.clone() })
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.url.is_empty() && self.current.is_none() && !self.opening
    }

    /// Whether it has an address that is not open, nor going to be.
    pub fn is_waiting(&self) -> bool {
        self.current.is_none() && !self.opening && self.problem.is_none() && !self.url.is_empty()
    }
}

/// A tab as it was kept, to be opened when it is seen.
pub fn tab_of<Page>(saved: SavedTab) -> Option<Tab<Page>> {
    let address = saved.address()?;
    // To come back is not to visit it again.
    let arrived_at = address.url();
    let history = History::around(&saved.addresses, saved.current);
    let ephemeral = matches!(address, Address::File(_));
    Some(Tab { url: address.url(), title: saved.title, history, ephemeral, arrived_at, ..Tab::default() })
}
