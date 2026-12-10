//! What the window remembers between runs: its size, in logical pixels,
//! whether it was maximized, the theme, where the tabs and the new panes
//! go, whether corners are round and the width of the side bar. It is state, not configuration: it lives in
//! `$XDG_STATE_HOME/telier/window.toml` (`~/.local/state/…`) and the host
//! rewrites it on exit. Where the window goes is up to the compositor.

use crate::window_layout::BarPlace;
use color_theme::{Look, Theme};
use serde::Deserialize;
use std::path::PathBuf;

/// The size of a window opened for the first time.
pub const DEFAULT: WindowState = WindowState {
    width: 1100,
    height: 700,
    maximized: false,
    theme: Theme::Dark,
    follows_system: false,
    look: Look::NONE,
    tabs: BarPlace::Top,
    kinds: BarPlace::Left,
    rounded: true,
    side: DEFAULT_SIDE,
};
/// The width of the side bar of tabs, in logical pixels, until it is dragged.
const DEFAULT_SIDE: u32 = 220;
/// Smallest size worth restoring.
const MIN: (u32, u32) = (320, 200);
/// Largest size worth restoring: past it, the file is not to be trusted.
const MAX: u32 = 16384;

/// What paints the window: the theme the desktop asks for, or one of its
/// own. The button of the corner goes round them in this order.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    #[default]
    Dark,
}

impl ThemeChoice {
    const ROUND: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    /// The one after it, round.
    pub fn next(self) -> ThemeChoice {
        Self::ROUND[(self.index() + 1) % Self::ROUND.len()]
    }

    /// The one before it, round.
    pub fn previous(self) -> ThemeChoice {
        Self::ROUND[(self.index() + Self::ROUND.len() - 1) % Self::ROUND.len()]
    }

    fn index(self) -> usize {
        Self::ROUND.iter().position(|choice| *choice == self).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct WindowState {
    /// Size when not maximized, in logical pixels.
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
    /// The theme in use; the last the desktop asked for, if it follows it.
    #[serde(default)]
    pub theme: Theme,
    /// Whether the theme is the one the desktop asks for, as it changes.
    #[serde(default)]
    pub follows_system: bool,
    #[serde(default)]
    pub look: Look,
    /// Where the tabs go: two bars on top or at the bottom (projects,
    /// and the workspaces of the one in front), or a side bar at the left
    /// or the right (each project, and its workspaces under it).
    #[serde(default)]
    pub tabs: BarPlace,
    /// Where the section of new panes goes.
    #[serde(default = "default_kinds")]
    pub kinds: BarPlace,
    /// Whether the panes and the tab in front have round corners.
    #[serde(default = "default_rounded")]
    pub rounded: bool,
    /// The width of the side bar of tabs, in logical pixels.
    #[serde(default = "default_side")]
    pub side: u32,
}

fn default_kinds() -> BarPlace {
    DEFAULT.kinds
}

fn default_rounded() -> bool {
    DEFAULT.rounded
}

fn default_side() -> u32 {
    DEFAULT_SIDE
}

impl WindowState {
    /// What paints the window now.
    pub fn theme_choice(&self) -> ThemeChoice {
        match (self.follows_system, self.theme) {
            (true, _) => ThemeChoice::System,
            (false, Theme::Light) => ThemeChoice::Light,
            (false, Theme::Dark) => ThemeChoice::Dark,
        }
    }

    /// Reads the file's text; the default if it cannot be read, with sizes
    /// brought within reason.
    pub fn parse(text: &str) -> Self {
        let Ok(state) = toml::from_str::<WindowState>(text) else { return DEFAULT };
        Self { width: state.width.clamp(MIN.0, MAX), height: state.height.clamp(MIN.1, MAX), ..state }
    }

    pub fn to_toml(self) -> String {
        let theme = match self.theme {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        let (tabs, kinds) = (self.tabs.label().to_lowercase(), self.kinds.label().to_lowercase());
        let size = format!("width = {}\nheight = {}\nmaximized = {}\n", self.width, self.height, self.maximized);
        let places = format!(
            "theme = \"{theme}\"\nfollows_system = {}\ntabs = \"{tabs}\"\nkinds = \"{kinds}\"\nrounded = {}\nside = {}\n",
            self.follows_system, self.rounded, self.side
        );
        // Tables, so they go last.
        let mut tables = toml::Table::new();
        if let Ok(look) = toml::Value::try_from(self.look) {
            tables.insert("look".into(), look);
        }
        size + &places + "\n" + &tables.to_string()
    }

    /// The saved state, or the default.
    pub fn load() -> Self {
        path().and_then(|path| std::fs::read_to_string(path).ok()).map_or(DEFAULT, |text| Self::parse(&text))
    }

    /// Saves the state; a failure is reported and ignored.
    pub fn save(self) {
        let Some(path) = path() else { return };
        if let Err(error) = workbench_files::write_file(&path, &self.to_toml()) {
            eprintln!("telier: cannot save the window state: {error}");
        }
    }
}

fn path() -> Option<PathBuf> {
    Some(system_folders::state_folder()?.join("window.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use color_theme::{AccentPart, Base, LookChange, Tint};

    #[test]
    fn round_trip_and_bad_files() {
        let state = WindowState {
            width: 1400,
            height: 900,
            maximized: true,
            theme: Theme::Light,
            follows_system: true,
            look: Look::NONE
                .with(Theme::Light, LookChange::Base(Base::Orchid))
                .with(Theme::Dark, LookChange::AccentPart(AccentPart::Active, Tint::Pink)),
            tabs: BarPlace::Right,
            kinds: BarPlace::Bottom,
            rounded: false,
            side: 300,
        };
        assert_eq!(WindowState::parse(&state.to_toml()), state);
        assert_eq!(WindowState::parse(""), DEFAULT);
        assert_eq!(WindowState::parse("width = \"wide\"\nheight = 3\n"), DEFAULT);
        // Without `maximized`, it was not.
        let old = WindowState::parse("width = 800\nheight = 600\n");
        assert!(!old.maximized);
        assert_eq!(old.theme, Theme::Dark);
        assert_eq!(old.look, Look::default());
        assert_eq!(old.side, DEFAULT_SIDE);
        assert!(old.rounded);
        assert_eq!((old.tabs, old.kinds), (BarPlace::Top, BarPlace::Left));
        // The side bar of tabs could only be at the left.
        assert_eq!(WindowState::parse("width = 800\nheight = 600\ntabs = \"side\"\n").tabs, BarPlace::Left);
        let odd = WindowState::parse("width = 10\nheight = 99999\n");
        assert_eq!((odd.width, odd.height), (MIN.0, MAX));
    }
}
