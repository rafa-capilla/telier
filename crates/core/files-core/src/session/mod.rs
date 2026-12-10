//! The session of a tree: the tree, kept up with the disk.

use crate::following::{Following, Learnt};
use crate::ports::{Done, Notice, Ports};
use crate::tree::{Row, Tree};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(test)]
pub(crate) mod fake_disk;
#[cfg(test)]
mod random_tests;
#[cfg(test)]
mod tests;

/// What arrives from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Notice(Notice),
    Done(Done),
}

pub struct Session {
    tree: Tree,
    following: Following,
    ports: Ports,
    rows: Vec<Row>,
}

impl Session {
    pub fn new(root: PathBuf, ports: Ports) -> Self {
        let tree = Tree::new(root);
        let mut session = Self { rows: tree.rows(), tree, following: Following::default(), ports };
        session.reconcile();
        session
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The row selected.
    pub fn selected_index(&self) -> usize {
        self.rows.iter().position(|row| row.path == self.tree.selected()).unwrap_or(0)
    }

    /// What arrived, all at once, and what was waiting for its time. Returns
    /// whether there is something else to show.
    pub fn handle(&mut self, events: impl IntoIterator<Item = Event>) -> bool {
        let mut is_different = false;
        for event in events {
            match event {
                Event::Notice(notice) => self.following.notice(&notice),
                Event::Done(done) => match self.following.finish(done, self.ports.clock.now()) {
                    Some(Learnt::Contents(folder, contents)) => {
                        is_different |= self.tree.set_contents(&folder, contents);
                        if self.tree.has_unconfirmed(&folder) {
                            self.following.read_again(&folder);
                        }
                    }
                    Some(Learnt::Kinds(folder, kinds)) => is_different |= self.tree.set_kinds(&folder, &kinds),
                    None => {}
                },
            }
        }
        if is_different {
            // What is not shown yet changes nothing in sight.
            let before = (self.rows.clone(), self.tree.selected().to_path_buf());
            self.reconcile();
            return (&self.rows, self.tree.selected()) != (&before.0, before.1.as_path());
        }
        let is_different = self.advance();
        if is_different {
            self.rows = self.tree.rows();
        }
        is_different
    }

    /// Starts what is due. Returns whether the folders that do not answer
    /// are others.
    fn advance(&mut self) -> bool {
        self.following.advance(self.ports.clock.now(), &mut *self.ports.lanes);
        self.tree.set_stuck(self.following.stuck_readings().map(Path::to_path_buf).collect())
    }

    /// When [`Session::handle`] has to be called though nothing arrives.
    pub fn next_due(&self) -> Option<Duration> {
        self.following.next_due()
    }

    /// The panel gets the focus: everything is read again, in case a notice
    /// never arrived.
    pub fn focus(&mut self) {
        self.following.doubt_all();
        if self.advance() {
            self.rows = self.tree.rows();
        }
    }

    pub fn select(&mut self, path: &Path) {
        if self.rows.iter().any(|row| row.path == path) {
            self.tree.select(path);
        }
    }

    pub fn unfold(&mut self, folder: &Path) {
        if self.rows.iter().any(|row| row.path == folder && row.kind.unfolds()) {
            self.tree.unfold(folder);
            self.reconcile();
        }
    }

    pub fn fold(&mut self, folder: &Path) {
        self.tree.fold(folder);
        self.reconcile();
    }

    /// Follows what is open now and nothing else.
    fn reconcile(&mut self) {
        let open = self.tree.open_folders();
        self.tree.keep(&open);
        self.following.follow(&open, &mut *self.ports.lanes);
        self.advance();
        self.rows = self.tree.rows();
    }
}
