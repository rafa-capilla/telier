//! What the history needs from outside.

use crate::model::{Commit, Reference};
use std::time::Duration;

/// Which history is read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Query {
    /// That of every branch and tag.
    #[default]
    All,
    /// That of a reference, by its whole name.
    Reference(String),
}

/// What a repository has that can change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub references: Vec<Reference>,
    /// How many files have changes without a commit.
    pub changes: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub commits: Vec<Commit>,
    pub has_more: bool,
}

/// Reads a repository. Nothing of it changes a repository.
pub trait Source: Send {
    fn state(&self) -> Result<State, String>;
    /// The commits of `query`, each before its parents.
    fn history(&self, query: &Query) -> Result<Box<dyn History>, String>;
}

/// A history that is being read. Dropping it stops reading.
pub trait History: Send {
    fn next(&mut self, count: usize) -> Result<Page, String>;
}

/// Asks a [`Source`] for things without waiting for it. The answers are
/// given to the session later, with the number of their request.
pub trait Worker {
    fn ask(&mut self, request: Request);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    State,
    /// Starts reading a history, leaving the one that was being read.
    Load {
        number: u64,
        query: Query,
        count: usize,
    },
    /// What comes next in the history being read.
    More {
        number: u64,
        count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    State(Result<State, String>),
    Page { number: u64, page: Result<Page, String> },
}

pub trait Clock {
    fn now(&self) -> Duration;
}
