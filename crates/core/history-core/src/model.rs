//! What a repository has, whatever keeps it.

use std::collections::HashMap;
use std::sync::Arc;

/// What names a commit. Only who keeps the repository knows how it is made.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommitId(pub Arc<str>);

impl CommitId {
    pub fn new(text: &str) -> Self {
        Self(text.into())
    }

    /// Its beginning, to show it.
    pub fn short(&self) -> &str {
        self.0.get(..8).unwrap_or(&self.0)
    }
}

/// Who did something, and when.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    /// The local date, as it is shown.
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub author: Signature,
    pub committer: Signature,
    pub subject: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReferenceKind {
    Head,
    Branch,
    Remote,
    Tag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The whole name, which is how it is asked for.
    pub name: String,
    /// The name that is shown.
    pub label: String,
    pub kind: ReferenceKind,
    pub target: CommitId,
    /// The whole name of its remote branch, if it has one.
    pub upstream: Option<String>,
    /// Whether it is the branch that is checked out.
    pub is_current: bool,
}

/// A commit in a graph: short, so that comparing two is cheap.
pub type NodeKey = u32;

#[derive(Debug, Clone)]
pub struct Entry {
    pub key: NodeKey,
    pub commit: Commit,
    pub parents: Vec<NodeKey>,
}

/// The commits loaded, each before its parents. A parent may not be loaded
/// yet, or never be there (a shallow clone).
#[derive(Debug, Clone, Default)]
pub struct Graph {
    entries: Vec<Entry>,
    keys: HashMap<CommitId, NodeKey>,
    /// Where each key is among the entries, once loaded.
    places: Vec<Option<u32>>,
    has_more: bool,
}

impl Graph {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn has_more(&self) -> bool {
        self.has_more
    }

    /// Where the commit of `key` is among the entries, if it is loaded.
    pub fn place(&self, key: NodeKey) -> Option<usize> {
        self.places[key as usize].map(|place| place as usize)
    }

    pub fn key_of(&self, id: &CommitId) -> Option<NodeKey> {
        self.keys.get(id).copied()
    }

    fn key(&mut self, id: &CommitId) -> NodeKey {
        if let Some(key) = self.keys.get(id) {
            return *key;
        }
        let key = self.places.len() as NodeKey;
        self.places.push(None);
        self.keys.insert(id.clone(), key);
        key
    }

    /// Adds what was read next; a commit that is already there is left out.
    pub fn extend(&mut self, commits: Vec<Commit>, has_more: bool) {
        for commit in commits {
            let key = self.key(&commit.id);
            if self.places[key as usize].is_some() {
                continue;
            }
            self.places[key as usize] = Some(self.entries.len() as u32);
            let parents = commit.parents.iter().map(|parent| self.key(parent)).collect();
            self.entries.push(Entry { key, commit, parents });
        }
        self.has_more = has_more;
    }
}
