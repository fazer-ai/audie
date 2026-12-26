use std::time::Duration;

/// How a download that fails is tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Failures in a row, with no new byte between them, that end the download.
    pub give_up_after: u32,
    /// The wait after the first failure. Each one after it waits twice as long.
    pub first_wait: Duration,
    /// No wait is longer. A server that asks for more ends the download.
    pub longest_wait: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            give_up_after: 5,
            first_wait: Duration::from_secs(1),
            longest_wait: Duration::from_secs(30),
        }
    }
}

/// Counts the failures of one file.
///
/// Bytes that arrive clear the count, so a bad network finishes a large file in many pieces. Only a
/// new furthest point counts as arriving: a server that always starts over would otherwise be tried
/// for ever.
#[derive(Debug)]
pub(crate) struct Attempts {
    policy: RetryPolicy,
    failures: u32,
    furthest: u64,
}

impl Attempts {
    pub fn new(policy: RetryPolicy, in_place: u64) -> Self {
        Self {
            policy,
            failures: 0,
            furthest: in_place,
        }
    }

    /// The wait before the next try, or `None` to give up. `asked` is what the server asked for.
    pub fn failed(&mut self, in_place: u64, asked: Option<Duration>) -> Option<Duration> {
        if in_place > self.furthest {
            self.furthest = in_place;
            self.failures = 0;
        }
        self.failures += 1;
        if self.failures >= self.policy.give_up_after {
            return None;
        }
        let doubled = 2u32.saturating_pow(self.failures - 1);
        let wait = self
            .policy
            .first_wait
            .saturating_mul(doubled)
            .min(self.policy.longest_wait);
        let wait = asked.map_or(wait, |asked| asked.max(wait));
        (wait <= self.policy.longest_wait).then_some(wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn attempts() -> Attempts {
        let policy = RetryPolicy {
            give_up_after: 5,
            first_wait: SECOND,
            longest_wait: 5 * SECOND,
        };
        Attempts::new(policy, 100)
    }

    #[test]
    fn waits_double_up_to_the_longest_and_then_end() {
        let mut attempts = attempts();
        let waits: Vec<_> = (0..5).map(|_| attempts.failed(100, None)).collect();
        assert_eq!(
            waits,
            [
                Some(SECOND),
                Some(2 * SECOND),
                Some(4 * SECOND),
                Some(5 * SECOND),
                None
            ]
        );
    }

    #[test]
    fn new_bytes_clear_the_count_and_bytes_seen_before_do_not() {
        let mut attempts = attempts();
        attempts.failed(100, None);
        attempts.failed(100, None);
        assert_eq!(attempts.failed(101, None), Some(SECOND));
        assert_eq!(attempts.failed(50, None), Some(2 * SECOND));
        assert_eq!(attempts.failed(101, None), Some(4 * SECOND));
    }

    #[test]
    fn the_server_may_ask_for_a_longer_wait_within_reason() {
        assert_eq!(attempts().failed(100, Some(3 * SECOND)), Some(3 * SECOND));
        assert_eq!(attempts().failed(100, Some(Duration::ZERO)), Some(SECOND));
        assert_eq!(attempts().failed(100, Some(60 * SECOND)), None);
    }
}
