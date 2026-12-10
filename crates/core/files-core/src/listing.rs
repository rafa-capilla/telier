//! What a folder has, as read from the disk.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    /// A link to a folder: it unfolds like one.
    LinkToFolder,
    /// A link to something else, or to nothing.
    Link,
    /// A file that starts with `#!`.
    Script,
}

impl EntryKind {
    pub fn is_link(self) -> bool {
        matches!(self, EntryKind::LinkToFolder | EntryKind::Link)
    }

    pub fn unfolds(self) -> bool {
        matches!(self, EntryKind::Folder | EntryKind::LinkToFolder)
    }

    /// What is only known by touching it.
    fn is_looked_at(self) -> bool {
        matches!(self, EntryKind::LinkToFolder | EntryKind::Script)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// As the system has it: it may not be UTF-8.
    pub name: OsString,
    pub kind: EntryKind,
    /// The name to sort by.
    folded: String,
}

impl Entry {
    pub fn new(name: impl Into<OsString>, kind: EntryKind) -> Self {
        let name = name.into();
        let folded = name.to_string_lossy().to_lowercase();
        Self { name, kind, folded }
    }

    /// Whether it has to be touched, which may hang, to know what it is: a
    /// link, to know where it goes, and a file without an extension, to know
    /// whether it is a script.
    pub fn needs_a_look(&self) -> bool {
        match self.kind {
            EntryKind::Link | EntryKind::LinkToFolder => true,
            EntryKind::File | EntryKind::Script => !self.folded.chars().skip(1).any(|letter| letter == '.'),
            EntryKind::Folder => false,
        }
    }

    /// What unfolds first, then by name whatever its case, and by the exact
    /// name if that is the same.
    fn order(&self, other: &Entry) -> Ordering {
        let key = |entry: &Entry| !entry.kind.unfolds();
        (key(self).cmp(&key(other)))
            .then_with(|| self.folded.cmp(&other.folded))
            .then_with(|| self.name.cmp(&other.name))
    }
}

/// The entries of a folder, in the order they are shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing(Vec<Entry>);

impl Listing {
    pub fn new(mut entries: Vec<Entry>) -> Self {
        entries.sort_by(Entry::order);
        Self(entries)
    }

    /// With each of these entries that need a look being what is said.
    pub fn with_kinds(&self, kinds: &[(OsString, EntryKind)]) -> Self {
        let kinds: HashMap<&OsStr, EntryKind> = kinds.iter().map(|(name, kind)| (name.as_os_str(), *kind)).collect();
        let mut entries = self.0.clone();
        for entry in entries.iter_mut().filter(|entry| entry.needs_a_look()) {
            entry.kind = kinds.get(entry.name.as_os_str()).copied().unwrap_or(entry.kind);
        }
        Self::new(entries)
    }

    /// With what was found by looking at those that `known` has too, until
    /// they are looked at again.
    pub fn with_kinds_of(self, known: &Listing) -> Self {
        let looked_at = known.0.iter().filter(|entry| entry.kind.is_looked_at());
        let kinds: Vec<_> = looked_at.map(|entry| (entry.name.clone(), entry.kind)).collect();
        if kinds.is_empty() {
            return self;
        }
        self.with_kinds(&kinds)
    }

    /// Those that need a look, with what they seem to be now.
    pub fn to_look_at(&self) -> Vec<(OsString, EntryKind)> {
        let entries = self.0.iter().filter(|entry| entry.needs_a_look());
        entries.map(|entry| (entry.name.clone(), entry.kind)).collect()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// Whether it has something by this name that unfolds.
    pub fn unfolds(&self, name: &OsStr) -> bool {
        let folder = Entry::new(name, EntryKind::Folder);
        self.0.binary_search_by(|entry| entry.order(&folder)).is_ok()
    }

    pub fn position(&self, name: &OsStr) -> Option<usize> {
        self.0.iter().position(|entry| entry.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_first_and_then_by_name() {
        let listing = Listing::new(vec![
            Entry::new("b.rs", EntryKind::File),
            Entry::new("Zoo", EntryKind::LinkToFolder),
            Entry::new("A.rs", EntryKind::Link),
            Entry::new("src", EntryKind::Folder),
            Entry::new("a.rs", EntryKind::File),
        ]);
        let names: Vec<_> = listing.entries().iter().map(|entry| entry.name.to_str().unwrap()).collect();
        assert_eq!(names, ["src", "Zoo", "A.rs", "a.rs", "b.rs"]);
        assert!(listing.unfolds("src".as_ref()) && listing.unfolds("Zoo".as_ref()));
        assert!(!listing.unfolds("a.rs".as_ref()) && !listing.unfolds("SRC".as_ref()));
        assert_eq!(listing.position("a.rs".as_ref()), Some(3));
    }

    #[test]
    fn links_and_files_without_an_extension_need_a_look() {
        let listing = Listing::new(vec![
            Entry::new("run", EntryKind::File),
            Entry::new(".envrc", EntryKind::File),
            Entry::new("a.sh", EntryKind::File),
            Entry::new("bin", EntryKind::Folder),
            Entry::new("a.rs", EntryKind::Link),
        ]);
        let names: Vec<_> = listing.to_look_at().into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, [".envrc", "a.rs", "run"]);
        let looked = listing.with_kinds(&[("run".into(), EntryKind::Script), ("a.sh".into(), EntryKind::Script)]);
        let kind = |listing: &Listing, name: &str| listing.entries()[listing.position(name.as_ref()).unwrap()].kind;
        assert_eq!((kind(&looked, "run"), kind(&looked, "a.sh")), (EntryKind::Script, EntryKind::File));
        assert_eq!(kind(&listing.clone().with_kinds_of(&looked), "run"), EntryKind::Script);
    }
}
