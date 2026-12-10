//! The lanes: each a thread with its own watcher, so that one that hangs
//! stops nobody else.

use crate::mailbox::Mailbox;
use crate::reading::{list, look};
use crate::watching::FolderWatches;
use files_core::ports::{DiskLanes, Done, Found, Operation};
use files_core::session::Event;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};

enum Asked {
    Start(u64, Operation),
    Unwatch(PathBuf),
}

pub struct ThreadLanes {
    lanes: Vec<Sender<Asked>>,
    mailbox: Mailbox,
}

impl ThreadLanes {
    pub fn new(mailbox: Mailbox) -> Self {
        Self { lanes: Vec::new(), mailbox }
    }

    fn ask(&mut self, lane: usize, asked: Asked) {
        while self.lanes.len() <= lane {
            let number = self.lanes.len();
            let (sender, receiver) = channel::<Asked>();
            let mailbox = self.mailbox.clone();
            std::thread::spawn(move || {
                let mut watches = FolderWatches::new(&mailbox);
                for asked in receiver {
                    work(number, asked, &mut watches, &mailbox);
                }
            });
            self.lanes.push(sender);
        }
        // The thread only ends with the lanes.
        let _ = self.lanes[lane].send(asked);
    }
}

impl DiskLanes for ThreadLanes {
    fn start(&mut self, lane: usize, number: u64, operation: Operation) {
        self.ask(lane, Asked::Start(number, operation));
    }

    fn unwatch(&mut self, lane: usize, folder: &Path) {
        self.ask(lane, Asked::Unwatch(folder.to_path_buf()));
    }
}

fn work(lane: usize, asked: Asked, watches: &mut FolderWatches, mailbox: &Mailbox) {
    let (number, operation) = match asked {
        Asked::Start(number, operation) => (number, operation),
        Asked::Unwatch(folder) => {
            watches.unwatch(&folder);
            return;
        }
    };
    let found = match operation {
        Operation::Read { folder, watch } => {
            let watched = watch && watches.watch(&folder);
            Found::Read { watched, contents: list(&folder).map_err(|error| error.to_string()) }
        }
        Operation::Look { folder, entries } => Found::Look(look(&folder, entries)),
    };
    mailbox.put(Event::Done(Done { lane, number, found }));
}
