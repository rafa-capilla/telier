//! A clock for the panel, which otherwise only wakes on input and output:
//! fast while a selection is dragged past the edge (to scroll), slow while
//! the cursor blinks or a program that said how it comes back has ended
//! and is not forgotten yet, and asleep otherwise.

use panel_toolkit::Waker;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use terminal_core::session::{Timer, BLINK};

/// While dragging past the edge: a row every this long.
pub const AUTOSCROLL: Duration = Duration::from_millis(15);

/// While a program that ended is not forgotten yet: a look every this long.
pub const ENDED: Duration = Duration::from_secs(1);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct State {
    autoscroll: bool,
    blink: bool,
    ended: bool,
    /// The session is gone: the thread ends.
    stopped: bool,
}

pub struct Ticker {
    shared: Arc<(Mutex<State>, Condvar)>,
}

impl Ticker {
    pub fn start(waker: Waker) -> Ticker {
        let shared: Arc<(Mutex<State>, Condvar)> = Arc::default();
        let theirs = shared.clone();
        std::thread::spawn(move || {
            let (lock, condition) = &*theirs;
            let mut state = lock.lock().unwrap();
            while !state.stopped {
                let every = match *state {
                    State { autoscroll: true, .. } => AUTOSCROLL,
                    State { blink: true, .. } => BLINK,
                    State { ended: true, .. } => ENDED,
                    _ => {
                        state = condition.wait(state).unwrap();
                        continue;
                    }
                };
                let (woken_state, timeout) = condition.wait_timeout(state, every).unwrap();
                state = woken_state;
                if timeout.timed_out() {
                    waker.wake();
                }
            }
        });
        Ticker { shared }
    }

    /// Whether a program that said how it comes back has ended, and is
    /// not forgotten yet.
    pub fn ended(&self, on: bool) {
        self.set(|state| state.ended = on);
    }

    fn set(&self, change: impl FnOnce(&mut State)) {
        let (lock, condition) = &*self.shared;
        let mut state = lock.lock().unwrap();
        let before = *state;
        change(&mut state);
        if *state != before {
            condition.notify_one();
        }
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.set(|state| state.stopped = true);
    }
}

impl Timer for Ticker {
    fn autoscroll(&self, on: bool) {
        self.set(|state| state.autoscroll = on);
    }

    fn blink(&self, on: bool) {
        self.set(|state| state.blink = on);
    }
}
