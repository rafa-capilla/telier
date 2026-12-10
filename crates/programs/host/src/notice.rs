//! Something the window tells the user, over what it shows, for a while or
//! until they do something else.

use std::time::{Duration, Instant};

/// How long it is shown.
const SHOWN: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    until: Instant,
}

impl Notice {
    pub fn new(text: &str, now: Instant) -> Self {
        Self { text: text.to_string(), until: now + SHOWN }
    }

    pub fn until(&self) -> Instant {
        self.until
    }

    pub fn is_over(&self, now: Instant) -> bool {
        now >= self.until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends() {
        let now = Instant::now();
        let notice = Notice::new("taken", now);
        assert!(!notice.is_over(now) && notice.is_over(notice.until()));
    }
}
