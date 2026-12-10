//! The session, with a worker and a clock that do what the test says.

use super::*;
use crate::lanes::basic::Basic;
use crate::lanes::contract::commit;
use crate::ports::Page;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Default)]
pub(crate) struct Bench {
    pub asked: Rc<RefCell<Vec<Request>>>,
    pub now: Rc<Cell<Duration>>,
}

impl Worker for Bench {
    fn ask(&mut self, request: Request) {
        self.asked.borrow_mut().push(request);
    }
}

impl Clock for Bench {
    fn now(&self) -> Duration {
        self.now.get()
    }
}

impl Bench {
    pub fn session(&self) -> Session {
        Session::new(Box::new(self.clone()), Box::new(Basic), Box::new(self.clone()))
    }

    fn take(&self) -> Vec<Request> {
        self.asked.take()
    }
}

/// Numbered commits, each the parent of the one before.
pub(crate) fn page(numbers: std::ops::Range<usize>, has_more: bool) -> Page {
    let commits =
        numbers.map(|number| commit(&format!("c{number}"), &[&format!("c{}", number + 1)])).collect::<Vec<_>>();
    Page { commits, has_more }
}

pub(crate) fn answer(number: u64, page: Page) -> Answer {
    Answer::Page { number, page: Ok(page) }
}

pub(crate) fn state(target: &str, changes: usize) -> State {
    let reference = |name: &str, kind| Reference {
        name: name.into(),
        label: name.trim_start_matches("refs/heads/").into(),
        kind,
        target: CommitId::new(target),
        upstream: None,
        is_current: kind == ReferenceKind::Branch,
    };
    let references = vec![reference("HEAD", ReferenceKind::Head), reference("refs/heads/main", ReferenceKind::Branch)];
    State { references, changes }
}

fn selected(session: &Session) -> &str {
    session.selected_commit().map_or("", |commit| &commit.id.0)
}

#[test]
fn it_starts_reading() {
    let bench = Bench::default();
    let _session = bench.session();
    assert_eq!(bench.take(), [Request::State, Request::Load { number: 1, query: Query::All, count: 500 }]);
}

#[test]
fn reading_again_keeps_the_selection() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(Answer::State(Ok(state("c1", 0))));
    session.handle(answer(2, page(1..10, false)));
    session.select_index(4);
    assert_eq!(selected(&session), "c5");
    session.handle(Answer::State(Ok(state("c0", 0))));
    // Meanwhile, what there was is still shown.
    assert_eq!(session.row_count(), 9);
    session.handle(answer(3, page(0..10, false)));
    assert_eq!((selected(&session), session.selected_index()), ("c5", Some(5)));
}

#[test]
fn old_answers_are_left_out() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.load();
    assert!(!session.handle(answer(1, page(0..10, false))));
    assert_eq!(session.row_count(), 0);
    assert!(session.handle(answer(2, page(0..3, false))));
    assert_eq!(session.row_count(), 3);
}

#[test]
fn an_error_is_shown_and_it_goes_on() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(answer(1, page(0..3, false)));
    session.load();
    session.handle(Answer::Page { number: 2, page: Err("broken".into()) });
    assert_eq!((session.error(), session.row_count()), (Some("broken"), 3));
    // The repository changes: it is read again.
    session.handle(Answer::State(Ok(state("c0", 0))));
    session.handle(answer(3, page(0..4, false)));
    assert_eq!((session.error(), session.row_count()), (None, 4));
}

#[test]
fn more_is_read_before_it_is_needed() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(answer(1, page(0..500, true)));
    bench.take();
    session.need(20);
    assert_eq!(bench.take(), []);
    session.need(400);
    session.need(420);
    assert_eq!(bench.take(), [Request::More { number: 1, count: 500 }]);
    session.handle(answer(1, page(500..1000, true)));
    session.need(900);
    assert_eq!(bench.take(), [Request::More { number: 1, count: 1000 }]);
    assert!(session.placed(899).is_some() && session.placed(900).is_none());
}

#[test]
fn looking_slows_down_with_what_it_takes() {
    let bench = Bench::default();
    let mut session = bench.session();
    bench.now.set(Duration::from_millis(500));
    session.handle(Answer::State(Ok(State::default())));
    assert_eq!(session.next_due(), Some(Duration::from_millis(5500)));
    bench.take();
    session.tick();
    assert_eq!(bench.take(), []);
    bench.now.set(Duration::from_secs(6));
    session.tick();
    session.tick();
    assert_eq!((bench.take(), session.next_due()), (vec![Request::State], None));
}

#[test]
fn what_has_no_commit_goes_first() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(Answer::State(Ok(state("c0", 2))));
    session.handle(answer(2, page(0..3, false)));
    assert_eq!((session.row(0), session.row_count()), (Some(Row::Changes(2)), 4));
    session.select_index(0);
    assert_eq!(session.selected(), Some(&Selected::Changes));
    // Committed: the first commit is selected.
    session.handle(Answer::State(Ok(state("c0", 0))));
    assert_eq!(selected(&session), "c0");
}

#[test]
fn another_branch_and_one_that_is_gone() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(Answer::State(Ok(state("c0", 0))));
    session.handle(answer(2, page(0..3, false)));
    session.choose(Query::Reference("refs/heads/main".into()));
    assert_eq!(session.row_count(), 0);
    session.handle(answer(3, page(0..2, false)));
    assert_eq!(session.row_count(), 2);
    session.handle(Answer::State(Ok(State::default())));
    assert_eq!(session.query(), &Query::All);
}

#[test]
fn the_filter_and_the_main_line() {
    let bench = Bench::default();
    let mut session = bench.session();
    session.handle(Answer::State(Ok(state("a", 0))));
    let commits = vec![commit("m", &["a", "s"]), commit("s", &["b"]), commit("a", &["b"]), commit("b", &[])];
    session.handle(answer(2, Page { commits, has_more: false }));
    session.toggle_main_line();
    assert_eq!(session.row_count(), 2);
    session.toggle_main_line();
    session.set_filter("subject s".into());
    assert_eq!((session.row_count(), selected(&session)), (1, "s"));
    session.set_filter(String::new());
    session.toggle_fold(CommitId::new("m"));
    assert_eq!((session.row_count(), selected(&session)), (3, "m"));
}
