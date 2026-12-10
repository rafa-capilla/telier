//! The host's menus: what to open, under the `+` of the projects, and the
//! program's, under its ≡ (the theme, and the way to the settings). A pane's, under the ⋮ of its bar, is made in [`super::pane_menu`].
//! Each row is a [`Command`]. They open when the button pressed is let go
//! on it.

use super::App;
use crate::commands::{Command, HostCommand, WindowCommand};
use crate::window_chrome::{menu_row_height, CornerButton, TabLevel};
use crate::window_layout::{self, BarPlace};
use crate::window_painting::MenuRowView;
use color_theme::Theme;
use winit::event_loop::ActiveEventLoop;
use workbench::choices::Choice;
use workbench::geometry::Rect;
use workbench::open::PaneKey;

/// A row of a menu: a heading has no action.
pub(super) struct MenuItem {
    pub(super) label: String,
    pub(super) tag: &'static str,
    pub(super) action: Option<Command>,
    /// The current one, of several (the theme in use).
    pub(super) is_current: bool,
}

impl MenuItem {
    pub(super) fn heading(label: &str) -> Self {
        Self { label: label.to_string(), tag: "", action: None, is_current: false }
    }
}

/// A menu open over everything, under `anchor`, in the main window or in
/// the separate window of a pane.
pub(super) struct HostMenu {
    pub(super) window: Option<PaneKey>,
    /// The pane whose menu it is.
    pub(super) about: Option<PaneKey>,
    pub(super) anchor: Rect,
    pub(super) items: Vec<MenuItem>,
    /// The row under the pointer.
    pub(super) selected: Option<usize>,
}

impl HostMenu {
    /// What to paint of it, laid out as `(rect, rows)`: its box, its rows
    /// and the selected one.
    pub(super) fn parts(&self, (rect, rows): (Rect, Vec<Rect>)) -> (Rect, Vec<MenuRowView<'_>>, Option<usize>) {
        let views = self
            .items
            .iter()
            .zip(rows)
            .map(|(item, rect)| MenuRowView {
                label: &item.label,
                tag: item.tag,
                is_heading: item.action.is_none(),
                is_current: item.is_current,
                rect,
            })
            .collect();
        (rect, views, self.selected)
    }
}

impl App {
    /// The box of the menu and where its rows go.
    fn menu_rows(&self) -> Option<(Rect, Vec<Rect>)> {
        let menu = self.menu.as_ref()?;
        let (size, scale) = match menu.window.and_then(|key| self.separate_window(key)) {
            Some(separate) => (separate.size, separate.scale),
            None => (self.chrome.size, self.chrome.scale),
        };
        let row_height = menu_row_height(scale);
        let width = (340.0 * scale) as u32;
        Some(window_layout::menu_layout(menu.anchor, menu.items.len(), row_height, width, size))
    }

    /// The box of the menu and where its rows go, if it is open in
    /// `window`.
    pub(super) fn menu_rows_in(&self, window: Option<PaneKey>) -> Option<(Rect, Vec<Rect>)> {
        self.menu.as_ref().filter(|menu| menu.window == window).and(self.menu_rows())
    }

    /// What to paint of the menu, if it is open in `window`: its box, its
    /// rows and the selected one.
    pub(super) fn menu_parts(&self, window: Option<PaneKey>) -> Option<(Rect, Vec<MenuRowView<'_>>, Option<usize>)> {
        Some(self.menu.as_ref()?.parts(self.menu_rows_in(window)?))
    }

    /// Repaints the window the menu is in.
    pub(super) fn redraw_menu(&self) {
        match &self.menu {
            Some(menu) => self.redraw_pane(menu.window),
            None => self.redraw(),
        }
    }

    pub(super) fn close_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            self.redraw_pane(menu.window);
        }
    }

    /// Opens the menu of what to open, under the `+` of the projects.
    pub(super) fn open_menu_of_choices(&mut self) {
        let anchor = self.chrome.plus_of(TabLevel::Project).unwrap_or_default();
        let items = workbench_files::load_choices()
            .into_iter()
            .map(|row| MenuItem {
                label: row.label,
                tag: row.tag,
                action: Some(HostCommand::Open(row.choice).into()),
                is_current: false,
            })
            .collect();
        self.menu = Some(HostMenu { window: None, about: None, anchor, items, selected: None });
        self.redraw();
    }

    /// Opens the program's menu, under its ⋮.
    pub(super) fn open_program_menu(&mut self) {
        let state = self.window_state;
        let mut items = vec![MenuItem::heading("Theme")];
        items.extend([Theme::Dark, Theme::Light].map(|option| MenuItem {
            label: option.label().into(),
            tag: "",
            action: Some(WindowCommand::Theme(option).into()),
            is_current: option == state.theme && !state.follows_system,
        }));
        items.push(MenuItem {
            label: "System".into(),
            tag: "",
            action: Some(WindowCommand::SystemTheme.into()),
            is_current: state.follows_system,
        });
        items.push(MenuItem {
            label: "Show cells".into(),
            tag: "",
            action: Some(WindowCommand::ShowCells(!self.shows_cells).into()),
            is_current: self.shows_cells,
        });
        items.push(MenuItem {
            label: "Settings…".into(),
            tag: "",
            action: Some(HostCommand::OpenSettings.into()),
            is_current: false,
        });
        self.menu = Some(HostMenu {
            window: None,
            about: None,
            anchor: self.chrome.corner_button(CornerButton::ProgramMenu),
            items,
            selected: None,
        });
        self.redraw();
    }

    /// Puts the tabs at `place` from now on, and next time.
    pub(super) fn set_tabs(&mut self, place: BarPlace) {
        if self.window_state.tabs != place {
            self.finish_renaming(true);
            self.window_state.tabs = place;
            self.window_state.save();
            self.configure_all();
            self.tell_settings();
        }
        self.redraw();
    }

    /// Round corners, or square ones, from now on and next time.
    pub(super) fn set_rounded(&mut self, rounded: bool) {
        if self.window_state.rounded != rounded {
            self.window_state.rounded = rounded;
            self.window_state.save();
            self.tell_settings();
        }
        self.redraw();
    }

    /// Puts the section of new panes at `place` from now on, and next time.
    pub(super) fn set_new_panes_at(&mut self, place: BarPlace) {
        if self.window_state.kinds != place {
            self.window_state.kinds = place;
            self.window_state.save();
            self.configure_all();
            self.tell_settings();
        }
        self.redraw();
    }

    /// Paints everything with `theme` from now on, and next time.
    /// This theme, no longer the desktop's.
    pub(super) fn set_theme(&mut self, theme: Theme) {
        if self.window_state.follows_system {
            self.window_state.follows_system = false;
            self.window_state.save();
            self.tell_settings();
        }
        self.show_theme(theme);
    }

    /// Paints everything in `theme`, each with its own colours.
    pub(super) fn show_theme(&mut self, theme: Theme) {
        if self.window_state.theme != theme {
            self.window_state.theme = theme;
            self.window_state.save();
            self.configure_all();
            self.tell_settings();
        }
        self.redraw();
    }

    /// Opens what was chosen in the menu or the workshop.
    pub(super) fn choose(&mut self, choice: Choice) {
        self.menu = None;
        let done = match choice {
            Choice::New => {
                let created = self.change(|workbench, ports| workbench.new_loose_workspace(ports));
                self.refresh();
                created
            }
            Choice::Folder => {
                self.change(|workbench, ports| workbench.close_workshop(ports));
                self.open_workshop(&["--folder".to_string()])
            }
            Choice::Project(name) => {
                workbench_files::load_project(&name).and_then(|project| self.open_project(project))
            }
            Choice::Workspace(name) => {
                let group = self.workbench.loose_group();
                self.open_saved_workspace(&name, Some(group))
            }
        };
        if let Err(error) = done {
            eprintln!("telier: {error}");
        }
        self.redraw();
    }

    /// The row of the menu under `(x, y)` that does something.
    fn menu_item_at(&self, x: f64, y: f64) -> Option<usize> {
        let menu = self.menu.as_ref()?;
        let (_, rows) = self.menu_rows()?;
        rows.iter().position(|row| row.contains(x, y)).filter(|&index| menu.items[index].action.is_some())
    }

    /// The pointer over the menu, in `window`, selects the row under it.
    pub(super) fn hover_menu(&mut self, window: Option<PaneKey>, x: f64, y: f64) {
        if self.menu.as_ref().is_none_or(|menu| menu.window != window) {
            return;
        }
        let hovered = self.menu_item_at(x, y);
        if let Some(menu) = &mut self.menu {
            if hovered.is_some() && menu.selected != hovered {
                menu.selected = hovered;
                self.redraw_menu();
            }
        }
    }

    /// A click in `window` with the menu open chooses a row, or closes the
    /// menu if it is outside it.
    pub(super) fn click_menu(&mut self, window: Option<PaneKey>, x: f64, y: f64, event_loop: &ActiveEventLoop) {
        if self.menu.as_ref().is_some_and(|menu| menu.window != window) {
            return self.close_menu();
        }
        let on_menu = self.menu_rows().is_some_and(|(rect, _)| rect.contains(x, y));
        match self.menu_item_at(x, y) {
            Some(index) => {
                if let Some(command) = self.menu.as_ref().and_then(|menu| menu.items[index].action.clone()) {
                    self.close_menu();
                    self.run(command, event_loop);
                }
            }
            // A heading: the menu stays.
            None if on_menu => {}
            None => self.close_menu(),
        }
    }
}
