//! The menu of a point of the page: opening it when the page asks, choosing
//! in it, and doing what was chosen.

use super::{Held, Web};
use crate::launching::open_outside;
use panel_protocol::{Copied, ToHost};
use panel_toolkit::{Bus, Clipboard, KeyInput, MouseAction, MouseInput};
use web_core::menu::{groups, Around, Item, Place};
use web_engine_protocol::{Edit, PageId, ToEngine};
use web_toolbar::menu::Menu;

/// The menu that is open, and what it is of.
pub struct PageMenu {
    pub menu: Menu<Item>,
    place: Place,
    /// The page that asked for it.
    page: Option<PageId>,
}

impl Web {
    /// Opens the menu that the page in front asked for, if it did.
    pub(super) fn open_asked_menu(&mut self) {
        let bars = self.bar.bottom();
        let can_inspect = self.can_inspect();
        let (asked, around, page) = {
            let mut view = self.view();
            let front = view.front_mut();
            let (can_go_back, can_go_forward) = (front.history.can_go_back(), front.history.can_go_forward());
            let page = front.current.as_ref().map(|current| current.page);
            (front.menu.take(), Around { can_go_back, can_go_forward, can_inspect }, page)
        };
        let Some(place) = asked else { return };
        let (width, height, scale) = self.slot;
        let corner = (place.x, place.y + bars);
        let menu = Menu::new(&groups(&place, around), Item::label, corner, (width, height), scale);
        self.stop_typing();
        self.page_menu = Some(PageMenu { menu, place, page });
    }

    /// Whether the developer tools can be opened of the page in front: not
    /// of themselves.
    fn can_inspect(&self) -> bool {
        self.devtools && !self.view().front().url.starts_with("devtools:")
    }

    /// Opens the developer tools, at a point of the page.
    pub(super) fn inspect(&self, x: i32, y: i32) {
        if let Some(current) = self.current().filter(|_| self.can_inspect()) {
            current.send(ToEngine::Inspect { page: current.page, x, y });
        }
    }

    /// The pointer while the menu is open. Returns whether it was for it.
    pub(super) fn mouse_on_menu(&mut self, mouse: &MouseInput, bus: &mut Bus) -> bool {
        // The button that asked for it goes up in the page.
        if self.held.is_some_and(|held| held != Held::Menu) {
            return false;
        }
        let Some(open) = &mut self.page_menu else {
            let is_theirs = self.held == Some(Held::Menu);
            if is_theirs && mouse.action == MouseAction::Release {
                self.held = None;
            }
            return is_theirs;
        };
        open.menu.point(mouse.x, mouse.y);
        match mouse.action {
            MouseAction::Move => {}
            MouseAction::Press => {
                if !open.menu.contains(mouse.x, mouse.y) {
                    self.page_menu = None;
                }
                self.held = Some(Held::Menu);
            }
            MouseAction::Release => {
                self.held = None;
                if open.menu.item().is_some() {
                    self.choose_in_menu(bus);
                }
            }
        }
        true
    }

    /// A key while the menu is open. Returns whether it was for it: another
    /// one closes it.
    pub(super) fn menu_key(&mut self, key: &KeyInput, bus: &mut Bus) -> bool {
        let Some(open) = &mut self.page_menu else { return false };
        match key.key.as_deref() {
            Some("ArrowDown") => open.menu.step(true),
            Some("ArrowUp") => open.menu.step(false),
            Some("Enter") => self.choose_in_menu(bus),
            Some("Escape") => self.page_menu = None,
            _ => {
                self.page_menu = None;
                return false;
            }
        }
        true
    }

    fn choose_in_menu(&mut self, bus: &mut Bus) {
        let Some(open) = self.page_menu.take() else { return };
        if let Some(item) = open.menu.item() {
            self.do_in_page(item, open.place, open.page, bus);
        }
    }

    fn do_in_page(&mut self, item: Item, place: Place, asked_by: Option<PageId>, bus: &mut Bus) {
        let Some(current) = self.current() else { return };
        let page = current.page;
        let edit = |command: Edit| current.send(ToEngine::Edit { page, command });
        let copy = |text: String, bus: &mut Bus| {
            bus.ask(&ToHost::ClipboardSet { content: Copied::Text { text }, which: Clipboard::Clipboard });
        };
        match item {
            Item::OpenLink | Item::OpenImage => {
                let url = if item == Item::OpenLink { &place.link } else { &place.image };
                if let (Some(pages), Some(asked_by)) = (&self.pages, asked_by) {
                    pages.open_behind(asked_by, url, &place.from);
                }
            }
            Item::OpenLinkOutside => {
                let opened = open_outside(&place.link);
                self.mistake = opened.err().map(|error| format!("cannot open it outside: {error}"));
            }
            Item::SaveLink => current.send(ToEngine::Save { page, url: place.link }),
            Item::SaveImage => current.send(ToEngine::Save { page, url: place.image }),
            Item::CopyLink => copy(place.link, bus),
            Item::CopyImage => copy(place.image, bus),
            Item::Undo => edit(Edit::Undo),
            Item::Redo => edit(Edit::Redo),
            Item::Cut => {
                self.copy(bus);
                edit(Edit::Delete);
            }
            Item::Copy => self.copy(bus),
            Item::Paste => bus.ask(&ToHost::ClipboardGet { which: Clipboard::Clipboard, types: vec![] }),
            Item::SelectAll => edit(Edit::SelectAll),
            Item::Back => self.travel(false),
            Item::Forward => self.travel(true),
            Item::Reload => self.reload(),
            Item::Inspect => self.inspect(place.x, place.y),
        }
    }
}
