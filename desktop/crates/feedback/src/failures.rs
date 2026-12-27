use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use jiff::{Timestamp, Unit};
use serde::Serialize;

/// As many as the hub takes.
const MOST: usize = 20;

/// Something that went wrong, by its code alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub code: String,
    /// In UTC, to the second.
    pub at: String,
}

/// The last things that went wrong since the app opened, for the person to send along.
#[derive(Default)]
pub struct Failures(Mutex<VecDeque<Failure>>);

impl Failures {
    pub fn note(&self, code: &str) {
        let now = Timestamp::now();
        let failure = Failure {
            code: clean(code),
            at: now.round(Unit::Second).unwrap_or(now).to_string(),
        };
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if last.len() == MOST {
            last.pop_front();
        }
        last.push_back(failure);
    }

    /// The oldest first.
    #[must_use]
    pub fn last(&self) -> Vec<Failure> {
        let last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.iter().cloned().collect()
    }
}

/// The hub refuses a whole submission for one odd code.
fn clean(code: &str) -> String {
    code.chars()
        .take(80)
        .map(|c| match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9' | '.' | '_' | '-') => c,
            _ => '_',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Failures;

    #[test]
    fn only_the_last_ones_stay_and_in_a_form_the_hub_takes() {
        let failures = Failures::default();
        failures.note("too_old");
        for _ in 0..19 {
            failures.note("speech_failed.engine_failed");
        }
        failures.note("Frase Lida!");
        let last = failures.last();
        assert_eq!(last.len(), 20);
        assert_eq!(last[0].code, "speech_failed.engine_failed");
        assert_eq!(last[19].code, "frase_lida_");
        assert!(last[19].at.ends_with('Z') && !last[19].at.contains('.'));
    }
}
