//! Work for the thread of CEF's interface, where its pages are.

use cef::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Work = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

wrap_task! {
    struct Once {
        work: Work,
    }

    impl Task {
        fn execute(&self) {
            let work = self.work.lock().ok().and_then(|mut work| work.take());
            if let Some(work) = work {
                work();
            }
        }
    }
}

/// Does `work` there, after what it is doing.
pub fn later(work: impl FnOnce() + Send + 'static) {
    post_task(ThreadId::UI, Some(&mut Once::new(Arc::new(Mutex::new(Some(Box::new(work)))))));
}

/// Does `work` there, after a while.
pub fn after(wait: Duration, work: impl FnOnce() + Send + 'static) {
    let mut task = Once::new(Arc::new(Mutex::new(Some(Box::new(work)))));
    post_delayed_task(ThreadId::UI, Some(&mut task), wait.as_millis() as i64);
}
