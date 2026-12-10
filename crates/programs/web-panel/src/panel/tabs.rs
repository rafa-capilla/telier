//! The tabs of the pane: their keys, and the pointer on their bar.

use super::{Held, Web};
use crate::engine::{Tab, View};
use panel_toolkit::{KeyInput, MouseAction, MouseInput};
use std::path::Path;
use web_core::address::Address;
use web_toolbar::bar::Bar;
use web_toolbar::field::Field;
use web_toolbar::tab_bar::{self, TabAction, TabBar};

impl Web {
    /// Changes the tabs. What was being typed was for the one in front.
    fn change_tabs<Output>(&mut self, change: impl FnOnce(&mut View) -> Output) {
        self.stop_typing();
        if let Some(pages) = &self.pages {
            pages.change_tabs(change);
        }
        self.lay_out();
    }

    fn new_tab(&mut self) {
        if !self.view().can_add() {
            return;
        }
        self.change_tabs(|view| view.add(Tab::default(), true));
        self.typing = Some(Field::default());
    }

    /// Shows `address`: in the tab that has it, if one does; else in a new
    /// tab with `new_tab` (unless the one in front is empty, or there is no
    /// room for one), or in the one in front.
    pub(super) fn open_in_tab(&mut self, address: Address, new_tab: bool) {
        let url = address.url();
        let (shown, room) = {
            let view = self.view();
            let shown = view.tabs().iter().position(|tab| tab.url == url);
            (shown, new_tab && !view.front().is_empty() && view.can_add())
        };
        if let Some(index) = shown {
            return self.change_tabs(|view| view.show(index));
        }
        if room {
            self.change_tabs(|view| view.add(Tab::default(), true));
        }
        if let Some(pages) = &self.pages {
            pages.open(address);
        }
        self.stop_typing();
    }

    fn close_tab(&mut self, index: usize) {
        let id = self.view().tabs().get(index).map(|tab| tab.id);
        if let (Some(id), Some(pages)) = (id, &self.pages) {
            pages.close(id);
        }
        self.stop_typing();
        self.lay_out();
        let is_empty = self.view().front().is_empty();
        if is_empty {
            self.typing = Some(Field::default());
        }
    }

    /// The keys of the tabs. Returns whether it was one.
    pub(super) fn tab_key(&mut self, key: &KeyInput) -> bool {
        if !key.ctrl || key.alt {
            return false;
        }
        let letter = key.text.as_deref().map(str::to_lowercase);
        match (key.key.as_deref(), letter.as_deref()) {
            (Some("Tab"), _) => {
                let index = self.view().index_after(!key.shift);
                self.change_tabs(|view| view.show(index));
            }
            (_, Some("t")) if key.shift => self.change_tabs(|view| view.reopen()),
            (_, Some("t")) => self.new_tab(),
            (_, Some("w")) if !key.shift => {
                let index = self.view().front_index();
                self.close_tab(index);
            }
            _ => return false,
        }
        true
    }

    /// The pointer on the tabs, or held since it was.
    pub(super) fn mouse_on_tabs(&mut self, mouse: &MouseInput) {
        let part = self.tab_bar.hit(mouse.x, mouse.y);
        let action = match (mouse.action, mouse.button) {
            (MouseAction::Press, Some(button)) => {
                let (kept, action) = tab_bar::pressed(part, button);
                self.held = Some(Held::Tabs(kept));
                action
            }
            (MouseAction::Release, button) => {
                let pressed = match self.held.take() {
                    Some(Held::Tabs(pressed)) => pressed,
                    _ => None,
                };
                tab_bar::released(pressed, part, button)
            }
            _ => None,
        };
        match action {
            Some(TabAction::Show(index)) => self.change_tabs(|view| view.show(index)),
            Some(TabAction::Close(index)) => self.close_tab(index),
            Some(TabAction::New) => self.new_tab(),
            None => {}
        }
    }

    /// Where the bars are, with the tabs there are now; what is left is the
    /// page's. Returns whether that changed.
    pub(super) fn lay_out(&mut self) -> bool {
        let (width, height, scale) = self.slot;
        let (count, front) = {
            let view = self.view();
            (view.tabs().len(), view.front_index())
        };
        self.tab_bar = TabBar::new(width, scale, count, front);
        self.bar = Bar::new(width, scale, self.tab_bar.height());
        let size = (width, height.saturating_sub(self.bar.bottom() as u32).max(1));
        let changed = std::mem::replace(&mut self.view().size, size) != size;
        if let Some(pages) = self.pages.as_ref().filter(|_| changed) {
            pages.resize();
        }
        changed
    }
}

/// What a tab is called.
pub fn label(tab: &Tab) -> String {
    if !tab.title.is_empty() {
        return tab.title.clone();
    }
    match Address::of_url(&tab.url) {
        Ok(Address::File(path)) => {
            Path::new(&path).file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        }
        Ok(Address::Web(url)) => url,
        Err(_) => "new tab".into(),
    }
}
