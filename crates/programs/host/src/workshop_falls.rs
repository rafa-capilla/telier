//! When the workshop, with nothing else open, falls: it is opened again,
//! unless it keeps falling.

use std::time::{Duration, Instant};

/// How many falls in how long are too many.
const TOO_MANY: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

/// When it fell lately.
#[derive(Default)]
pub struct WorkshopFalls {
    falls: Vec<Instant>,
}

impl WorkshopFalls {
    /// It fell at `now`. Returns whether to open it again.
    pub fn fell(&mut self, now: Instant) -> bool {
        self.falls.retain(|&fall| now.duration_since(fall) < WITHIN);
        self.falls.push(now);
        self.falls.len() < TOO_MANY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_opened_again_until_it_keeps_falling() {
        let mut falls = WorkshopFalls::default();
        let start = Instant::now();
        assert!(falls.fell(start));
        assert!(falls.fell(start + Duration::from_secs(1)));
        assert!(!falls.fell(start + Duration::from_secs(59)));
    }

    #[test]
    fn falls_of_long_ago_do_not_count() {
        let mut falls = WorkshopFalls::default();
        let start = Instant::now();
        for minutes in 0..5 {
            assert!(falls.fell(start + WITHIN * minutes));
        }
        // Two within a minute of the last one, with it, are three.
        assert!(falls.fell(start + WITHIN * 4 + Duration::from_secs(1)));
        assert!(!falls.fell(start + WITHIN * 4 + Duration::from_secs(2)));
    }
}
