//! The folder of a new project: chosen in the system's own window, or typed
//! where there is none.

use panel_protocol::ToHost;
use panel_toolkit::{KeyInput, Waker};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

/// What was chosen in the system's window: nothing, if it was closed.
type Chosen = Result<Option<PathBuf>, String>;

#[derive(Default)]
pub struct NewProject {
    waker: Option<Waker>,
    /// Where what is chosen comes from, with the system's window open.
    choosing: Option<Receiver<Chosen>>,
    typed: Option<String>,
}

fn request(folder: String) -> ToHost {
    // The host says whether it can be one.
    ToHost::ProjectOpenFolder { folder }
}

impl NewProject {
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Opens the system's window, without waiting; one at a time.
    pub fn choose(&mut self) {
        let is_free = self.choosing.is_none() && self.typed.is_none();
        let Some(waker) = self.waker.clone().filter(|_| is_free) else { return };
        let (sender, receiver) = channel();
        self.choosing = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(file_choosing::choose_folder("Folder of the new project"));
            waker.wake();
        });
    }

    /// Takes what the user did in the system's window, if it is closed.
    /// Returns what to ask of the host, and whether anything changed.
    pub fn poll(&mut self) -> (Option<ToHost>, bool) {
        match self.choosing.as_ref().and_then(|choosing| choosing.try_recv().ok()) {
            Some(chosen) => (self.chosen(chosen), true),
            None => (None, false),
        }
    }

    fn chosen(&mut self, chosen: Chosen) -> Option<ToHost> {
        self.choosing = None;
        match chosen {
            Ok(folder) => folder.map(|folder| request(folder.to_string_lossy().into_owned())),
            Err(error) => {
                eprintln!("workshop: the folder is typed: {error}");
                let here = std::env::current_dir().unwrap_or_default();
                self.typed = Some(here.to_string_lossy().into_owned());
                None
            }
        }
    }

    /// The folder being typed.
    pub fn typed(&self) -> Option<&str> {
        self.typed.as_deref()
    }

    pub fn stop_typing(&mut self) {
        self.typed = None;
    }

    /// A key while typing. Returns what to ask of the host.
    pub fn key(&mut self, key: &KeyInput) -> Option<ToHost> {
        let folder = self.typed.as_mut()?;
        match (key.key.as_deref(), key.text.as_deref()) {
            (Some("Escape"), _) => self.typed = None,
            (Some("Backspace"), _) => drop(folder.pop()),
            (Some("Enter"), _) => return Some(request(folder.clone())),
            (None, Some(text)) if !key.ctrl && !key.alt => folder.push_str(text),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_chosen_is_asked_for() {
        let mut project = NewProject::default();
        assert_eq!(project.chosen(Ok(None)), None);
        assert_eq!(project.chosen(Ok(Some("/a".into()))), Some(request("/a".into())));
        assert_eq!(project.typed(), None);
    }

    #[test]
    fn without_a_window_it_is_typed() {
        let mut project = NewProject::default();
        assert_eq!(project.chosen(Err("no portal".into())), None);
        let before = project.typed().unwrap().to_string();
        project.key(&KeyInput { text: Some("b".into()), ..KeyInput::default() });
        let enter = KeyInput { key: Some("Enter".into()), ..KeyInput::default() };
        assert_eq!(project.key(&enter), Some(request(format!("{before}b"))));
        project.key(&KeyInput { key: Some("Escape".into()), ..KeyInput::default() });
        assert_eq!(project.typed(), None);
    }
}
