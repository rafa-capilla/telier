//! A pane's menu, under the ⋮ of its bar: where in its workspace it goes,
//! a new pane at its right, and the programs to open the file it shows
//! with ([`crate::open_with`]), looked for when the menu opens and added to
//! it when they are found.

use super::menus::{HostMenu, MenuItem};
use super::App;
use crate::commands::HostCommand;
use crate::open_with::{Offers, OpenWith};
use crate::placement::Placement;
use workbench::commands::{NewPanePlace, PaneCommand};
use workbench::geometry::Rect;
use workbench::open::PaneKey;
use workbench::opening::NewPane;
use workbench::relocating::PaneLocation;
use workbench::separate_windows::WindowTie;

/// What the menu of a pane depends on.
struct MenuOf<'a> {
    key: PaneKey,
    location: PaneLocation,
    is_pinned: bool,
    /// The kinds of a new pane.
    kinds: &'a [String],
    /// The programs to open its file with.
    choices: &'a [OpenWith],
}

/// The rows of the menu of a pane: its place, the kinds of a new pane at its
/// right, and the programs to open its file with.
fn pane_rows(menu: &MenuOf) -> Vec<MenuItem> {
    let &MenuOf { key, location, .. } = menu;
    let places = [
        (PaneLocation::Tree, "Tile"),
        (PaneLocation::Floating, "Float"),
        (PaneLocation::Window(WindowTie::Detached), "Detached window"),
        (PaneLocation::Window(WindowTie::Attached), "Attached window"),
    ];
    let mut items = vec![MenuItem::heading("Place")];
    items.extend(places.map(|(place, label)| MenuItem {
        label: label.into(),
        tag: "",
        action: Some(PaneCommand::Relocate(key, place).into()),
        is_current: place == location,
    }));
    if location == PaneLocation::Tree {
        items.push(MenuItem {
            label: "Pin size".into(),
            tag: "",
            action: Some(PaneCommand::TogglePinned(key).into()),
            is_current: menu.is_pinned,
        });
    }
    items.push(MenuItem::heading("New pane"));
    items.extend(menu.kinds.iter().map(|kind| MenuItem {
        label: kind.clone(),
        tag: "",
        action: Some(PaneCommand::New { kind: kind.clone(), place: NewPanePlace::Beside(Some(key)) }.into()),
        is_current: false,
    }));
    if !menu.choices.is_empty() {
        items.push(MenuItem::heading("Open with"));
        items.extend(menu.choices.iter().enumerate().map(|(index, choice)| MenuItem {
            label: choice.name().to_string(),
            tag: match choice {
                OpenWith::InTerminal { .. } => "in the pane",
                OpenWith::Program { .. } => "",
            },
            action: Some(HostCommand::OpenWith(key, index).into()),
            is_current: false,
        }));
    }
    items
}

impl App {
    /// Opens the menu of pane `key`, under `anchor` of `window` (the main
    /// one, or the pane's own).
    pub(super) fn open_pane_menu(&mut self, key: PaneKey, window: Option<PaneKey>, anchor: Rect) {
        let Some(items) = self.pane_menu_items(key) else { return };
        self.close_menu();
        self.menu = Some(HostMenu { window, about: Some(key), anchor, items, selected: None });
        if let Some((path, media_type)) = self.panels.get(key).and_then(|process| process.showing.clone()) {
            self.opener.list(key, path, media_type);
        }
        self.redraw_menu();
    }

    /// The rows of the menu of pane `key`, with the programs to open its file
    /// with if they were found for the file it shows.
    fn pane_menu_items(&self, key: PaneKey) -> Option<Vec<MenuItem>> {
        let showing = self.panels.get(key).and_then(|process| process.showing.as_ref()).map(|(path, _)| path);
        let offers = self.offers.as_ref().filter(|offers| offers.pane == key && Some(&offers.path) == showing);
        Some(pane_rows(&MenuOf {
            key,
            location: self.workbench.location(key)?,
            is_pinned: self.chrome.tiling.pinned(key).is_some(),
            kinds: &self.chrome.kinds,
            choices: offers.map_or(&[], |offers| &offers.choices),
        }))
    }

    /// The programs for a pane's file were found: its menu, if open, shows
    /// them.
    pub(super) fn offers_found(&mut self, offers: Offers) {
        let key = offers.pane;
        self.offers = Some(offers);
        if self.menu.as_ref().is_none_or(|menu| menu.about != Some(key)) {
            return;
        }
        let items = self.pane_menu_items(key);
        if let (Some(menu), Some(items)) = (&mut self.menu, items) {
            menu.selected = menu.selected.filter(|&index| index < items.len());
            menu.items = items;
        }
        self.redraw_menu();
    }

    /// Opens the file of pane `key` with the program at `index` of its
    /// offers: through OPCP, or a terminal program over the pane, which
    /// comes back when the program ends.
    pub(super) fn open_with(&mut self, key: PaneKey, index: usize) {
        let Some(offers) = self.offers.as_ref().filter(|offers| offers.pane == key) else { return };
        let Some(choice) = offers.choices.get(index).cloned() else { return };
        let path = offers.path.clone();
        match choice {
            OpenWith::Program { destination, .. } => self.opener.send(destination, path),
            OpenWith::InTerminal { command, .. } => {
                let arguments: Vec<String> = std::iter::once("-e".to_string()).chain(command).collect();
                let folder = path.parent().map(|folder| folder.to_string_lossy().into_owned());
                let pane = NewPane { kind: "terminal", arguments: &arguments, name: None, folder: folder.as_deref() };
                if let Err(error) = self.open_pane(pane, Placement::Over(key)) {
                    eprintln!("telier: cannot open {}: {error}", path.display());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[MenuItem]) -> Vec<&str> {
        items.iter().map(|item| item.label.as_str()).collect()
    }

    #[test]
    fn rows_of_a_pane() {
        let kinds = ["terminal".to_string(), "text".to_string()];
        let menu = |location, choices| MenuOf { key: 7, location, is_pinned: true, kinds: &kinds, choices };
        let tiled = pane_rows(&menu(PaneLocation::Tree, &[]));
        let expected = [
            "Place",
            "Tile",
            "Float",
            "Detached window",
            "Attached window",
            "Pin size",
            "New pane",
            "terminal",
            "text",
        ];
        assert_eq!(labels(&tiled), expected);
        let current: Vec<&str> = tiled.iter().filter(|item| item.is_current).map(|item| item.label.as_str()).collect();
        assert_eq!(current, ["Tile", "Pin size"]);
        let place = NewPanePlace::Beside(Some(7));
        assert_eq!(tiled[8].action, Some(PaneCommand::New { kind: "text".into(), place }.into()));
        // Only a pane of the tiling can be pinned.
        assert!(!labels(&pane_rows(&menu(PaneLocation::Floating, &[]))).contains(&"Pin size"));
        let vim = OpenWith::InTerminal { name: "Vim".into(), command: vec!["vim".into()] };
        let choices = [vim];
        let offered = pane_rows(&menu(PaneLocation::Tree, &choices));
        assert_eq!(labels(&offered)[9..], ["Open with", "Vim"]);
        assert_eq!((offered[10].tag, &offered[10].action), ("in the pane", &Some(HostCommand::OpenWith(7, 0).into())));
        // A heading does nothing.
        assert!([0, 6].iter().all(|&index| tiled[index].action.is_none()));
        // A window attached to the main one says so.
        let attached = pane_rows(&menu(PaneLocation::Window(WindowTie::Attached), &[]));
        let current: Vec<&str> =
            attached.iter().filter(|item| item.is_current).map(|item| item.label.as_str()).collect();
        assert_eq!(current, ["Attached window"]);
    }
}
