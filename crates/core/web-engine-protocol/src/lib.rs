//! What a pane of the web and the engine that has its pages say to each
//! other: a JSON object per line, over a socket. Any engine that understands
//! it can show the pages. The pictures go apart, in a file of shared memory
//! whose path the engine gives with each of them.
//!
//! Sizes and points are in pixels of the screen.

#![deny(clippy::disallowed_methods, clippy::disallowed_types)]

use serde::{Deserialize, Serialize};

/// A page, by the number its pane gave it, or the engine if it opened it.
pub type PageId = u64;

/// The numbers of the pages that the engine opens start here.
pub const FIRST_OF_ENGINE: PageId = 1 << 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "order", rename_all = "snake_case")]
pub enum ToEngine {
    /// A new page, at `url`. Without the profile if it is `ephemeral`.
    Open {
        page: PageId,
        url: String,
        ephemeral: bool,
        width: u32,
        height: u32,
        scale: f64,
    },
    Navigate {
        page: PageId,
        url: String,
    },
    Reload {
        page: PageId,
    },
    Stop {
        page: PageId,
    },
    /// Through its history, so many pages forward (back, if negative).
    Travel {
        page: PageId,
        steps: i32,
    },
    Resize {
        page: PageId,
        width: u32,
        height: u32,
        scale: f64,
    },
    /// Whether it is seen: only then it gives pictures.
    Show {
        page: PageId,
        shown: bool,
    },
    /// The last picture was read: the next one can be written over it.
    PictureRead {
        page: PageId,
    },
    Key {
        page: PageId,
        key: Key,
    },
    Mouse {
        page: PageId,
        mouse: Mouse,
    },
    /// The wheel, in pixels, down and to the right.
    Wheel {
        page: PageId,
        x: i32,
        y: i32,
        down: i32,
        right: i32,
        modifiers: Modifiers,
    },
    /// Text that is put where the caret is.
    Insert {
        page: PageId,
        text: String,
    },
    /// Asks for the text that is selected.
    Copy {
        page: PageId,
    },
    /// What its question is answered with.
    Answer {
        page: PageId,
        accepted: bool,
        text: String,
    },
    /// Does something to what is being edited, or selected.
    Edit {
        page: PageId,
        command: Edit,
    },
    /// The files it asked for; none, if nothing was chosen.
    Files {
        page: PageId,
        paths: Vec<String>,
    },
    /// Downloads an address.
    Save {
        page: PageId,
        url: String,
    },
    /// Opens the developer tools of the page, at a point of it: they are a
    /// page that it opens.
    Inspect {
        page: PageId,
        x: i32,
        y: i32,
    },
    /// What is being composed (by an input method), over what was before;
    /// the caret, in characters of it. Empty, nothing is any more.
    Compose {
        page: PageId,
        text: String,
        caret: usize,
    },
    /// Stops a download, of any page of the pane.
    StopDownload {
        page: PageId,
        id: String,
    },
    Close {
        page: PageId,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum FromEngine {
    /// A picture is in the file `path`, from its start: rows of four bytes
    /// per pixel, blue first.
    Picture {
        page: PageId,
        path: String,
        width: u32,
        height: u32,
    },
    Address {
        page: PageId,
        url: String,
    },
    Title {
        page: PageId,
        title: String,
    },
    Loading {
        page: PageId,
        loading: bool,
    },
    /// Where it has been, and which it shows.
    History {
        page: PageId,
        urls: Vec<String>,
        current: usize,
    },
    /// An address could not be opened.
    Failed {
        page: PageId,
        url: String,
        why: String,
    },
    /// The shape of the pointer over it, by its CSS name.
    Pointer {
        page: PageId,
        shape: String,
    },
    /// The text that was selected in it, when it was asked.
    Copied {
        page: PageId,
        text: String,
    },
    /// It opened a window, which is a page with a number of the engine's.
    Opened {
        page: PageId,
        opener: PageId,
    },
    /// It asks for an address to be opened behind it.
    /// `from` is the address of who asks, in the page, when it does.
    Behind {
        page: PageId,
        url: String,
        #[serde(default)]
        from: String,
    },
    /// It asks something, and stops until it is answered; only `alert`
    /// cannot be refused.
    Dialog {
        page: PageId,
        message: String,
        is_question: bool,
        /// Whether it is answered with a text, and the one it proposes.
        is_prompt: bool,
        proposed: String,
    },
    /// The menu of a point of it was asked for.
    Menu {
        page: PageId,
        menu: Menu,
    },
    /// It asks for files of the user's, and waits for them; or for a folder,
    /// which no engine gives yet, and then it does not.
    Files {
        page: PageId,
        wanted: Wanted,
    },
    /// What is explained of what is under the pointer; empty, nothing.
    Tooltip {
        page: PageId,
        text: String,
    },
    /// Whether text can be written where the caret is.
    Editing {
        page: PageId,
        editing: bool,
    },
    /// Where what is being composed is.
    Composing {
        page: PageId,
        area: Area,
    },
    /// It does not ask any more.
    DialogClosed {
        page: PageId,
    },
    /// A download of it, and the name it proposes.
    DownloadBegan {
        page: PageId,
        id: String,
        name: String,
    },
    DownloadWentOn {
        page: PageId,
        id: String,
        received: u64,
        total: u64,
    },
    /// It is whole, in the file `path`, which is the pane's.
    DownloadEnded {
        page: PageId,
        id: String,
        path: String,
    },
    DownloadStopped {
        page: PageId,
        id: String,
    },
    /// Its process fell.
    Crashed {
        page: PageId,
    },
    Closed {
        page: PageId,
    },
}

/// What can be done to what is being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Undo,
    Redo,
    /// Takes out what is selected.
    Delete,
    SelectAll,
}

/// What is at the point whose menu is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Menu {
    pub x: i32,
    pub y: i32,
    /// The address of the link and of the image there, if any.
    pub link: String,
    /// The address of what is there, whose link and image they are.
    pub from: String,
    pub image: String,
    /// What is selected.
    pub selected: String,
    pub editable: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The files that a page asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    pub several: bool,
    pub folder: bool,
    /// Of any kind, if there are none.
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
}

/// A key, pressed and released.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Key {
    /// Its name, if it has one (`Enter`), as in the DOM.
    pub name: Option<String>,
    /// The key of the keyboard (`KeyA`), as in the DOM.
    pub code: Option<String>,
    /// The text it writes.
    pub text: Option<String>,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Move,
    Press,
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mouse {
    pub action: Action,
    /// Of a press or a release; of a move, the one that is held.
    pub button: Option<Button>,
    pub x: i32,
    pub y: i32,
    /// The clicks in a row.
    pub clicks: u32,
    #[serde(default)]
    pub modifiers: Modifiers,
}

impl ToEngine {
    pub fn page(&self) -> PageId {
        match self {
            Self::Open { page, .. }
            | Self::Navigate { page, .. }
            | Self::Reload { page }
            | Self::Stop { page }
            | Self::Travel { page, .. }
            | Self::Resize { page, .. }
            | Self::Show { page, .. }
            | Self::PictureRead { page }
            | Self::Key { page, .. }
            | Self::Mouse { page, .. }
            | Self::Wheel { page, .. }
            | Self::Insert { page, .. }
            | Self::Copy { page }
            | Self::Answer { page, .. }
            | Self::Edit { page, .. }
            | Self::Files { page, .. }
            | Self::Save { page, .. }
            | Self::Inspect { page, .. }
            | Self::Compose { page, .. }
            | Self::StopDownload { page, .. }
            | Self::Close { page } => *page,
        }
    }
}

/// `message` as the line that is sent.
pub fn line(message: &impl Serialize) -> String {
    let mut text = serde_json::to_string(message).expect("messages are always JSON");
    text.push('\n');
    text
}

/// What a line says; nothing if it is of another version.
pub fn parse<Message: for<'a> Deserialize<'a>>(line: &str) -> Option<Message> {
    serde_json::from_str(line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_come_back() {
        let modifiers = Modifiers { ctrl: true, ..Modifiers::default() };
        let key = Key { text: Some("ñ".into()), modifiers, ..Key::default() };
        let mouse = Mouse { action: Action::Press, button: Some(Button::Middle), x: -1, y: 2, clicks: 2, modifiers };
        let url = || "https://a.b/\n".to_string();
        for order in [
            ToEngine::Open { page: 1, url: url(), ephemeral: true, width: 2, height: 3, scale: 1.5 },
            ToEngine::Navigate { page: 1, url: url() },
            ToEngine::Reload { page: 1 },
            ToEngine::Stop { page: 1 },
            ToEngine::Travel { page: 1, steps: -2 },
            ToEngine::Resize { page: 1, width: 2, height: 3, scale: 1.0 },
            ToEngine::Show { page: 1, shown: false },
            ToEngine::PictureRead { page: 1 },
            ToEngine::Key { page: 1, key },
            ToEngine::Mouse { page: 1, mouse },
            ToEngine::Wheel { page: 1, x: 1, y: 2, down: -3, right: 4, modifiers },
            ToEngine::Insert { page: 1, text: "a\nb".into() },
            ToEngine::Copy { page: 1 },
            ToEngine::Answer { page: 1, accepted: true, text: "a".into() },
            ToEngine::Edit { page: 1, command: Edit::SelectAll },
            ToEngine::Files { page: 1, paths: vec!["/a b".into()] },
            ToEngine::Save { page: 1, url: url() },
            ToEngine::Inspect { page: 1, x: 1, y: 2 },
            ToEngine::Compose { page: 1, text: "に".into(), caret: 1 },
            ToEngine::StopDownload { page: 1, id: "a-1".into() },
            ToEngine::Close { page: 1 },
        ] {
            let text = line(&order);
            assert_eq!(text.matches('\n').count(), 1, "{text}");
            assert_eq!(parse::<ToEngine>(&text), Some(order.clone()));
            assert_eq!(order.page(), 1);
        }
    }

    #[test]
    fn events_come_back() {
        for event in [
            FromEngine::Picture { page: 1, path: "/a b".into(), width: 2, height: 3 },
            FromEngine::Address { page: 1, url: "https://a.b".into() },
            FromEngine::Title { page: 1, title: "a\nb".into() },
            FromEngine::Loading { page: 1, loading: true },
            FromEngine::History { page: 1, urls: vec!["https://a.b".into()], current: 0 },
            FromEngine::Failed { page: 1, url: "https://a.b".into(), why: "no".into() },
            FromEngine::Pointer { page: 1, shape: "text".into() },
            FromEngine::Copied { page: 1, text: "a".into() },
            FromEngine::Opened { page: 2, opener: 1 },
            FromEngine::Behind { page: 1, url: "https://a.b".into(), from: "https://c.d/".into() },
            FromEngine::Dialog {
                page: 1,
                message: "a".into(),
                is_question: true,
                is_prompt: true,
                proposed: "b".into(),
            },
            FromEngine::Menu { page: 1, menu: Menu { x: 1, link: "https://a.b".into(), ..Menu::default() } },
            FromEngine::Files {
                page: 1,
                wanted: Wanted { several: true, folder: false, extensions: vec!["png".into()] },
            },
            FromEngine::Tooltip { page: 1, text: "a".into() },
            FromEngine::Editing { page: 1, editing: true },
            FromEngine::Composing { page: 1, area: Area { x: 1, y: 2, width: 3, height: 4 } },
            FromEngine::DialogClosed { page: 1 },
            FromEngine::DownloadBegan { page: 1, id: "a-1".into(), name: "a.zip".into() },
            FromEngine::DownloadWentOn { page: 1, id: "a-1".into(), received: 1, total: 2 },
            FromEngine::DownloadEnded { page: 1, id: "a-1".into(), path: "/a".into() },
            FromEngine::DownloadStopped { page: 1, id: "a-1".into() },
            FromEngine::Crashed { page: 1 },
            FromEngine::Closed { page: 1 },
        ] {
            assert_eq!(parse::<FromEngine>(&line(&event)), Some(event));
        }
    }

    #[test]
    fn what_is_not_understood() {
        for text in ["", "{}", r#"{"order":"fly","page":1}"#] {
            assert_eq!(parse::<ToEngine>(text), None);
        }
    }
}
