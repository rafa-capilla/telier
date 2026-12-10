//! Files out of the tree: dragged, told to the host and delivered where
//! they were let go, or opened in the pane that shows them. Each needs its
//! type first, and the disk and the receiver may be slow: each is waited
//! for in a thread.

use files_core::view::Opening;
use panel_protocol::ToHost;
use panel_toolkit::Waker;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

#[derive(Default)]
pub struct Sending {
    /// The file dragged last, until its type is known.
    dragged: Option<(PathBuf, Receiver<String>)>,
    /// The files to open, until their types are known; one without a type
    /// is not opened.
    opened: Vec<(Opening, Receiver<String>)>,
    /// Those the host was told about and did not end, by their number, with
    /// their type: a pane that opens for one may take longer than the next
    /// drag.
    told: BTreeMap<u64, (PathBuf, String)>,
    last: u64,
}

/// The type of the file at `path`, once it is known; the panel wakes then.
fn media_type(path: PathBuf, waker: Waker) -> Receiver<String> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        if let Some(media_type) = content_sending::media_type(&path) {
            let _ = sender.send(media_type);
            waker.wake();
        }
    });
    receiver
}

impl Sending {
    pub fn drag(&mut self, path: PathBuf, waker: Waker) {
        self.dragged = Some((path.clone(), media_type(path, waker)));
    }

    pub fn open(&mut self, opening: Opening, waker: Waker) {
        let receiver = media_type(opening.path.clone(), waker);
        self.opened.push((opening, receiver));
    }

    /// A button went down or up: what was not told yet is not dragged.
    pub fn forget_dragged(&mut self) {
        self.dragged = None;
    }

    /// What to tell the host, of what has its type known, in the order it
    /// was asked.
    pub fn requests(&mut self) -> Vec<ToHost> {
        let mut requests = Vec::new();
        while let Some((opening, receiver)) = self.opened.first() {
            match receiver.try_recv() {
                Ok(media_type) => requests.push(ToHost::ContentOpen {
                    path: opening.path.to_string_lossy().into_owned(),
                    media_type,
                    new_tab: opening.new_tab,
                }),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
            self.opened.remove(0);
        }
        if let Some(media_type) = self.dragged.as_ref().and_then(|(_, receiver)| receiver.try_recv().ok()) {
            let (path, _) = self.dragged.take().expect("it was there");
            self.last += 1;
            self.told.insert(self.last, (path, media_type.clone()));
            requests.push(ToHost::DragStart { drag: self.last, media_type });
        }
        requests
    }

    pub fn drag_ended(&mut self, drag: u64, target: Option<&str>) {
        let Some((path, media_type)) = self.told.remove(&drag) else { return };
        let Some(target) = target.map(str::to_string) else { return };
        std::thread::spawn(move || {
            if let Err(error) = content_sending::deliver(&path, &media_type, &target) {
                eprintln!("files: cannot send {} to {target}: {error}", path.display());
            }
        });
    }
}
