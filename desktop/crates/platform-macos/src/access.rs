//! What the accessibility permission covers.

use audie_platform::Access;

use crate::host::{App, Trust};

/// macOS does not tell "never asked" from "refused", so both are `Denied`. Asking works in both.
pub(crate) fn level(trust: &impl Trust) -> Access {
    match (trust.trusted(), trust.trusted_for_all()) {
        (false, _) => Access::Denied,
        (true, Some(false)) => Access::Limited,
        (true, _) => Access::Full,
    }
}

/// Whether keys reach `app`. macOS drops the ones it does not allow and says nothing, so this is
/// asked before: a paste that went nowhere would be reported as done.
pub(crate) fn covers(trust: &impl Trust, app: &App) -> bool {
    match level(trust) {
        Access::Full | Access::NotNeeded => true,
        Access::Limited => app.bundle.as_deref().is_some_and(|b| trust.trusted_for(b)),
        Access::Denied | Access::NotAsked => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Drops the recorded answer. It is tied to the signature the app had then: after a change of
    /// signature the switch shows as on, the app is not trusted and the question never comes back.
    ForgetAnswer,
    /// Shows the question, or, from macOS 27.3 on, only puts the app where the person can pick it.
    Ask,
    OpenSettings,
}

pub(crate) fn steps_to_ask(trust: &impl Trust) -> &'static [Step] {
    let asks_in_settings = trust.trusted_for_all().is_some();
    match level(trust) {
        Access::Full | Access::NotNeeded => &[],
        Access::Limited => &[Step::OpenSettings],
        Access::Denied | Access::NotAsked if asks_in_settings => {
            &[Step::ForgetAnswer, Step::Ask, Step::OpenSettings]
        }
        Access::Denied | Access::NotAsked => &[Step::ForgetAnswer, Step::Ask],
    }
}
