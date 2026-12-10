//! The threads that read the repository: one for what changes in it and one
//! for its history, so that neither waits for the other.

use history_core::ports::{Answer, History, Request, Source, Worker};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

/// A source that several threads use and whose reading can be stopped.
pub trait Reader: Source + Sync {
    /// Stops the history being read, if there is one.
    fn stop_history(&self);
}

/// Where the answers wait for the panel.
#[derive(Clone)]
pub struct Mailbox {
    answers: Arc<Mutex<Vec<Answer>>>,
    ring: Arc<dyn Fn() + Send + Sync>,
}

impl Mailbox {
    pub fn new(ring: impl Fn() + Send + Sync + 'static) -> Self {
        Self { answers: Arc::default(), ring: Arc::new(ring) }
    }

    fn put(&self, answer: Answer) {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).push(answer);
        (self.ring)();
    }

    pub fn take(&self) -> Vec<Answer> {
        std::mem::take(&mut *self.answers.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub struct ThreadWorker {
    source: Arc<dyn Reader>,
    state: Sender<()>,
    history: Sender<Request>,
    /// The last history asked for: the rest are not read.
    latest: Arc<AtomicU64>,
}

impl ThreadWorker {
    pub fn new(source: Box<dyn Reader>, mailbox: Mailbox) -> Self {
        let source: Arc<dyn Reader> = source.into();
        let latest = Arc::new(AtomicU64::new(0));
        let (state, state_requests) = channel::<()>();
        let (history, history_requests) = channel();
        let (state_source, state_mailbox) = (source.clone(), mailbox.clone());
        std::thread::spawn(move || {
            while state_requests.recv().is_ok() {
                state_mailbox.put(Answer::State(state_source.state()));
            }
        });
        let (history_source, history_latest) = (source.clone(), latest.clone());
        std::thread::spawn(move || read_histories(&*history_source, &history_requests, &history_latest, &mailbox));
        Self { source, state, history, latest }
    }
}

impl Worker for ThreadWorker {
    fn ask(&mut self, request: Request) {
        if let Request::Load { number, .. } = &request {
            self.latest.store(*number, Ordering::SeqCst);
            self.source.stop_history();
        }
        // They only end with the panel.
        let _ = match request {
            Request::State => self.state.send(()).is_ok(),
            request => self.history.send(request).is_ok(),
        };
    }
}

fn read_histories(source: &dyn Reader, requests: &Receiver<Request>, latest: &AtomicU64, mailbox: &Mailbox) {
    let mut reading: Option<Box<dyn History>> = None;
    while let Ok(request) = requests.recv() {
        let (number, count, query) = match request {
            Request::State => continue,
            Request::Load { number, query, count } => (number, count, Some(query)),
            Request::More { number, count } => (number, count, None),
        };
        if number != latest.load(Ordering::SeqCst) {
            continue;
        }
        let page = match query {
            Some(query) => {
                reading = None;
                source.history(&query).and_then(|history| reading.insert(history).next(count))
            }
            None => reading.as_mut().map_or_else(|| Err("nothing is being read".into()), |history| history.next(count)),
        };
        mailbox.put(Answer::Page { number, page });
    }
}

impl Drop for ThreadWorker {
    fn drop(&mut self) {
        self.source.stop_history();
    }
}
