//! The window's settings for a settings panel: what they are, told to the
//! panels that watch them whenever they change, and changed at their
//! request; and opening that panel, from the program's menu.

use super::App;
use crate::commands::WindowCommand;
use crate::connections::ConnectionId;
use crate::input::bindings::Bindings;
use crate::placement::Placement;
use crate::window_layout::BarPlace;
use crate::window_state::WindowState;
use color_theme::{LookChange, Palette, Theme, ThemeColors};
use panel_protocol::{Edge, SettingsChange, ShortcutChange, ToPanel, WindowSettings};
use winit::event_loop::ActiveEventLoop;
use workbench::opening::NewPane;

/// The kind of the settings panel.
pub(super) const SETTINGS_KIND: &str = "settings";

fn edge_of(place: BarPlace) -> Edge {
    match place {
        BarPlace::Top => Edge::Top,
        BarPlace::Bottom => Edge::Bottom,
        BarPlace::Left => Edge::Left,
        BarPlace::Right => Edge::Right,
    }
}

fn place_of(edge: Edge) -> BarPlace {
    match edge {
        Edge::Top => BarPlace::Top,
        Edge::Bottom => BarPlace::Bottom,
        Edge::Left => BarPlace::Left,
        Edge::Right => BarPlace::Right,
    }
}

/// The theme the desktop asks for, as its portal says it (on Linux).
pub(super) fn theme_of_preference(preference: system_appearance::Preference) -> Theme {
    match preference {
        system_appearance::Preference::Dark => Theme::Dark,
        system_appearance::Preference::Light => Theme::Light,
    }
}

/// The theme the desktop asks for, as the window says it (elsewhere).
pub(super) fn theme_of(theme: winit::window::Theme) -> Theme {
    match theme {
        winit::window::Theme::Dark => Theme::Dark,
        winit::window::Theme::Light => Theme::Light,
    }
}

/// The palettes of the dark and the light theme, as the window has them.
pub(super) fn palettes(state: &WindowState, colors: &ThemeColors) -> [Palette; 2] {
    [Theme::Dark, Theme::Light].map(|theme| theme.palette_with(&state.look, colors))
}

impl App {
    fn window_settings(&self) -> WindowSettings {
        let state = &self.window_state;
        WindowSettings {
            theme: state.theme,
            look: state.look,
            tabs: edge_of(state.tabs),
            new_panes: edge_of(state.kinds),
            rounded: state.rounded,
            follows_system: state.follows_system,
            shortcuts: self.bindings.shortcuts(),
        }
    }

    /// The desktop asks for `theme`: followed, if the theme is the system's.
    pub(super) fn system_theme_is(&mut self, theme: Theme) {
        self.system_theme = Some(theme);
        if self.window_state.follows_system {
            self.show_theme(theme);
        }
    }

    /// The theme is the desktop's from now on, as it changes.
    pub(super) fn follow_system_theme(&mut self) {
        if !self.window_state.follows_system {
            self.window_state.follows_system = true;
            self.window_state.save();
            self.tell_settings();
        }
        match self.system_theme {
            Some(theme) => self.show_theme(theme),
            None => self.redraw(),
        }
    }

    /// `connection` wants the settings, now and whenever they change.
    pub(super) fn watch_settings(&mut self, connection: ConnectionId) {
        if !self.settings_watchers.contains(&connection) {
            self.settings_watchers.push(connection);
        }
        self.panels.connections.send(connection, &ToPanel::Settings(self.window_settings()));
    }

    /// Tells those that watch the settings what they are now.
    pub(super) fn tell_settings(&self) {
        let settings = ToPanel::Settings(self.window_settings());
        for &connection in &self.settings_watchers {
            self.panels.connections.send(connection, &settings);
        }
    }

    pub(super) fn change_settings(&mut self, change: SettingsChange, event_loop: &ActiveEventLoop) {
        if let Some(theme) = change.theme {
            self.run(WindowCommand::Theme(theme), event_loop);
        }
        if change.follows_system == Some(true) {
            self.run(WindowCommand::SystemTheme, event_loop);
        }
        if let Some(look) = change.look {
            self.run(WindowCommand::Look(look), event_loop);
        }
        if let Some(tabs) = change.tabs {
            self.run(WindowCommand::Tabs(place_of(tabs)), event_loop);
        }
        if let Some(new_panes) = change.new_panes {
            self.run(WindowCommand::NewPanesAt(place_of(new_panes)), event_loop);
        }
        if let Some(rounded) = change.rounded {
            self.run(WindowCommand::Rounded(rounded), event_loop);
        }
        if let Some(shortcut) = change.shortcut {
            self.change_shortcut(shortcut);
        }
    }

    /// Changes the keys of the shortcuts, from now on and next time.
    fn change_shortcut(&mut self, change: ShortcutChange) {
        self.shortcut_keys.change(change);
        self.bindings = Bindings::with_keys(&self.shortcut_keys);
        crate::shortcut_file::save(&self.shortcut_keys);
        self.tell_settings();
    }

    /// While the pane of `connection` has the keys, it gets them all, or
    /// no longer.
    pub(super) fn grab_keys(&mut self, connection: ConnectionId, grab: bool) {
        let Some(pane) = self.panels.key_of_connection(connection) else { return };
        if grab {
            self.grabbing_keys = Some(pane);
        } else if self.grabbing_keys == Some(pane) {
            self.grabbing_keys = None;
        }
    }

    /// Paints everything with the look so changed, from now on and next
    /// time.
    pub(super) fn change_look(&mut self, change: LookChange) {
        self.window_state.look = self.window_state.look.with(self.window_state.theme, change);
        self.palettes = palettes(&self.window_state, &self.user_colors);
        self.window_state.save();
        self.configure_all();
        self.tell_settings();
        self.redraw();
    }

    /// Gives the settings the focus, or opens them as the window's dialog.
    pub(super) fn open_settings(&mut self) {
        // As a dialog, wherever they are asked for: their kind says so.
        if let Err(error) = self.open_pane(NewPane::of_kind(SETTINGS_KIND), Placement::Dialog) {
            eprintln!("telier: cannot open the settings: {error}");
        }
    }
}
