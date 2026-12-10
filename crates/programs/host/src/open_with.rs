//! Opening the file a pane shows with another program: those that OPCP
//! offers for it (a live instance gets it over OPCP; one that is not running
//! is launched with it), and the terminal programs of the native registry
//! (desktop entries with `Terminal=true`, such as an editor), which OPCP
//! cannot launch and telier runs itself in a pane over the one that shows
//! the file. The lists are made and the files sent on the Tokio runtime, and
//! a list comes back through `tell`.

use crate::opcp::PROGRAM;
use bytes::Bytes;
use opcp_desktop::core::{
    Activation, Bytes as ContentBytes, Content, Deliver, Destination, Location, MediaRange, MediaType, TypeHierarchy,
};
use opcp_desktop::{file_uri, media_type_of, Desktop, DesktopEntry, OfferOptions, ReceiverKind};
use std::ffi::OsString;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::runtime::Handle;
use workbench::open::PaneKey;

/// A program to open a file with.
#[derive(Debug, Clone)]
pub enum OpenWith {
    /// Reached through OPCP.
    Program { name: String, destination: Destination },
    /// Run with this command line in a terminal pane over the pane.
    InTerminal { name: String, command: Vec<String> },
}

impl OpenWith {
    pub fn name(&self) -> &str {
        match self {
            OpenWith::Program { name, .. } | OpenWith::InTerminal { name, .. } => name,
        }
    }
}

/// The programs to open the file of a pane with.
pub struct Offers {
    pub pane: PaneKey,
    pub path: PathBuf,
    pub choices: Vec<OpenWith>,
}

pub struct Opener {
    runtime: Handle,
    desktop: Arc<Desktop>,
    tell: Arc<dyn Fn(Offers) + Send + Sync>,
}

impl Opener {
    pub fn new(runtime: Handle, tell: impl Fn(Offers) + Send + Sync + 'static) -> Self {
        let _guard = runtime.enter();
        Self { runtime, desktop: Arc::new(Desktop::default()), tell: Arc::new(tell) }
    }

    /// Finds the programs for the file `path` of pane `pane`, of
    /// `media_type` if its panel said, and tells them.
    pub fn list(&self, pane: PaneKey, path: PathBuf, media_type: Option<String>) {
        let (desktop, tell) = (self.desktop.clone(), self.tell.clone());
        self.runtime.spawn(async move {
            match choices(&desktop, &path, media_type.as_deref()).await {
                Ok(choices) => tell(Offers { pane, path, choices }),
                Err(error) => eprintln!("telier: cannot open {} with another program: {error}", path.display()),
            }
        });
    }

    /// [`concreteness`], with the types the system knows.
    pub fn concreteness(&self, accepts: &[String], media_type: &str) -> Option<u8> {
        concreteness(accepts, media_type, self.desktop.hierarchy())
    }

    /// Sends file `path` to `destination`, launching it if needed.
    pub fn send(&self, destination: Destination, path: PathBuf) {
        let desktop = self.desktop.clone();
        self.runtime.spawn(async move {
            let sent = match content_of(&desktop, &path, None).and_then(|content| Deliver::new(vec![content]).ok()) {
                Some(request) => {
                    let activation = Activation { launch: true, save: false };
                    desktop.deliver(&destination, request, activation).await.map_err(|error| format!("{error:?}"))
                }
                None => Err("cannot read it".to_string()),
            };
            if let Err(error) = sent {
                let program = destination.program.as_str();
                eprintln!("telier: cannot open {} with {program}: {error}", path.display());
            }
        });
    }
}

/// How concretely some range of `accepts` takes `media_type`, as OPCP
/// matches them, if one does: naming it, naming a type it is a kind of, or
/// with a range of its own or of one of those.
pub fn concreteness(accepts: &[String], media_type: &str, hierarchy: &dyn TypeHierarchy) -> Option<u8> {
    let media_type = MediaType::parse(media_type).ok()?;
    let ranges = accepts.iter().filter_map(|range| MediaRange::parse(range).ok());
    let matching = ranges.filter(|range| range.matches_in(&media_type, hierarchy));
    let rank = |range: MediaRange| match (&range, range.matches(&media_type)) {
        (MediaRange::Exact(..), true) => 4,
        (MediaRange::Exact(..), false) => 3,
        (MediaRange::Type(_), true) => 2,
        (MediaRange::Type(_), false) => 1,
        (MediaRange::Any, _) => 0,
    };
    matching.map(rank).max()
}

/// The file at `path` as OPCP content: its location and a handle to read
/// it, of `media_type` or the one its name and contents say.
fn content_of(desktop: &Desktop, path: &Path, media_type: Option<&str>) -> Option<Content<Bytes, OwnedFd>> {
    let media_type = match media_type.and_then(|given| MediaType::parse(given).ok()) {
        Some(given) => given,
        None => media_type_of(path, desktop.hierarchy()).ok()?,
    };
    let location = Location::new(file_uri(path)?).ok()?;
    let file = std::fs::File::open(path).ok()?;
    Content::new(media_type, Some(location), Some(ContentBytes::Handle(OwnedFd::from(file)))).ok()
}

/// The programs for the file at `path`, sorted by name: those OPCP offers,
/// but telier, and the terminal ones.
async fn choices(desktop: &Desktop, path: &Path, media_type: Option<&str>) -> Result<Vec<OpenWith>, String> {
    let content = content_of(desktop, path, media_type).ok_or("cannot read it")?;
    let media_type = content.media_type().clone();
    let offers = desktop.receivers(&[content], OfferOptions::default()).await;
    let mut choices: Vec<OpenWith> = offers
        .into_iter()
        .filter(|offer| offer.kind == ReceiverKind::Program && offer.destination.program.as_str() != PROGRAM)
        .map(|offer| OpenWith::Program { name: offer.name, destination: offer.destination })
        .collect();
    choices.extend(terminal_programs(desktop, &media_type, path));
    choices.sort_by_key(|choice| choice.name().to_lowercase());
    Ok(choices)
}

/// The terminal programs of the native registry that take a file of
/// `media_type`, each with its command line for `path`.
fn terminal_programs(desktop: &Desktop, media_type: &MediaType, path: &Path) -> Vec<OpenWith> {
    DesktopEntry::ids(desktop.env())
        .into_iter()
        .filter_map(|id| DesktopEntry::locate(desktop.env(), &id))
        .filter(|entry| entry.terminal())
        .filter(|entry| entry.ranges().iter().any(|range| range.matches_in(media_type, desktop.hierarchy())))
        .filter_map(|entry| {
            let exec = entry.exec().filter(|exec| exec.file_code().is_some())?;
            let command: Option<Vec<String>> = exec
                .expand(&[OsString::from(path)], &entry.fields(None))
                .into_iter()
                .map(|argument| argument.into_string().ok())
                .collect();
            Some(OpenWith::InTerminal { name: entry.name(None)?, command: command.filter(|line| !line.is_empty())? })
        })
        .collect()
}
