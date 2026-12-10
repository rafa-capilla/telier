//! What is sent to a connection without waiting for who reads it: a thread
//! writes what is queued, in order. While nobody reads, what only matters by
//! its last value takes the place of the one before, and from some size on
//! what can be refused is.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How much can wait, in bytes, before refusing more.
const LIMIT: usize = 8 * 1024 * 1024;

/// How a line is kept while it waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    /// Always, in its place.
    Always,
    /// In its place, and refused once too much waits.
    UntilFull,
    /// Only the last of this name, among those after the last line that has
    /// to keep its place.
    Latest(Cow<'static, str>),
    /// In its place; once too much waits, the last of this name, in the
    /// place of the one before.
    LatestOnceFull(Cow<'static, str>),
}

struct Line {
    text: String,
    /// Another of the same name takes its place.
    name: Option<Cow<'static, str>>,
    /// It can move after those that come after it: it keeps no place.
    can_go: bool,
}

/// The lines that wait, in order.
#[derive(Default)]
struct Queue {
    lines: VecDeque<Line>,
    bytes: usize,
    /// More than the limit waits, or did and has not gone down enough.
    is_full: bool,
}

impl Queue {
    /// Returns whether the line is kept. What comes alone always is, however
    /// long.
    fn push(&mut self, text: String, keep: Keep, limit: usize) -> bool {
        // Once something is refused, so is the rest until there is room
        // again: what arrives has no holes but one.
        self.is_full = match self.is_full {
            true => self.bytes > limit / 2,
            false => !self.lines.is_empty() && self.bytes + text.len() > limit,
        };
        match keep {
            Keep::UntilFull if self.is_full => return false,
            Keep::Latest(name) => {
                let first = self.lines.iter().rposition(|line| !line.can_go).map_or(0, |last| last + 1);
                if let Some(before) = self.named(&name, first) {
                    self.bytes -= self.lines.remove(before).map_or(0, |line| line.text.len());
                }
                self.add(Line { text, name: Some(name), can_go: true });
            }
            Keep::LatestOnceFull(name) if self.is_full => match self.named(&name, 0) {
                Some(place) => {
                    self.bytes = self.bytes + text.len() - self.lines[place].text.len();
                    self.lines[place].text = text;
                }
                None => self.add(Line { text, name: Some(name), can_go: false }),
            },
            Keep::LatestOnceFull(name) => self.add(Line { text, name: Some(name), can_go: false }),
            Keep::Always | Keep::UntilFull => {
                self.add(Line { text, name: None, can_go: false });
            }
        }
        true
    }

    fn add(&mut self, line: Line) {
        self.bytes += line.text.len();
        self.lines.push_back(line);
    }

    /// Where the last line of this name is, if it is from `first` on.
    fn named(&self, name: &str, first: usize) -> Option<usize> {
        (first..self.lines.len()).rev().find(|&index| self.lines[index].name.as_deref() == Some(name))
    }

    fn pop(&mut self) -> Option<String> {
        let line = self.lines.pop_front()?;
        self.bytes -= line.text.len();
        Some(line.text)
    }
}

#[derive(Default)]
struct State {
    queue: Queue,
    is_writing: bool,
    /// Nothing else will be queued: what there is, is written.
    is_closed: bool,
    /// Nobody will ever read.
    is_broken: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next line to write, when there is one; none, at the end.
    fn next(&self) -> Option<String> {
        let mut state = self.state();
        loop {
            state.is_writing = false;
            if let Some(line) = state.queue.pop() {
                state.is_writing = true;
                return Some(line);
            }
            self.changed.notify_all();
            if state.is_closed {
                return None;
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn break_off(&self) {
        let mut state = self.state();
        (state.queue, state.is_writing, state.is_broken) = (Queue::default(), false, true);
        self.changed.notify_all();
    }
}

/// The writing side of a connection. Dropping it writes what waits, without
/// making anyone wait for it.
pub struct Outbox(Arc<Shared>);

impl Outbox {
    pub fn new(mut writer: impl Write + Send + 'static) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let writing = shared.clone();
        std::thread::Builder::new().name("outbox".into()).spawn(move || {
            while let Some(line) = writing.next() {
                if writer.write_all(line.as_bytes()).is_err() {
                    return writing.break_off();
                }
            }
        })?;
        Ok(Self(shared))
    }

    /// Queues a line, with its end. Returns whether it will be written, as
    /// far as it is known.
    pub fn send(&self, line: String, keep: Keep) -> bool {
        let mut state = self.0.state();
        if state.is_broken {
            return false;
        }
        let was_full = state.queue.is_full;
        let kept = state.queue.push(line, keep, LIMIT);
        if state.queue.is_full && !was_full {
            eprintln!("telier: a connection is not read: what can be refused to it is");
        }
        self.0.changed.notify_all();
        kept
    }

    /// Waits until everything is written, or until `deadline`.
    pub fn flush(&self, deadline: Instant) {
        let mut state = self.0.state();
        while state.is_writing || !state.queue.lines.is_empty() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left == Duration::ZERO {
                return;
            }
            state = self.0.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        self.0.state().is_closed = true;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver, Sender};

    fn texts(queue: &mut Queue) -> Vec<String> {
        std::iter::from_fn(|| queue.pop()).collect()
    }

    fn latest(name: &'static str) -> Keep {
        Keep::Latest(name.into())
    }

    #[test]
    fn the_last_of_a_name_and_the_rest_in_their_place() {
        let mut queue = Queue::default();
        for (text, keep) in [
            ("move 1", latest("move")),
            ("focus 1", latest("focus")),
            ("move 2", latest("move")),
            ("key", Keep::UntilFull),
            ("move 3", latest("move")),
            ("focus 2", latest("focus")),
            ("move 4", latest("move")),
        ] {
            assert!(queue.push(text.into(), keep, 1000));
        }
        assert_eq!(texts(&mut queue), ["focus 1", "move 2", "key", "focus 2", "move 4"]);
        assert_eq!(queue.bytes, 0);
    }

    #[test]
    fn once_full() {
        let mut queue = Queue::default();
        let once_full = |name: &'static str| Keep::LatestOnceFull(name.into());
        assert!(queue.push("0123456789".into(), Keep::UntilFull, 20));
        assert!(queue.push("load a".into(), once_full("load"), 20));
        assert!(!queue.push("refused".into(), Keep::UntilFull, 20));
        // What is smaller, too: what is typed would arrive with holes.
        assert!(!queue.push("key".into(), Keep::UntilFull, 20));
        assert!(queue.push("load b".into(), once_full("load"), 20));
        assert!(queue.push("address".into(), once_full("address"), 20));
        assert!(queue.push("release".into(), Keep::Always, 20));
        // It stays where it was.
        assert!(queue.push("load c".into(), once_full("load"), 20));
        assert_eq!(texts(&mut queue), ["0123456789", "load c", "address", "release"]);
        assert_eq!(queue.bytes, 0);
        assert!(queue.push("key".into(), Keep::UntilFull, 20));
    }

    #[test]
    fn there_is_room_again_at_half() {
        let mut queue = Queue::default();
        (0..4).for_each(|_| assert!(queue.push("12345".into(), Keep::UntilFull, 20)));
        assert!(!queue.push("6".into(), Keep::UntilFull, 20));
        queue.pop();
        assert!(!queue.push("6".into(), Keep::UntilFull, 20));
        queue.pop();
        assert!(queue.push("6".into(), Keep::UntilFull, 20));
    }

    #[test]
    fn the_last_is_the_last_also_when_it_fills_again() {
        let mut queue = Queue::default();
        let mut number = 0;
        let mut push = |queue: &mut Queue, count: usize| {
            for _ in 0..count {
                number += 1;
                assert!(queue.push(format!("{number:05}"), Keep::LatestOnceFull("title".into()), 20));
            }
        };
        push(&mut queue, 10);
        (0..2).for_each(|_| drop(queue.pop()));
        push(&mut queue, 1);
        push(&mut queue, 10);
        let left = texts(&mut queue);
        assert_eq!(left.last().map(String::as_str), Some("00021"));
        assert!(left.is_sorted());
    }

    #[test]
    fn what_comes_alone_is_kept_however_long() {
        let mut queue = Queue::default();
        assert!(queue.push("a paste longer than the limit".into(), Keep::UntilFull, 20));
        assert!(!queue.push("key".into(), Keep::UntilFull, 20));
    }

    #[test]
    fn a_flood_of_what_only_matters_last_stays_small() {
        let mut queue = Queue::default();
        for number in 0..10_000 {
            assert!(queue.push(format!("done {number}"), latest("done"), 20));
            assert!(queue.push(format!("settings {number}"), latest("settings"), 20));
        }
        assert_eq!(texts(&mut queue), ["done 9999", "settings 9999"]);
    }

    /// Writes when it is let to.
    struct Gate(Receiver<()>, Sender<Vec<u8>>);

    impl Write for Gate {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.recv().map_err(io::Error::other)?;
            self.1.send(bytes.to_vec()).map_err(io::Error::other)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn gated() -> (Outbox, Sender<()>, Receiver<Vec<u8>>) {
        let (open, gate) = channel();
        let (written, out) = channel();
        (Outbox::new(Gate(gate, written)).unwrap(), open, out)
    }

    #[test]
    fn nobody_waits_for_who_does_not_read() {
        let (outbox, open, out) = gated();
        let lines: Vec<String> = (0..1000).map(|number| format!("{number}\n")).collect();
        assert!(lines.iter().all(|line| outbox.send(line.clone(), Keep::UntilFull)));
        let start = Instant::now();
        outbox.flush(start + Duration::from_millis(20));
        assert!(start.elapsed() >= Duration::from_millis(20));
        // Then it reads: all of it, in order.
        (0..lines.len()).for_each(|_| open.send(()).unwrap());
        outbox.flush(Instant::now() + Duration::from_secs(10));
        let written: Vec<u8> = out.try_iter().flatten().collect();
        assert_eq!(String::from_utf8(written).unwrap(), lines.concat());
    }

    #[test]
    fn what_waits_is_written_when_it_is_dropped() {
        let (outbox, open, out) = gated();
        outbox.send("last\n".into(), Keep::Always);
        drop(outbox);
        open.send(()).unwrap();
        assert_eq!(out.recv_timeout(Duration::from_secs(10)).unwrap(), b"last\n");
        // And the thread ends with it.
        assert!(out.recv_timeout(Duration::from_secs(10)).is_err());
    }

    #[test]
    fn a_connection_that_breaks_keeps_nothing() {
        let (outbox, open, _out) = gated();
        outbox.send("one\n".into(), Keep::Always);
        outbox.send("two\n".into(), Keep::Always);
        drop(open);
        outbox.flush(Instant::now() + Duration::from_secs(10));
        assert!(!outbox.send("three\n".into(), Keep::Always));
    }
}
