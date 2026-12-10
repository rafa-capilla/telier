//! The folders unfolded, what each has, the rows they make and the one
//! selected. Everything goes by path, so that it survives reading again.

use crate::listing::{EntryKind, Listing};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What a folder has, or why it cannot be read.
pub type Contents = Result<Listing, String>;

/// What the row of a folder that does not answer says.
const NOT_RESPONDING: &str = "not responding";

/// What `listing` has that `known` had not.
fn new_entries(folder: &Path, known: &Listing, listing: &Listing) -> Vec<PathBuf> {
    let had: HashSet<&OsStr> = known.entries().iter().map(|entry| entry.name.as_os_str()).collect();
    let new = listing.entries().iter().filter(|entry| !had.contains(entry.name.as_os_str()));
    new.map(|entry| folder.join(&entry.name)).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    /// How many folders it is inside; the root, none.
    pub depth: usize,
    pub kind: EntryKind,
    pub unfolded: bool,
    /// Why it cannot be read.
    pub problem: Option<String>,
}

#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    /// Also those that are not in sight now, to be as they were when they
    /// are.
    unfolded: BTreeSet<PathBuf>,
    /// What each folder in sight and unfolded has, once read.
    contents: BTreeMap<PathBuf, Contents>,
    /// The folders that do not answer.
    stuck: BTreeSet<PathBuf>,
    /// What one reading found and none after it yet: it is not shown, as it
    /// may be gone at once (a lock, a file written and renamed).
    unconfirmed: BTreeSet<PathBuf>,
    selected: PathBuf,
}

impl Tree {
    /// The root, unfolded and selected.
    pub fn new(root: PathBuf) -> Self {
        let unfolded = BTreeSet::from([root.clone()]);
        let (contents, stuck, unconfirmed) = (BTreeMap::new(), BTreeSet::new(), BTreeSet::new());
        Self { selected: root.clone(), root, unfolded, contents, stuck, unconfirmed }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn selected(&self) -> &Path {
        &self.selected
    }

    /// The folders unfolded whose folders above all are, and are still
    /// there: those to follow on the disk.
    pub fn open_folders(&self) -> BTreeSet<PathBuf> {
        let mut open = BTreeSet::new();
        // Parents come before what is inside them.
        for folder in &self.unfolded {
            let is_open = *folder == self.root
                || folder.parent().zip(folder.file_name()).is_some_and(|(parent, name)| {
                    let listing = self.contents.get(parent).and_then(|contents| contents.as_ref().ok());
                    open.contains(parent)
                        && listing.is_some_and(|listing| listing.unfolds(name))
                        && !self.unconfirmed.contains(folder)
                });
            if is_open {
                open.insert(folder.clone());
            }
        }
        open
    }

    /// Forgets what the folders that are not in `open` have.
    pub fn keep(&mut self, open: &BTreeSet<PathBuf>) {
        self.contents.retain(|folder, _| open.contains(folder));
        self.unconfirmed.retain(|path| path.parent().is_some_and(|folder| open.contains(folder)));
    }

    /// What `folder` has now. Returns whether it is something else than
    /// before. What was not there before is shown once another reading
    /// finds it too; the first reading of a folder shows everything.
    pub fn set_contents(&mut self, folder: &Path, contents: Contents) -> bool {
        // What was looked at is what it was, until it is looked at again.
        let known = self.contents.get(folder).and_then(|known| known.as_ref().ok());
        let contents = match (contents, known) {
            (Ok(listing), Some(known)) => Ok(listing.with_kinds_of(known)),
            (contents, _) => contents,
        };
        let new = known.zip(contents.as_ref().ok()).map(|(known, listing)| new_entries(folder, known, listing));
        let is_confirmed = self.confirm(folder, contents.as_ref().ok(), new.unwrap_or_default());
        if self.contents.get(folder) == Some(&contents) {
            return is_confirmed;
        }
        let before = self.contents.insert(folder.to_path_buf(), contents);
        self.settle_selection(folder, before);
        true
    }

    /// Shows what was unconfirmed in `folder` and is still there, forgets
    /// what is not, and leaves `new` unconfirmed. Returns whether something
    /// is shown now that was not.
    fn confirm(&mut self, folder: &Path, listing: Option<&Listing>, new: Vec<PathBuf>) -> bool {
        let waiting: Vec<PathBuf> =
            self.unconfirmed.iter().filter(|path| path.parent() == Some(folder)).cloned().collect();
        let mut is_confirmed = false;
        for path in waiting {
            self.unconfirmed.remove(&path);
            let name = path.file_name().unwrap_or_default();
            is_confirmed |= listing.is_some_and(|listing| listing.position(name).is_some());
        }
        self.unconfirmed.extend(new);
        is_confirmed
    }

    /// Whether `folder` has something to confirm with another reading.
    pub fn has_unconfirmed(&self, folder: &Path) -> bool {
        self.unconfirmed.iter().any(|path| path.parent() == Some(folder))
    }

    fn is_shown(&self, folder: &Path, name: &OsStr) -> bool {
        !self.unconfirmed.contains(&folder.join(name))
    }

    /// What each of these entries of `folder` that were looked at is.
    /// Returns whether one is something else than before.
    pub fn set_kinds(&mut self, folder: &Path, kinds: &[(OsString, EntryKind)]) -> bool {
        let Some(Ok(listing)) = self.contents.get(folder) else { return false };
        let contents = Ok(listing.with_kinds(kinds));
        if self.contents.get(folder) == Some(&contents) {
            return false;
        }
        let before = self.contents.insert(folder.to_path_buf(), contents);
        self.settle_selection(folder, before);
        true
    }

    /// The folders that do not answer now. Returns whether they are others.
    pub fn set_stuck(&mut self, stuck: BTreeSet<PathBuf>) -> bool {
        let is_different = self.stuck != stuck;
        self.stuck = stuck;
        is_different
    }

    /// If what was selected is no longer in `folder`, or was inside
    /// something that is not, selects what comes after it, before it, or the
    /// folder.
    fn settle_selection(&mut self, folder: &Path, before: Option<Contents>) {
        let Ok(inside) = self.selected.strip_prefix(folder) else { return };
        let Some(name) = inside.iter().next() else { return };
        let listing = match self.contents.get(folder) {
            Some(Ok(listing)) => listing,
            _ => {
                self.selected = folder.to_path_buf();
                return;
            }
        };
        if let Some(position) = listing.position(name) {
            // Still there, but perhaps no longer a folder.
            if !listing.entries()[position].kind.unfolds() {
                self.selected = folder.join(name);
            }
            return;
        }
        let before = before.and_then(Result::ok).unwrap_or_default();
        let entries = before.entries();
        let position = before.position(name).unwrap_or(entries.len());
        let after = entries.iter().skip(position + 1);
        let previous = entries[..position.min(entries.len())].iter().rev();
        let neighbour = after.chain(previous).find(|entry| listing.position(&entry.name).is_some());
        let neighbour = neighbour.filter(|entry| self.is_shown(folder, &entry.name));
        self.selected = neighbour.map_or_else(|| folder.to_path_buf(), |entry| folder.join(&entry.name));
    }

    pub fn select(&mut self, path: &Path) {
        self.selected = path.to_path_buf();
    }

    pub fn unfold(&mut self, folder: &Path) {
        self.unfolded.insert(folder.to_path_buf());
    }

    /// Folds `folder`; a selection inside passes to it.
    pub fn fold(&mut self, folder: &Path) {
        self.unfolded.remove(folder);
        if self.selected.starts_with(folder) {
            self.selected = folder.to_path_buf();
        }
    }

    pub fn is_unfolded(&self, folder: &Path) -> bool {
        self.unfolded.contains(folder)
    }

    /// The rows in sight, from the root.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.add_row(self.root.clone(), 0, EntryKind::Folder, &mut rows);
        rows
    }

    fn add_row(&self, path: PathBuf, depth: usize, kind: EntryKind, rows: &mut Vec<Row>) {
        let unfolded = kind.unfolds() && self.is_unfolded(&path);
        let contents = if unfolded { self.contents.get(&path) } else { None };
        let problem = match contents {
            _ if unfolded && self.stuck.contains(&path) => Some(NOT_RESPONDING.to_string()),
            contents => contents.and_then(|contents| contents.as_ref().err().cloned()),
        };
        let listing = contents.and_then(|contents| contents.as_ref().ok());
        rows.push(Row { path: path.clone(), depth, kind, unfolded, problem });
        for entry in listing.map_or(&[][..], Listing::entries).iter().filter(|entry| self.is_shown(&path, &entry.name))
        {
            self.add_row(path.join(&entry.name), depth + 1, entry.kind, rows);
        }
    }
}
