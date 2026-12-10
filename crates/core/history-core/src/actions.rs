//! What can be done, with its title, its keys and when it is available. The
//! menu, the pointer and the keys all come here.

use crate::model::CommitId;
use crate::ports::Query;
use crate::session::{Selected, Session};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    CopyId,
    CopySubject,
    Fold,
    MainLine,
    AllBranches,
    Search,
    ClearFilter,
    Reload,
}

/// What an action needs from who runs the panel, or from the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Opens the changes of a commit, or those with none.
    Show(Option<CommitId>),
    Copy(String),
    /// Writes in the box of the filter.
    Search,
    ClearFilter,
}

pub struct Entry {
    pub action: Action,
    pub title: fn(&Session) -> &'static str,
    /// The names of the keys or the text they write.
    pub keys: &'static [&'static str],
    pub is_available: fn(&Session) -> bool,
    run: fn(&mut Session) -> Option<Effect>,
}

pub const ACTIONS: &[Entry] = &[
    Entry {
        action: Action::Show,
        title: |_| "Show changes",
        keys: &["Enter"],
        is_available: |session| session.selected_index().is_some(),
        run: |session| {
            session.selected().map(|selected| match selected {
                Selected::Changes => Effect::Show(None),
                Selected::Commit(id) => Effect::Show(Some(id.clone())),
            })
        },
    },
    Entry {
        action: Action::CopyId,
        title: |_| "Copy identifier",
        keys: &["y"],
        is_available: |session| session.selected_commit().is_some(),
        run: |session| session.selected_commit().map(|commit| Effect::Copy(commit.id.0.to_string())),
    },
    Entry {
        action: Action::CopySubject,
        title: |_| "Copy subject",
        keys: &["Y"],
        is_available: |session| session.selected_commit().is_some(),
        run: |session| session.selected_commit().map(|commit| Effect::Copy(commit.subject.clone())),
    },
    Entry {
        action: Action::Fold,
        title: |session| if is_folded(session) { "Unfold the merge" } else { "Fold the merge" },
        keys: &[" "],
        is_available: |session| session.selected_commit().is_some_and(|commit| commit.parents.len() > 1),
        run: |session| {
            let merge = session.selected_commit()?.id.clone();
            session.toggle_fold(merge);
            None
        },
    },
    Entry {
        action: Action::MainLine,
        title: |session| if session.view().main_line.is_some() { "Show every line" } else { "Only the main line" },
        keys: &["m"],
        is_available: |session| session.view().main_line.is_some() || !session.references().is_empty(),
        run: |session| {
            session.toggle_main_line();
            None
        },
    },
    Entry {
        action: Action::AllBranches,
        title: |_| "Show all branches",
        keys: &["a"],
        is_available: |session| *session.query() != Query::All,
        run: |session| {
            session.choose(Query::All);
            None
        },
    },
    Entry {
        action: Action::Search,
        title: |_| "Filter…",
        keys: &["/"],
        is_available: |_| true,
        run: |_| Some(Effect::Search),
    },
    Entry {
        action: Action::ClearFilter,
        title: |_| "Clear the filter",
        keys: &["Escape"],
        is_available: |session| !session.view().filter.is_empty(),
        run: |session| {
            session.set_filter(String::new());
            Some(Effect::ClearFilter)
        },
    },
    Entry {
        action: Action::Reload,
        title: |_| "Read again",
        keys: &["r"],
        is_available: |_| true,
        run: |session| {
            session.poll();
            session.load();
            None
        },
    },
];

fn is_folded(session: &Session) -> bool {
    session.selected_commit().is_some_and(|commit| session.view().folded.contains(&commit.id))
}

/// The action of a key, available or not.
pub fn of_key(key: &str) -> Option<Action> {
    ACTIONS.iter().find(|entry| entry.keys.contains(&key)).map(|entry| entry.action)
}

pub fn available(session: &Session) -> Vec<&'static Entry> {
    ACTIONS.iter().filter(|entry| (entry.is_available)(session)).collect()
}

/// Does nothing if it is not available.
pub fn run(action: Action, session: &mut Session) -> Option<Effect> {
    let entry = ACTIONS.iter().find(|entry| entry.action == action)?;
    if !(entry.is_available)(session) {
        return None;
    }
    (entry.run)(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::Answer;
    use crate::session::tests::{answer, page, state, Bench};

    #[test]
    fn each_action_is_once_and_so_is_each_key() {
        let mut keys: Vec<&str> = ACTIONS.iter().flat_map(|entry| entry.keys).copied().collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
        for entry in ACTIONS {
            assert_eq!(ACTIONS.iter().filter(|other| other.action == entry.action).count(), 1);
        }
    }

    #[test]
    fn showing_and_copying() {
        let mut session = Bench::default().session();
        assert_eq!(run(Action::Show, &mut session), None);
        session.handle(Answer::State(Ok(state("c0", 1))));
        session.handle(answer(2, page(0..3, false)));
        session.select_index(0);
        assert_eq!(run(Action::Show, &mut session), Some(Effect::Show(None)));
        assert_eq!(run(Action::CopyId, &mut session), None);
        session.select_index(1);
        assert_eq!(run(Action::Show, &mut session), Some(Effect::Show(Some(CommitId::new("c0")))));
        assert_eq!(run(Action::CopyId, &mut session), Some(Effect::Copy("c0".into())));
        assert_eq!(run(Action::CopySubject, &mut session), Some(Effect::Copy("subject c0".into())));
        // Not a merge.
        run(Action::Fold, &mut session);
        assert!(session.view().folded.is_empty());
    }

    #[test]
    fn branches_the_main_line_and_the_filter() {
        let mut session = Bench::default().session();
        session.handle(Answer::State(Ok(state("c0", 0))));
        session.choose(Query::Reference("refs/heads/main".into()));
        run(Action::AllBranches, &mut session);
        assert_eq!(session.query(), &Query::All);
        run(Action::MainLine, &mut session);
        assert!(session.view().main_line.is_some());
        assert_eq!(run(Action::Search, &mut session), Some(Effect::Search));
        session.set_filter("x".into());
        assert_eq!(run(Action::ClearFilter, &mut session), Some(Effect::ClearFilter));
        assert!(session.view().filter.is_empty());
        run(Action::Reload, &mut session);
        assert!(session.is_waiting());
    }
}
