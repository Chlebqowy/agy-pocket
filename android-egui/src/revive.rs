//! When to ask Termux to start the phone bridge again after Android killed it.
//!
//! Only a bridge that has answered before is revived (so an unset-up Termux isn't poked over and
//! over), after a short wait (a requested restart comes back by itself), a few times at most.

use std::time::{Duration, Instant};

const FIRST_AFTER: Duration = Duration::from_secs(5);
const RETRY_AFTER: Duration = Duration::from_secs(30);
const MAX_TRIES: u8 = 3;

#[derive(Debug, Default)]
pub(crate) struct Revive {
    seen: bool,
    /// When the current outage began, or the last start command was due.
    since: Option<Instant>,
    tries: u8,
}

impl Revive {
    pub(crate) fn connected(&mut self) {
        *self = Self { seen: true, ..Self::default() };
    }

    /// Call on every failed attempt. True: send the start command now.
    pub(crate) fn due(&mut self, now: Instant) -> bool {
        if !self.seen || self.tries >= MAX_TRIES {
            return false;
        }
        let since = *self.since.get_or_insert(now);
        let wait = if self.tries == 0 { FIRST_AFTER } else { RETRY_AFTER };
        if now.duration_since(since) < wait {
            return false;
        }
        self.since = Some(now);
        self.tries += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_pokes_a_bridge_that_has_not_answered() {
        let (mut r, t) = (Revive::default(), Instant::now());
        assert!(!r.due(t));
        assert!(!r.due(t + RETRY_AFTER));
    }

    #[test]
    fn waits_then_gives_up_until_it_reconnects() {
        let (mut r, t) = (Revive::default(), Instant::now());
        r.connected();
        assert!(!r.due(t));
        assert!(r.due(t + FIRST_AFTER));
        assert!(!r.due(t + FIRST_AFTER * 2));
        assert!(r.due(t + FIRST_AFTER + RETRY_AFTER));
        assert!(r.due(t + FIRST_AFTER + RETRY_AFTER * 2));
        assert!(!r.due(t + RETRY_AFTER * 10));
        r.connected();
        assert!(!r.due(t));
        assert!(r.due(t + FIRST_AFTER));
    }
}
