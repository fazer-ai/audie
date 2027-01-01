//! What the app still needs before it can read or listen. Asking for one of them without it opens
//! the steps that get it, instead of a failure the person would have to work out.

use audie_contract::{Access, Activity, AppError, Onboarding, OnboardingStep, Topic};
use audie_platform::{self as platform, Permissions as _};
use tauri::{AppHandle, Manager as _};

use crate::language::own_language;
use crate::permissions::PermissionKind;
use crate::state::AppState;
use crate::{commands, permissions, store, system, windows};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Reading,
    /// Reading a part of the screen.
    ReadingScreen,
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
    let activity = state.core().status().activity;
    if would_record(activity, wanted) && has_only_to_ask(&state) {
        ask_microphone(app);
        return true;
    }
    if activity != Activity::Idle {
        return false;
    }
    if !is_missing(&state, wanted) {
        return wanted == Use::ReadingScreen && (ask_model(app, &state) || ask_screen(app, &state));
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

/// Where the text of a picture comes from a model, nobody has it before asking for this. The window
/// opens on where it is downloaded, and one that is already open says where that is. Says whether it
/// had to.
fn ask_model(app: &AppHandle, state: &AppState) -> bool {
    if !system::READS_WITH_MODEL {
        return false;
    }
    let (code, cause) = if !system::reads_screen() {
        ("speech_failed", "unsupported")
    } else if state.models().pictures_folder().is_none() {
        windows::open_settings(app);
        ("picture_model_missing", "picture_model_missing")
    } else {
        return false;
    };
    state.core().reporter().notice(code, AppError::new(cause));
    true
}

/// Only this use needs to see the screen, so it is asked for at the first one. Says whether it had to.
fn ask_screen(app: &AppHandle, state: &AppState) -> bool {
    if !is_refused(permissions::access(state.system().permissions().screen())) {
        return false;
    }
    if let Err(error) = permissions::ask(app, PermissionKind::Screen) {
        state.core().reporter().notice("speech_failed", error);
    }
    true
}

/// Dictation stops a reading to start, so the question comes before that too.
fn would_record(activity: Activity, wanted: Use) -> bool {
    wanted == Use::Dictation && matches!(activity, Activity::Idle | Activity::Reading { .. })
}

/// Nothing is missing but the answer to the question that Windows makes for the Microsoft Store.
fn has_only_to_ask(state: &AppState) -> bool {
    store::is_here()
        && state.system().permissions().microphone() == platform::Access::NotAsked
        && has_model(state)
}

fn ask_microphone(app: &AppHandle) {
    let app = app.clone();
    store::ask_microphone(move |answer| {
        permissions::refresh(&app);
        if answer == platform::Access::Denied {
            let cause = AppError::new("microphone_denied");
            let state = app.state::<AppState>();
            state.core().reporter().notice("dictation_off", cause);
        }
    });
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
        reading: wanted != Use::Dictation,
        dictation: wanted == Use::Dictation,
    }
}

fn is_missing(state: &AppState, wanted: Use) -> bool {
    let system = state.system().permissions();
    // Ubuntu asks by itself, at the first use.
    let access = |access| cfg!(not(target_os = "linux")) && is_refused(permissions::access(access));
    match wanted {
        Use::Reading => state.voices().installed().is_empty() || access(system.accessibility()),
        Use::ReadingScreen => state.voices().installed().is_empty(),
        Use::Dictation => {
            !has_model(state) || access(system.microphone()) || access(system.accessibility())
        }
    }
}

fn has_model(state: &AppState) -> bool {
    let settings = state.settings().current().settings;
    let own = own_language(&settings);
    let model = settings.dictation.model.as_deref();
    state.models().dictation_file(model, &own).is_some()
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
    fn dictation_during_a_reading_still_asks_for_the_microphone() {
        let reading = Activity::Reading {
            speaking: true,
            paused: false,
        };
        assert!(would_record(reading, Use::Dictation));
        assert!(!would_record(reading, Use::Reading));
        // Letting go of the key while it writes is no new dictation.
        assert!(!would_record(Activity::Transcribing, Use::Dictation));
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
