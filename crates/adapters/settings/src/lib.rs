//! The user's configuration, in `$XDG_CONFIG_HOME/telier/config.toml`
//! (`~/.config/telier/config.toml`). Each part reads its own section; what
//! is missing takes its default, and a file that cannot be read is reported
//! and ignored.
//!
//! ```toml
//! # The terminal: its pieces (engine, keyboard, mouse for programs and
//! # what draws the characters), its font and size.
//! [terminal]
//! engine = "ghostty"
//! keys = "ghostty"      # or "basic"
//! mouse = "ghostty"     # or "basic"
//! glyphs = "cosmic"     # or "fontdue"
//! font = "monospace"
//! font_size = 14
//! ligatures = true
//!
//! # Who draws the window's title bar and borders: telier (its bar of
//! # projects, with −, □ and ×), or the system.
//! [window]
//! decorations = "telier"
//!
//! # Who handles the clipboards: "wayland" or "command" (wl-copy and
//! # wl-paste, or xclip).
//! [clipboard]
//! backend = "wayland"
//!
//! # The colours of the focus, the tabs in front, the selected row and
//! # what stands out, per theme; those chosen in the settings go over them.
//! [theme.dark]
//! focus = "#5aa0ff"
//! active = "#5aa0ff"
//! selected = "#314056"
//! accent = "#5aa0ff"
//! [theme.light]
//! focus = "#b5703a"
//!
//! # A kind of panel: the program the host launches for it. It replaces
//! # telier's own kind of the same name, if there is one.
//! [panels.notes]
//! exec = ["my-notes-panel", "--dark"]
//! label = "notes"       # in the tiles of new panes, where it is shown short
//! icon = "~/.config/telier/notes.svg"   # lines in a square of 24
//! order = 50            # its place among the new panes
//! offered = true        # whether it is among them
//!
//! # The panes of kind web: whether they keep their sessions, and whether
//! # their developer tools can be opened.
//! [web]
//! sessions = true
//! devtools = true
//! # Whether it is looked, once a day, if there is a newer engine (Chromium).
//! updates = true
//!
//! # The panes of kind git: what reads the repository and what places the
//! # graph.
//! [history]
//! source = "git"
//! lanes = "renderdag"   # or "basic"
//!
//! # The icons of files and folders.
//! [icons]
//! pack = "material-quiet"   # "material" or "none"
//!
//! # One of telier's kinds, taken out.
//! [panels.diff]
//! enabled = false
//! ```

use color_theme::ThemeColors;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub terminal: Terminal,
    /// Kinds of panel, by name.
    pub panels: BTreeMap<String, Panel>,
    /// The user's colours, per theme.
    pub theme: ThemeColors,
    pub window: WindowConfig,
    pub clipboard: ClipboardConfig,
    pub web: Web,
    pub history: History,
    pub icons: Icons,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Icons {
    /// The pack: "material-quiet", "material" or "none"; the first if absent.
    pub pack: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct History {
    /// What reads the repository: "git"; the first if absent.
    pub source: Option<String>,
    /// What places the graph: "renderdag" or "basic"; the first if absent.
    pub lanes: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    /// Who handles the clipboards: "wayland" or "command" (wl-copy and
    /// wl-paste, or xclip); the first that starts if absent or failing.
    pub backend: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub decorations: Decorations,
}

/// Who draws the window's title bar and borders.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decorations {
    /// telier: the bar of projects is the title bar, with the window's
    /// buttons, and its borders resize it.
    #[default]
    Telier,
    /// The desktop's.
    System,
}

/// The panes of kind `web`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Web {
    /// Whether pages keep what they store (cookies, sessions) in a profile
    /// of telier's; if not, it is forgotten.
    pub sessions: bool,
    /// Whether the developer tools can be opened.
    pub devtools: bool,
    /// Whether it is looked, once a day, if there is a newer engine.
    pub updates: bool,
}

impl Default for Web {
    fn default() -> Self {
        Self { sessions: true, devtools: true, updates: true }
    }
}

/// A kind of panel: any program that speaks the panel protocol.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Panel {
    /// The program and its first arguments; the pane's own go after them.
    #[serde(default)]
    pub exec: Vec<String>,
    /// Whether there is such a kind: `false` takes out one of telier's.
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// Whether it is offered for a new pane.
    pub offered: Option<bool>,
    /// A shorter name for the tiles of new panes.
    pub label: Option<String>,
    /// The file of its drawing, in the little of SVG that telier's use.
    pub icon: Option<String>,
    /// Its place among those offered, the lowest first; the last without it.
    pub order: Option<u32>,
    /// The media ranges it accepts, for a new one to be opened for content.
    pub accepts: Option<Vec<String>>,
    /// The media ranges of what it shows when given as its argument, for a
    /// new one to be opened for a file or folder that no kind accepts.
    pub opens: Option<Vec<String>>,
    /// The buttons of its bar, in place of those of its description.
    pub controls: Option<Vec<Control>>,
    /// What other programs can ask its panes to do, in place of those of
    /// its description.
    pub operations: Option<Vec<Operation>>,
}

/// A button of the bar of a kind's panes, that the panel gets by its name
/// when it is pressed, for what the panel shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    /// What the panel gets when it is pressed.
    pub name: String,
    /// What it does, in a few words.
    pub label: String,
    /// Its drawing: one of telier's controls by its name, or an SVG file
    /// with the little of SVG that the drawings of kinds use.
    pub icon: String,
    /// The media ranges of what the panel shows for it to be there; with
    /// none, it always is.
    #[serde(default)]
    pub shows: Vec<String>,
}

/// Something that other programs can ask a kind's panes to do, through
/// OPCP: an operation of telier's that the host publishes and passes to the
/// pane, which says how it went.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// Its name among those of telier.
    pub name: String,
    /// What it does, in a few words.
    pub title: String,
    /// What it does and how, for whoever calls it.
    pub description: String,
    /// The JSON Schema of its arguments, an object; the host adds `pane`.
    pub input_schema: toml::Table,
    /// The JSON Schema of its result, an object; the host adds `pane`.
    pub output_schema: Option<toml::Table>,
}

fn enabled() -> bool {
    true
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Terminal {
    /// The terminal engine; the default one if absent or not available.
    pub engine: Option<String>,
    /// The keyboard (what turns keys into bytes); likewise.
    pub keys: Option<String>,
    /// The mouse for programs that take it; likewise.
    pub mouse: Option<String>,
    /// What draws the characters; likewise.
    pub glyphs: Option<String>,
    /// The font family ("monospace" if absent).
    pub font: Option<String>,
    /// The font size in pixels, before the screen's scale.
    pub font_size: Option<f32>,
    /// Runs of symbols drawn together, so that fonts with ligatures join
    /// them (`->`, `!=`); on if absent.
    pub ligatures: Option<bool>,
}

impl Config {
    /// Parses a configuration file.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error| error.to_string())
    }

    /// Loads the user's configuration: the default if there is none, or if
    /// it cannot be read (then it says why on stderr).
    pub fn load() -> Self {
        let Some(path) = path() else { return Self::default() };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                eprintln!("telier: cannot read {}: {error}", path.display());
                return Self::default();
            }
        };
        Self::parse(&text).unwrap_or_else(|error| {
            eprintln!("telier: ignoring {}: {error}", path.display());
            Self::default()
        })
    }
}

/// Where the configuration file goes.
pub fn path() -> Option<PathBuf> {
    Some(system_folders::config_folder()?.join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
        let config = Config::parse("[terminal]\nengine = \"ghostty\"\n").unwrap();
        assert_eq!(config.terminal.engine.as_deref(), Some("ghostty"));
        // Unknown sections and keys are left for others.
        assert!(Config::parse("[other]\nx = 1\n[terminal]\nfont = \"x\"\n").is_ok());
        assert!(Config::parse("[terminal]\nengine = 3\n").is_err());
        let config = Config::parse("[panels.notes]\nexec = [\"notes\", \"--dark\"]\n").unwrap();
        assert_eq!(config.panels["notes"].exec, ["notes", "--dark"]);
        assert!(config.panels["notes"].enabled && config.panels["notes"].icon.is_none());
        let config =
            Config::parse("[panels.notes]\nexec = [\"notes\"]\nicon = \"~/n.svg\"\norder = 5\noffered = false\n")
                .unwrap();
        let notes = &config.panels["notes"];
        assert_eq!((notes.icon.as_deref(), notes.order, notes.offered), (Some("~/n.svg"), Some(5), Some(false)));
        let config = Config::parse("[panels.web]\nenabled = false\n").unwrap();
        assert!(!config.panels["web"].enabled);
        assert!(Config::parse("[panels.notes]\nexec = 3\n").is_err());
        assert_eq!(Config::parse("[icons]\npack = \"none\"\n").unwrap().icons.pack.as_deref(), Some("none"));
        assert!(Config::default().web.sessions);
        let config = Config::parse("[web]\nsessions = false\n").unwrap();
        assert!(!config.web.sessions && config.web.devtools);
        assert!(!Config::parse("[web]\nupdates = false\n").unwrap().web.updates);
        assert!(!Config::parse("[web]\ndevtools = false\n").unwrap().web.devtools);
        let config = Config::parse("[theme.light]\nfocus = \"#112233\"\n").unwrap();
        assert_eq!(config.theme.light.focus.as_deref(), Some("#112233"));
        assert_eq!(config.window.decorations, Decorations::Telier);
        let config = Config::parse("[window]\ndecorations = \"system\"\n").unwrap();
        assert_eq!(config.window.decorations, Decorations::System);
        assert!(Config::parse("[window]\ndecorations = \"none\"\n").is_err());
    }
}

pub mod pieces;
