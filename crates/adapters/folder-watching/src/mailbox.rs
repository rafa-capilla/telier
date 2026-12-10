//! Where what the other threads see and read waits for the panel.

use files_core::session::Event;
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone)]
pub struct Mailbox {
    events: Arc<Mutex<Vec<Event>>>,
    /// Told when something arrives and nothing was waiting: the rest goes
    /// with it.
    ring: Arc<dyn Fn() + Send + Sync>,
}

impl Mailbox {
    pub fn new(ring: impl Fn() + Send + Sync + 'static) -> Self {
        Self { events: Arc::default(), ring: Arc::new(ring) }
    }

    pub fn put(&self, event: Event) {
        let was_empty = {
            let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
            events.push(event);
            events.len() == 1
        };
        if was_empty {
            (self.ring)();
        }
    }

    pub fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
