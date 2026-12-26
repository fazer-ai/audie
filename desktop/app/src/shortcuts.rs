//! The global shortcuts, by the system's own registration (Carbon on macOS), which needs no
//! accessibility permission.

use std::str::FromStr as _;

use audie_contract::{Access, Activity};
use audie_session::Shortcut as Action;
use tauri::{AppHandle, Manager as _, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Shortcut, ShortcutState};

use crate::onboarding::{self, Use};
use crate::state::AppState;

#[cfg(target_os = "linux")]
mod gnome;

/// What a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Does {
    Act(Action),
    /// Dictates, and the AI goes over the text.
    DictateTidy,
}

impl Does {
    fn action(self) -> Action {
        match self {
            Self::Act(action) => action,
            Self::DictateTidy => Action::Dictate,
        }
    }
}

const CANCEL: &str = "Escape";

/// Which key does what, as registered now.
#[derive(Default)]
struct Bound(std::sync::Mutex<Vec<(Shortcut, Does)>>);

impl Bound {
    fn action(&self, shortcut: &Shortcut) -> Option<Does> {
        self.lock()
            .iter()
            .find_map(|(bound, action)| (bound == shortcut).then_some(*action))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<(Shortcut, Does)>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub(crate) fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            let action = app.try_state::<Bound>().and_then(|b| b.action(shortcut));
            if let (Some(action), Some(state)) = (action, app.try_state::<AppState>()) {
                press(app, &state, action, event.state() == ShortcutState::Pressed);
            }
        })
        .build()
}

fn press(app: &AppHandle, state: &AppState, does: Does, pressed: bool) {
    let action = does.action();
    let wanted = match action {
        Action::Read => Some(Use::Reading),
        Action::Dictate => Some(Use::Dictation),
        Action::Pause | Action::Cancel => None,
    };
    if pressed && wanted.is_some_and(|wanted| onboarding::takes_over(app, wanted)) {
        return;
    }
    if pressed && action == Action::Dictate {
        state.dictate_asked(does == Does::DictateTidy);
    }
    state.core().key(action, pressed);
}

/// Before anything else here.
pub(crate) fn start(app: &AppHandle) -> std::io::Result<()> {
    app.manage(Bound::default());
    #[cfg(target_os = "linux")]
    gnome::start(app)?;
    Ok(())
}

/// Whether the person has let the app have shortcuts, where that is asked.
#[cfg_attr(
    not(target_os = "linux"),
    allow(unused_variables, reason = "only Ubuntu asks")
)]
pub(crate) fn access(app: &AppHandle) -> Access {
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        return gnome.access();
    }
    Access::NotNeeded
}

/// The person agrees that the app has them.
#[cfg_attr(
    not(target_os = "linux"),
    allow(unused_variables, reason = "only Ubuntu asks")
)]
pub(crate) fn allow(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        gnome.allow();
    }
}

/// Whether holding a shortcut works. It does not where the system only runs a command.
pub(crate) fn can_hold() -> bool {
    #[cfg(target_os = "linux")]
    return gnome::can_hold();
    #[cfg(not(target_os = "linux"))]
    true
}

/// Registers the shortcuts of the settings in place of the ones registered before.
pub(crate) fn apply(app: &AppHandle) {
    release(app);
    let state = app.state::<AppState>();
    let settings = state.settings().current().settings;
    let mut wanted = vec![(settings.reading.shortcut, Does::Act(Action::Read))];
    let pause = settings.reading.pause_shortcut;
    wanted.extend(pause.map(|keys| (keys, Does::Act(Action::Pause))));
    wanted.push((settings.dictation.shortcut, Does::Act(Action::Dictate)));
    let tidy = settings.dictation.tidy.shortcut;
    wanted.extend(tidy.map(|keys| (keys, Does::DictateTidy)));
    state
        .core()
        .set_dictation(Some(settings.dictation.activation));
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        gnome.apply(wanted);
        return;
    }
    let refused = wanted
        .into_iter()
        .filter_map(|(keys, action)| (!register(app, &keys, action)).then_some(keys))
        .collect();
    state.core().set_refused_shortcuts(refused);
}

/// Frees every shortcut, so the window can record a new one that is in use now.
pub(crate) fn release(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        gnome.release();
        return;
    }
    let bound = app.state::<Bound>();
    let held = std::mem::take(&mut *bound.lock());
    for (shortcut, _) in held {
        unregister(app, shortcut);
    }
}

/// Escape belongs to other apps, so it is taken only while there is something to cancel. Runs on the
/// main thread.
pub(crate) fn follow(app: &AppHandle, activity: Activity) {
    // GNOME would take Escape from every app for good. The bar has a button.
    #[cfg(target_os = "linux")]
    if gnome::of(app).is_some() {
        return;
    }
    let Some(bound) = app.try_state::<Bound>() else {
        return;
    };
    let current = bound
        .lock()
        .iter()
        .find_map(|(shortcut, action)| (*action == Does::Act(Action::Cancel)).then_some(*shortcut));
    match (activity, current) {
        (Activity::Idle, Some(shortcut)) => {
            bound
                .lock()
                .retain(|(_, action)| *action != Does::Act(Action::Cancel));
            unregister(app, shortcut);
        }
        (Activity::Idle, None) | (_, Some(_)) => {}
        (_, None) => {
            register(app, CANCEL, Does::Act(Action::Cancel));
        }
    }
}

fn register(app: &AppHandle, keys: &str, action: Does) -> bool {
    let shortcut = match Shortcut::from_str(keys) {
        Ok(shortcut) => shortcut,
        Err(error) => {
            tracing::error!(%error, ?action, "a shortcut that does not parse");
            return false;
        }
    };
    // Known before it is registered: the first press can arrive right away.
    app.state::<Bound>().lock().push((shortcut, action));
    if let Err(error) = app.global_shortcut().register(shortcut) {
        tracing::error!(%error, ?action, "could not register a shortcut");
        app.state::<Bound>()
            .lock()
            .retain(|(bound, _)| *bound != shortcut);
        return false;
    }
    true
}

fn unregister(app: &AppHandle, shortcut: Shortcut) {
    if let Err(error) = app.global_shortcut().unregister(shortcut) {
        tracing::warn!(%error, "could not free a shortcut");
    }
}
