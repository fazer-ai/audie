//! The permission to press keys on Wayland, as the app has to remember it.

use std::fmt;

use audie_platform::Access;

/// What the person answered to the question of the system.
#[derive(Clone, PartialEq, Eq, Default)]
pub enum Consent {
    #[default]
    NotAsked,
    Denied,
    /// The token the system wants back to not ask again.
    Granted {
        token: String,
    },
}

/// Whoever has the token of the app may press keys as the app.
impl fmt::Debug for Consent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAsked => "NotAsked",
            Self::Denied => "Denied",
            Self::Granted { .. } => "Granted",
        })
    }
}

/// Where the app keeps the answer. The system forgets what it is not reminded of, so without this
/// the question comes back each time the app starts.
///
/// It is called from any thread, and what was saved has to be there when `save` returns.
pub trait ConsentStore: Send + Sync {
    fn load(&self) -> Consent;
    fn save(&self, consent: &Consent);
}

/// How the question of the portal ended.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// `token` is missing when the person chose to be asked every time.
    Allowed { token: Option<String> },
    /// The person closed the question, or left the keyboard out of the answer.
    Refused,
    /// No answer in the time given.
    Unanswered,
}

impl Outcome {
    /// What to remember. A token is good for one use, so one that did not work is forgotten: the
    /// person took the permission back, or the system lost it.
    pub(crate) fn to_remember(&self) -> Consent {
        match self {
            Self::Allowed { token: Some(token) } => Consent::Granted {
                token: token.clone(),
            },
            Self::Refused => Consent::Denied,
            Self::Allowed { token: None } | Self::Unanswered => Consent::NotAsked,
        }
    }
}

/// `open` is a permission that lasts while the app runs, with no token.
pub(crate) fn access(consent: &Consent, open: bool) -> Access {
    match consent {
        _ if open => Access::Full,
        Consent::Granted { .. } => Access::Full,
        Consent::Denied => Access::Denied,
        Consent::NotAsked => Access::NotAsked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_says_what_the_app_may_do() {
        let granted = Outcome::Allowed {
            token: Some("t".to_owned()),
        };
        for (outcome, expected) in [
            (granted, Access::Full),
            (Outcome::Allowed { token: None }, Access::NotAsked),
            (Outcome::Refused, Access::Denied),
            (Outcome::Unanswered, Access::NotAsked),
        ] {
            assert_eq!(access(&outcome.to_remember(), false), expected);
        }
        assert_eq!(access(&Consent::NotAsked, true), Access::Full);
    }

    #[test]
    fn the_token_never_shows_in_debug_output() {
        let consent = Consent::Granted {
            token: "secreto".to_owned(),
        };
        assert_eq!(format!("{consent:?}"), "Granted");
    }
}
