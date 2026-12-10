//! The history that is shown: what has been read, what is shown of it, what
//! is selected, and when to read again.

use crate::lanes::{Lanes, PlacedRow, Placing, Span};
use crate::model::{Commit, CommitId, Graph, Reference, ReferenceKind};
use crate::ports::{Answer, Clock, Query, Request, State, Worker};
use crate::visible::{View, VisibleGraph, VisibleRow};
use std::time::Duration;

#[cfg(test)]
pub(crate) mod tests;

/// How often it is looked whether the repository changed, or ten times what
/// looking takes, if that is longer.
const POLL: Duration = Duration::from_secs(1);
const FIRST_PAGE: usize = 500;
const BIGGEST_PAGE: usize = 20_000;
/// How many rows are read before they are needed.
const AHEAD: usize = 200;
/// The lanes from here on are not painted, nor kept: a big repository has
/// hundreds at a time.
pub const LANES_KEPT: u16 = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selected {
    /// What has no commit yet.
    Changes,
    Commit(CommitId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row<'a> {
    Changes(usize),
    Commit { commit: &'a Commit, visible: &'a VisibleRow },
}

pub struct Session {
    worker: Box<dyn Worker>,
    lanes: Box<dyn Lanes>,
    clock: Box<dyn Clock>,
    state: State,
    graph: Graph,
    query: Query,
    view: View,
    visible: VisibleGraph,
    placing: Box<dyn Placing>,
    placed: Vec<PlacedRow>,
    selected: Option<Selected>,
    /// The last history asked for; answers of others are old.
    number: u64,
    /// The one `graph` is of.
    shown_number: u64,
    is_waiting: bool,
    polled_at: Duration,
    /// `None` while the answer is on its way.
    next_poll: Option<Duration>,
    state_error: Option<String>,
    page_error: Option<String>,
}

impl Session {
    pub fn new(worker: Box<dyn Worker>, lanes: Box<dyn Lanes>, clock: Box<dyn Clock>) -> Self {
        let mut session = Self {
            placing: lanes.begin(),
            polled_at: clock.now(),
            worker,
            lanes,
            clock,
            state: State::default(),
            graph: Graph::default(),
            query: Query::All,
            view: View::default(),
            visible: VisibleGraph::default(),
            placed: Vec::new(),
            selected: None,
            number: 0,
            shown_number: 0,
            is_waiting: false,
            next_poll: None,
            state_error: None,
            page_error: None,
        };
        session.worker.ask(Request::State);
        session.load();
        session
    }

    pub fn references(&self) -> &[Reference] {
        &self.state.references
    }

    pub fn query(&self) -> &Query {
        &self.query
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    /// What went wrong the last time, until it goes well.
    pub fn error(&self) -> Option<&str> {
        self.page_error.as_deref().or(self.state_error.as_deref())
    }

    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// When [`Session::tick`] has something to do.
    pub fn next_due(&self) -> Option<Duration> {
        self.next_poll
    }

    /// Looks whether the repository changed, if it is time.
    pub fn tick(&mut self) {
        if self.next_poll.is_some_and(|due| due <= self.clock.now()) {
            self.poll();
        }
    }

    /// Looks now, unless it is already looking.
    pub fn poll(&mut self) {
        if self.next_poll.take().is_some() {
            self.polled_at = self.clock.now();
            self.worker.ask(Request::State);
        }
    }

    /// Reads the history again, as much as there is of it.
    pub fn load(&mut self) {
        self.number += 1;
        self.is_waiting = true;
        let count = self.graph.entries().len().max(FIRST_PAGE);
        self.worker.ask(Request::Load { number: self.number, query: self.query.clone(), count });
    }

    /// Returns whether there is something else to show.
    pub fn handle(&mut self, answer: Answer) -> bool {
        match answer {
            Answer::State(state) => self.handle_state(state),
            Answer::Page { number, page } => {
                if number != self.number {
                    return false;
                }
                self.is_waiting = false;
                match page {
                    Ok(page) => {
                        self.page_error = None;
                        let is_next = self.shown_number == number;
                        if !is_next {
                            self.graph = Graph::default();
                            self.shown_number = number;
                        }
                        self.graph.extend(page.commits, page.has_more);
                        self.refresh(is_next);
                    }
                    Err(error) => self.page_error = Some(error),
                }
                true
            }
        }
    }

    fn handle_state(&mut self, state: Result<State, String>) -> bool {
        let now = self.clock.now();
        self.next_poll = Some(now + POLL.max(now.saturating_sub(self.polled_at) * 10));
        let (state, error) = match state {
            Ok(state) => (state, None),
            Err(error) => (self.state.clone(), Some(error)),
        };
        if state == self.state && error == self.state_error {
            return false;
        }
        // Also after an error: what failed may go well now.
        let is_other = state.references != self.state.references || (error.is_none() && self.error().is_some());
        self.state = state;
        self.state_error = error;
        if let Query::Reference(name) = &self.query {
            if !self.state.references.iter().any(|reference| reference.name == *name) {
                self.query = Query::All;
            }
        }
        if is_other {
            if self.view.main_line.is_some() {
                self.view.main_line = self.tip();
            }
            self.load();
        }
        self.keep_selection();
        true
    }

    /// The commit the main line starts at.
    fn tip(&self) -> Option<CommitId> {
        let name = match &self.query {
            Query::All => self.state.references.iter().find(|reference| reference.kind == ReferenceKind::Head),
            Query::Reference(name) => self.state.references.iter().find(|reference| reference.name == *name),
        };
        name.map(|reference| reference.target.clone())
    }

    /// Shows another history.
    pub fn choose(&mut self, query: Query) {
        if query != self.query {
            self.query = query;
            if self.view.main_line.is_some() {
                self.view.main_line = self.tip();
            }
            // The one there was says nothing of how much to read.
            self.graph = Graph::default();
            self.refresh(false);
            self.load();
        }
    }

    pub fn set_filter(&mut self, filter: String) {
        self.change_view(|view| view.filter = filter);
    }

    pub fn toggle_fold(&mut self, merge: CommitId) {
        self.change_view(|view| {
            if !view.folded.remove(&merge) {
                view.folded.insert(merge);
            }
        });
    }

    /// Only the main line, or everything again.
    pub fn toggle_main_line(&mut self) {
        let tip = self.tip().filter(|_| self.view.main_line.is_none());
        self.change_view(|view| view.main_line = tip);
    }

    fn change_view(&mut self, change: impl FnOnce(&mut View)) {
        let before = self.view.clone();
        change(&mut self.view);
        if self.view != before {
            self.refresh(false);
        }
    }

    /// Follows what changed in the graph or in the view.
    fn refresh(&mut self, only_grew: bool) {
        if !only_grew {
            self.visible = VisibleGraph::default();
        }
        if !self.visible.update(&self.graph, &self.view, only_grew) || !only_grew {
            self.placing = self.lanes.begin();
            self.placed.clear();
        }
        self.keep_selection();
    }

    /// Something is selected, if there is anything.
    fn keep_selection(&mut self) {
        if self.selected.as_ref().is_some_and(|selected| self.index_of(selected).is_some()) {
            return;
        }
        // While it is read, what was selected may be still to come.
        if !self.visible.rows.is_empty() || (self.row_count() > 0 && !self.is_waiting) {
            let first = self.row(usize::from(self.row_count() > 1 && self.state.changes > 0));
            self.selected = first.map(|row| selected_by(&row));
        }
    }

    pub fn row_count(&self) -> usize {
        self.changes_rows() + self.visible.rows.len()
    }

    fn changes_rows(&self) -> usize {
        usize::from(self.state.changes > 0)
    }

    pub fn row(&self, index: usize) -> Option<Row<'_>> {
        let Some(visible_index) = index.checked_sub(self.changes_rows()) else {
            return Some(Row::Changes(self.state.changes));
        };
        let visible = self.visible.rows.get(visible_index)?;
        Some(Row::Commit { commit: &self.graph.entries()[visible.place].commit, visible })
    }

    /// Where a row goes, once there was need of it ([`Session::need`]).
    pub fn placed(&self, index: usize) -> Option<&PlacedRow> {
        self.placed.get(index.checked_sub(self.changes_rows())?)
    }

    /// The rows up to `end` are going to be seen.
    pub fn need(&mut self, end: usize) {
        let end = end.min(self.visible.rows.len());
        let before = self.placed.len();
        self.placing.extend(&self.visible, &mut self.placed, end);
        for row in self.placed.iter_mut().skip(before) {
            row.segments.retain(|segment| match segment.span {
                Span::Through(from, to) => from.min(to) < LANES_KEPT,
                Span::ToNode(lane) | Span::FromNode(lane) => lane.min(row.lane) < LANES_KEPT,
            });
            row.segments.shrink_to_fit();
        }
        let is_current = self.shown_number == self.number && !self.is_waiting;
        if is_current && self.page_error.is_none() && self.graph.has_more() && end + AHEAD > self.visible.rows.len() {
            self.is_waiting = true;
            let count = self.graph.entries().len().clamp(FIRST_PAGE, BIGGEST_PAGE);
            self.worker.ask(Request::More { number: self.number, count });
        }
    }

    pub fn selected(&self) -> Option<&Selected> {
        self.selected.as_ref()
    }

    /// The commit selected, if it is one.
    pub fn selected_commit(&self) -> Option<&Commit> {
        let Some(Selected::Commit(id)) = &self.selected else { return None };
        let place = self.graph.place(self.graph.key_of(id)?)?;
        Some(&self.graph.entries()[place].commit)
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.index_of(self.selected.as_ref()?)
    }

    pub fn index_of(&self, selected: &Selected) -> Option<usize> {
        match selected {
            Selected::Changes => (self.state.changes > 0).then_some(0),
            Selected::Commit(id) => {
                let place = self.graph.place(self.graph.key_of(id)?)?;
                let index = self.visible.rows.binary_search_by_key(&place, |row| row.place).ok()?;
                Some(index + self.changes_rows())
            }
        }
    }

    pub fn select_index(&mut self, index: usize) {
        if let Some(selected) = self.row(index).map(|row| selected_by(&row)) {
            self.selected = Some(selected);
        }
    }
}

pub fn selected_by(row: &Row) -> Selected {
    match row {
        Row::Changes(_) => Selected::Changes,
        Row::Commit { commit, .. } => Selected::Commit(commit.id.clone()),
    }
}
