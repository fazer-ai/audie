//! What the app still needs before it can read or listen. Asking for one of them without it opens
//! the steps that get it, instead of a failure the person would have to work out.

use audie_contract::{Access, Activity, AppError, Onboarding, OnboardingStep, Topic};
use audie_platform::Permissions as _;
use tauri::{AppHandle, Manager as _};

use crate::language::own_language;
use crate::state::AppState;
use crate::{commands, permissions, system, windows};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Reading,
    Dictation,
}

/// Says whether `wanted` cannot work yet. If so, the window is open on the steps for it, or the person
/// is told that no step makes it work.
pub(crate) fn takes_over(app: &AppHandle, wanted: Use) -> bool {
    let state = app.state::<AppState>();
    if is_hopeless(wanted, system::is_intel_on_apple()) {
        let cause = AppError::new("intel_on_apple");
        state.core().reporter().notice("dictation_off", cause);
        return true;
    }
    if state.core().status().activity != Activity::Idle || !is_missing(&state, wanted) {
        return false;
    }
    permissions::refresh(app);
    let saved = state.settings().update(|settings| {
        settings.onboarding = next(settings.onboarding, wanted);
    });
    if let Err(error) = saved {
        tracing::error!(%error, "the steps to prepare the app were not saved");
        return false;
    }
    commands::announce(app, Topic::Settings);
    windows::open_settings(app);
    true
}

/// The engine refuses to work under Rosetta, and that is known before a model is downloaded for it.
fn is_hopeless(wanted: Use, intel_on_apple: bool) -> bool {
    intel_on_apple && wanted == Use::Dictation
}

/// Steps the person is in the middle of go on from where they are.
fn next(now: Onboarding, wanted: Use) -> Onboarding {
    if now.step != OnboardingStep::Finished {
        return now;
    }
    Onboarding {
        step: OnboardingStep::Downloads,
        reading: wanted == Use::Reading,
        dictation: wanted == Use::Dictation,
    }
}

fn is_missing(state: &AppState, wanted: Use) -> bool {
    let system = state.system().permissions();
    let settings = state.settings().current().settings;
    // Ubuntu asks by itself, at the first use.
    let access = |access| cfg!(not(target_os = "linux")) && is_refused(permissions::access(access));
    match wanted {
        Use::Reading => state.voices().installed().is_empty() || access(system.accessibility()),
        Use::Dictation => {
            let own = own_language(&settings);
            let model = settings.dictation.model.as_deref();
            state.models().dictation_file(model, &own).is_none()
                || access(system.microphone())
                || access(system.accessibility())
        }
    }
}

/// Allowed only in some apps is enough to go on.
fn is_refused(access: Access) -> bool {
    matches!(access, Access::NotAsked | Access::Denied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_use_that_is_missing_something_opens_only_its_own_steps() {
        let finished = Onboarding {
            step: OnboardingStep::Finished,
            ..Onboarding::default()
        };
        let steps = next(finished, Use::Dictation);
        assert_eq!(steps.step, OnboardingStep::Downloads);
        assert!(steps.dictation && !steps.reading);
    }

    #[test]
    fn only_dictation_with_the_wrong_version_has_no_steps() {
        assert!(is_hopeless(Use::Dictation, true));
        assert!(!is_hopeless(Use::Dictation, false));
        assert!(!is_hopeless(Use::Reading, true));
    }

    #[test]
    fn steps_that_are_not_finished_stay_where_they_are() {
        let trying = Onboarding {
            step: OnboardingStep::TryDictation,
            ..Onboarding::default()
        };
        assert_eq!(next(trying, Use::Reading), trying);
    }
}
