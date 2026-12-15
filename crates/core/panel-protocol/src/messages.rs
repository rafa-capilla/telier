//! The messages: [`ToHost`] (panels and the CLI to the host) and
//! [`ToPanel`] (the host to a panel), and the places they name.

use crate::input::{Clipboard, Copied, KeyInput, MouseInput, ScrollInput, TextArea};
use crate::shortcuts::{Shortcut, ShortcutChange};
use color_theme::{Look, LookChange, Palette, Theme};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The version of these messages. What a side does not know of the other's
/// is ignored, so it only grows when that is not enough.
pub const VERSION: u32 = 1;

/// How long, in bytes, the state of a panel can be.
pub const MAX_STATE: usize = 256 * 1024;

/// Messages to the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum ToHost {
    /// A panel says which pane it is (its `TELIER_PANE`), the media ranges it accepts
    /// (`text/*`…), so that it can be a target for content, and the media
    /// types it can give what it shows in ([`ToPanel::Give`]).
    #[serde(rename = "pane.hello")]
    Hello {
        pane: String,
        #[serde(default)]
        accepts: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        gives: Vec<String>,
        /// The [`VERSION`] the panel speaks; the first without it.
        #[serde(default = "first_version")]
        version: u32,
    },
    /// The panel drew a frame of this size into its buffer.
    #[serde(rename = "pane.frame")]
    Frame { width: u32, height: u32 },
    /// What the panel shows now, for the bar the host draws above it.
    #[serde(rename = "pane.title")]
    Title { title: String },
    /// The file the panel shows now, of this media type if it knows, so
    /// that the host can offer to open it with other programs; none when
    /// it shows no file.
    #[serde(rename = "pane.showing")]
    Showing {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
        media_type: Option<String>,
    },
    /// What the panel has open, in a text only it understands, to have it
    /// again next time ([`ToPanel::Restore`]); none, nothing to keep. At
    /// most [`MAX_STATE`] bytes.
    #[serde(rename = "pane.state")]
    State {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
    },
    /// The controls of the pane's bar that are on, by their names (those of
    /// `[[controls]]` in the description of its kind); none, all off.
    #[serde(rename = "pane.controls")]
    Controls {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        on: Vec<String>,
    },
    /// What closing the panel would lose, none when nothing: the host asks
    /// first.
    #[serde(rename = "pane.losing")]
    Losing { losses: Vec<Loss> },
    /// Asks, as closing the pane does, before closing a part of it named
    /// `what` that would lose `losses`; if the user closes anyway, the host
    /// answers with [`ToPanel::Answered`] and `tag`.
    #[serde(rename = "pane.ask_closing")]
    AskClosing { what: String, losses: Vec<Loss>, tag: String },
    #[serde(rename = "bus.subscribe")]
    Subscribe { topic: String },
    #[serde(rename = "bus.publish")]
    Publish { topic: String, data: Value },
    /// Opens a pane, named `name` if given. Replies [`Opened`] once the
    /// panel has said hello, so it can be sent content right away.
    #[serde(rename = "pane.open")]
    Open {
        kind: String,
        #[serde(default, rename = "args")]
        arguments: Vec<String>,
        #[serde(default)]
        at: Option<OpenAt>,
        #[serde(default)]
        name: Option<String>,
        /// The folder the panel starts in: the caller's, so that a panel
        /// opened from a project works on it. Without it, the first root of
        /// the project it opens in, or the host's.
        #[serde(default, rename = "cwd", skip_serializing_if = "Option::is_none")]
        working_folder: Option<String>,
    },
    #[serde(rename = "pane.close")]
    Close { pane: String },
    /// Replies [`PaneList`].
    #[serde(rename = "pane.list")]
    List {},
    /// The kinds of panel that can be opened. Replies [`KindList`].
    #[serde(rename = "pane.kinds")]
    Kinds {},
    /// Moves `pane` to `edge` of `target`, or swaps them without an edge.
    #[serde(rename = "pane.move")]
    Move {
        pane: String,
        target: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<Edge>,
    },
    /// Saves the workspace that holds `pane` (the one in front without
    /// it), as `name` (its own without it): into its project, or as a loose
    /// workspace. Replies [`Saved`].
    #[serde(rename = "workspace.save")]
    WorkspaceSave {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
    /// Opens a saved workspace, or a new one from a template, in front.
    #[serde(rename = "workspace.open")]
    WorkspaceOpen { name: String },
    /// Replies [`WorkspaceList`].
    #[serde(rename = "workspace.list")]
    WorkspaceList {},
    /// Opens a new loose workspace with a terminal, in front.
    #[serde(rename = "workspace.new")]
    WorkspaceNew {},
    /// Puts text, or bytes of a media type, on a clipboard.
    #[serde(rename = "clipboard.set")]
    ClipboardSet {
        #[serde(flatten)]
        content: Copied,
        #[serde(default)]
        which: Clipboard,
    },
    /// Asks for what is on a clipboard: bytes of the first type it has that
    /// `types` take (media ranges: `image/png`, `image/*`…), or else its
    /// text. It comes back as
    /// [`ToPanel::Clipboard`].
    #[serde(rename = "clipboard.get")]
    ClipboardGet {
        #[serde(default)]
        which: Clipboard,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        types: Vec<String>,
    },
    /// What the panel shows, as asked with [`ToPanel::Give`] and its
    /// `request`: bytes of the type asked, or none if it cannot give them.
    #[serde(rename = "pane.given")]
    Given {
        request: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<Copied>,
    },
    /// How the operation asked with [`ToPanel::Operate`] and its `request`
    /// went: its result, an object, or why it was not done.
    #[serde(rename = "pane.operated")]
    Operated {
        request: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<serde_json::Map<String, Value>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Asks for what `pane` shows, in the first type it gives that `types`
    /// take (media ranges, the first preferred; any without them), or else
    /// as a PNG of its last frame if they take `image/png` or there are none. Replies a [`Copied`].
    #[serde(rename = "pane.read")]
    Read {
        pane: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        types: Vec<String>,
    },
    /// The pointer shape over the panel, by its CSS name ("text",
    /// "pointer", "default"…).
    #[serde(rename = "pane.pointer")]
    Pointer { shape: String },
    /// The pointer, pressed in the panel and still down, drags content of
    /// this media type from it: the host shows which panes take it, and
    /// [`ToPanel::DragEnd`], with the same `drag`, says where it was let go.
    #[serde(rename = "drag.start")]
    DragStart {
        /// The panel's own number for this drag.
        drag: u64,
        #[serde(rename = "type")]
        media_type: String,
    },
    /// Shows this file of this media type in the pane of the panel's
    /// workspace that takes it and had the focus last, or else in a new one
    /// beside the panel: in a new tab of it with `new_tab`, if it has tabs,
    /// or instead of what it shows.
    #[serde(rename = "content.open")]
    ContentOpen {
        path: String,
        #[serde(rename = "type")]
        media_type: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_tab: bool,
    },
    /// Text is written in the panel, there, and input methods can be used;
    /// without an area, none is.
    #[serde(rename = "pane.text_input")]
    TextInput {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area: Option<TextArea>,
    },
    /// Opens a project in this window, next to the ones open (or brings it
    /// to the front if it is), with `workspace` in front.
    #[serde(rename = "project.open")]
    ProjectOpen {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workspace: Option<String>,
    },
    /// Opens a folder as a project: the one that has it as a root, or a new
    /// one. A request is replied with the name of the project; otherwise
    /// [`ToPanel::FolderTaken`] says how it went. `~` is the user's folder.
    #[serde(rename = "project.open_folder")]
    ProjectOpenFolder { folder: String },
    /// Asks for what there is to open, which comes as [`ToPanel::Choices`].
    #[serde(rename = "choices.get")]
    ChoicesGet {},
    /// Deletes something saved, unless a window has it open: its file, not
    /// the folders of a project. A request is replied; otherwise
    /// [`ToPanel::ChoiceDeleted`] says how it went. If it went well,
    /// [`ToPanel::Choices`] comes after.
    #[serde(rename = "choices.delete")]
    ChoiceDelete { choice: OpenChoice },
    /// Moves a saved workspace to the project `to`, or out of any, unless a
    /// window has it or the projects open. A request is replied; otherwise
    /// [`ToPanel::ChoiceMoved`] says how it went. If it went well,
    /// [`ToPanel::Choices`] comes after.
    #[serde(rename = "choices.move")]
    ChoiceMove {
        workspace: SavedWorkspace,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
    },
    /// The pane the CLI runs in (its `TELIER_PANE`), sent before its
    /// request: the panes it names are read from there.
    #[serde(rename = "connection.caller")]
    Caller { pane: String },
    /// The panel wants the window's settings, now and whenever they
    /// change, as [`ToPanel::Settings`].
    #[serde(rename = "settings.watch")]
    SettingsWatch {},
    /// Changes the window's settings given; the rest stay.
    #[serde(rename = "settings.set")]
    SettingsSet(SettingsChange),
    /// While `grab` is on and the pane of the panel has the keys, every key
    /// goes to it, also those of a shortcut: to record one.
    #[serde(rename = "keys.grab")]
    KeysGrab { grab: bool },
}

fn first_version() -> u32 {
    1
}

/// Something saved that can be opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenChoice {
    pub name: String,
    pub kind: ChoiceKind,
}

/// Something saved, with what there is in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedChoice {
    #[serde(flatten)]
    pub choice: OpenChoice,
    /// The first folder of a project, or the one of a loose workspace, with `~` for the home folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The workspaces of a project, or the one that it is; none if the file
    /// cannot be read.
    #[serde(default)]
    pub workspaces: Vec<WorkspacePreview>,
}

/// Which workspace: one of a project, or a loose one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorkspace {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub name: String,
}

/// A saved workspace, to be shown small.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspacePreview {
    pub name: String,
    pub panes: Vec<PanePreview>,
}

/// A pane of a saved workspace: its kind and its sides, as fractions of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanePreview {
    pub kind: String,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// The drawing of a kind of panel: lines, each a run of points, in a square
/// of side 24.
pub type IconLines = Vec<Vec<(f32, f32)>>;

/// What closing a panel would lose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Loss {
    /// Changes not written, which the panel keeps in its state: only
    /// closing it for good loses them.
    Unsaved,
    /// A program running, named `program`, which ends with the panel;
    /// `comes_back` when it said how to run it again (OSC 7577), so only
    /// closing the panel for good loses it.
    Running { program: String, comes_back: bool },
}

impl Loss {
    /// Whether closing the panel loses it even when what is open is kept
    /// to open again (closing a project or the window).
    pub fn lost_when_kept(&self) -> bool {
        matches!(self, Loss::Running { comes_back: false, .. })
    }
}

/// How it is opened: a project with [`ToHost::ProjectOpen`], and the rest
/// with [`ToHost::WorkspaceOpen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChoiceKind {
    Project,
    /// A workspace of no project.
    Workspace,
    /// A workspace template.
    Template,
}

/// The window's settings, as a settings panel shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSettings {
    pub theme: Theme,
    #[serde(default)]
    pub look: Look,
    /// The side the tabs go on.
    pub tabs: Edge,
    /// The side the section of new panes goes on.
    pub new_panes: Edge,
    /// Whether the panes and the tab in front have round corners.
    #[serde(default = "rounded_by_default")]
    pub rounded: bool,
    /// Whether the theme is the one the desktop asks for; `theme` is the
    /// one it asks for now.
    #[serde(default)]
    pub follows_system: bool,
    /// The shortcuts of the keyboard, grouped by where they work.
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

fn rounded_by_default() -> bool {
    true
}

/// Some of the window's settings, to change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Of the theme in use.
    pub look: Option<LookChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_panes: Option<Edge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounded: Option<bool>,
    /// The theme, the desktop's from now on; a `theme` stops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows_system: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<ShortcutChange>,
}

/// Where a pane opens: at a column, at a spot (the right end by default),
/// on an edge of another pane, or over another pane, which comes back when
/// it closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OpenAt {
    Index(usize),
    Spot(Spot),
    Beside { pane: String, edge: Edge },
    Over { over: String },
}

/// A side of a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl std::str::FromStr for Edge {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        Ok(match text {
            "left" => Edge::Left,
            "right" => Edge::Right,
            "top" => Edge::Top,
            "bottom" => Edge::Bottom,
            _ => return Err(format!("no edge '{text}': left, right, top or bottom")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spot {
    /// The first column.
    Left,
    /// The last column.
    Right,
    /// Floating over the workspace.
    Float,
    /// Floating over the workspace, blocking the panes under it.
    Modal,
    /// In a new window of its own.
    #[serde(rename = "detached-window")]
    DetachedWindow,
    /// In a new window that belongs to the main one: where the system ties
    /// windows, it is minimized and restored with it and stays above it.
    #[serde(rename = "attached-window")]
    AttachedWindow,
}

impl std::str::FromStr for Spot {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        Ok(match text {
            "left" => Spot::Left,
            "right" => Spot::Right,
            "float" => Spot::Float,
            "modal" => Spot::Modal,
            "detached-window" => Spot::DetachedWindow,
            "attached-window" => Spot::AttachedWindow,
            _ => {
                return Err(format!("no spot '{text}': left, right, float, modal, detached-window or attached-window"))
            }
        })
    }
}

/// Messages to a panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum ToPanel {
    /// Your slot, the path of your buffer, and the theme and its palette
    /// to paint with (the theme's own colours without it).
    #[serde(rename = "pane.configure")]
    Configure {
        width: u32,
        height: u32,
        scale: f64,
        buffer: String,
        #[serde(default)]
        theme: Theme,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        palette: Option<Palette>,
    },
    /// What you had open ([`ToHost::State`]), if you had something: the
    /// first message after your hello. Only then say what you have open.
    #[serde(rename = "pane.restore")]
    Restore {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
    },
    /// Your last frame is shown: you may draw another.
    #[serde(rename = "pane.frame_done")]
    FrameDone {},
    #[serde(rename = "pane.focus")]
    Focus { focused: bool },
    #[serde(rename = "input.key")]
    Key(KeyInput),
    #[serde(rename = "input.scroll")]
    Scroll(ScrollInput),
    /// What an input method is composing, in place of what it was before,
    /// and the caret in it, in characters; empty, nothing is any more. Only
    /// for a panel with [`ToHost::TextInput`].
    #[serde(rename = "input.compose")]
    Compose {
        text: String,
        #[serde(default)]
        caret: usize,
    },
    /// Text that an input method wrote.
    #[serde(rename = "input.commit")]
    Commit { text: String },
    /// The pointer over the pane's content, in pixels of its buffer.
    #[serde(rename = "input.mouse")]
    Mouse(MouseInput),
    #[serde(rename = "bus.message")]
    Message { topic: String, data: Value, from: String },
    /// A control of the pane's bar was pressed, by its name.
    #[serde(rename = "pane.control")]
    Control { name: String },
    /// The user closes anyway what [`ToHost::AskClosing`] asked about with
    /// `tag`.
    #[serde(rename = "pane.answered")]
    Answered { tag: String },
    /// What is on a clipboard, as asked with [`ToHost::ClipboardGet`]:
    /// empty text if there is nothing.
    #[serde(rename = "clipboard.text")]
    Clipboard {
        #[serde(flatten)]
        content: Copied,
        #[serde(default)]
        which: Clipboard,
    },
    /// Give what you show in `media_type`, one of those you give, as
    /// [`ToHost::Given`] with the same `request`.
    #[serde(rename = "pane.give")]
    Give { request: u64, media_type: String },
    /// Do `operation`, one that your kind declares, with `input`, its
    /// arguments; say how it went with [`ToHost::Operated`] and the same
    /// `request`.
    #[serde(rename = "pane.operate")]
    Operate { request: u64, operation: String, input: Value },
    /// Show this file (content delivered through OPCP, or opened by another
    /// panel), of this media type if the sender said: in a new tab with
    /// `new_tab`, if the panel has tabs.
    #[serde(rename = "pane.deliver")]
    Deliver {
        path: String,
        #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
        media_type: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_tab: bool,
    },
    /// What you dragged ([`ToHost::DragStart`]) was let go on the pane with
    /// this address, which takes it and may be a new one, to deliver it
    /// there over OPCP; without one, nowhere.
    #[serde(rename = "drag.end")]
    DragEnd {
        drag: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// What there is to open, as asked with [`ToHost::ChoicesGet`]: the
    /// projects, the recent ones first, the workspaces and the templates.
    #[serde(rename = "choices.list")]
    Choices {
        choices: Vec<SavedChoice>,
        /// The drawings of the kinds of panel.
        #[serde(default)]
        icons: BTreeMap<String, IconLines>,
    },
    /// The folder asked with [`ToHost::ProjectOpenFolder`] opens, or why it
    /// cannot.
    #[serde(rename = "project.folder_taken")]
    FolderTaken {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// What was asked with [`ToHost::ChoiceMove`] is moved, or why it cannot
    /// be.
    #[serde(rename = "choices.moved")]
    ChoiceMoved {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// What was asked with [`ToHost::ChoiceDelete`] is deleted, or why it
    /// cannot be.
    #[serde(rename = "choices.deleted")]
    ChoiceDeleted {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// The window's settings, as asked with [`ToHost::SettingsWatch`].
    #[serde(rename = "settings.changed")]
    Settings(WindowSettings),
}
