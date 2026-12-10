//! The time, and an alarm that rings when it is due.

use files_core::ports::Clock;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClock {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

pub struct Alarm {
    sender: Sender<Option<Instant>>,
    clock: SystemClock,
    set_to: Option<Duration>,
}

impl Alarm {
    pub fn new(clock: SystemClock, ring: impl Fn() + Send + 'static) -> Self {
        let (sender, receiver) = channel::<Option<Instant>>();
        std::thread::spawn(move || {
            let mut due: Option<Instant> = None;
            loop {
                let received = match due {
                    None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(due) => receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
                };
                match received {
                    Ok(new) => due = new,
                    Err(RecvTimeoutError::Timeout) => {
                        due = None;
                        ring();
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self { sender, clock, set_to: None }
    }

    /// Rings at `due`, and not when it was set to before. Once it rings it
    /// has to be set again, also to a moment that has passed.
    pub fn set(&mut self, due: Option<Duration>) {
        let is_pending = self.set_to.is_none_or(|set_to| set_to > self.clock.now());
        if due == self.set_to && is_pending {
            return;
        }
        self.set_to = due;
        let _ = self.sender.send(due.map(|due| self.clock.0 + due));
    }
}
