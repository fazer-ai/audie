//! The global shortcuts, by the system's own registration (Carbon on macOS), which needs no
//! accessibility permission.

use std::str::FromStr as _;
use std::sync::atomic::{AtomicBool, Ordering};

use audie_contract::{Access, Activity, AssistantSettings, Settings};
use audie_session::Shortcut as Action;
use tauri::{AppHandle, Manager as _, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt as _, Shortcut, ShortcutState};

use crate::onboarding::{self, Use};
use crate::state::AppState;
use crate::system;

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

/// The window is recording a shortcut, and none is registered.
#[derive(Default)]
struct Suspended(AtomicBool);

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
        Action::ReadScreen => Some(Use::ReadingScreen),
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
    app.manage(Suspended::default());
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

/// Registers the shortcuts of the settings in place of the ones registered before. All of it runs on
/// the main thread, so two calls at once come one after the other. Answers when it is done.
pub(crate) fn apply(app: &AppHandle) {
    app.state::<Suspended>().0.store(false, Ordering::Release);
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        gnome.apply(wanted(app));
        return;
    }
    on_main(app, |app| {
        free(app);
        let refused = wanted(app)
            .into_iter()
            .filter_map(|(keys, action)| (!register(app, &keys, action)).then_some(keys))
            .collect();
        let state = app.state::<AppState>();
        let core = state.core();
        core.set_refused_shortcuts(refused);
        // Escape went with the others.
        follow(app, core.status().activity);
    });
}

/// What the settings ask for, which the core hears of too.
fn wanted(app: &AppHandle) -> Vec<(String, Does)> {
    let state = app.state::<AppState>();
    let settings = state.settings().current().settings;
    let tidy = with_ai(&settings).map(str::to_owned);
    let mut wanted = vec![(settings.reading.shortcut, Does::Act(Action::Read))];
    let pause = settings.reading.pause_shortcut;
    wanted.extend(pause.map(|keys| (keys, Does::Act(Action::Pause))));
    let screen = settings.reading.screen_shortcut;
    wanted.extend(
        screen
            .filter(|_| system::READS_SCREEN)
            .map(|keys| (keys, Does::Act(Action::ReadScreen))),
    );
    wanted.push((settings.dictation.shortcut, Does::Act(Action::Dictate)));
    wanted.extend(tidy.map(|keys| (keys, Does::DictateTidy)));
    state
        .core()
        .set_dictation(Some(settings.dictation.activation));
    wanted
}

/// The keys of a dictation with AI. They stay with the other apps while no service is set up.
fn with_ai(settings: &Settings) -> Option<&str> {
    let AssistantSettings { address, model, .. } = &settings.assistant;
    let is_set_up = !address.trim().is_empty() && !model.trim().is_empty();
    let keys = settings.dictation.tidy.shortcut.as_deref();
    // The keys it comes with may already be of another action, which had them first.
    let others = [
        Some(settings.reading.shortcut.as_str()),
        settings.reading.pause_shortcut.as_deref(),
        settings.reading.screen_shortcut.as_deref(),
        Some(settings.dictation.shortcut.as_str()),
    ];
    keys.filter(|_| is_set_up && !others.contains(&keys))
}

/// Frees every shortcut, so the window can record a new one that is in use now.
pub(crate) fn suspend(app: &AppHandle) {
    app.state::<Suspended>().0.store(true, Ordering::Release);
    #[cfg(target_os = "linux")]
    if let Some(gnome) = gnome::of(app) {
        gnome.release();
        return;
    }
    on_main(app, free);
}

/// The window went away, maybe in the middle of recording a shortcut.
pub(crate) fn window_closed(app: &AppHandle) {
    if app.state::<Suspended>().0.load(Ordering::Acquire) {
        apply(app);
    }
}

fn free(app: &AppHandle) {
    let bound = app.state::<Bound>();
    let held = std::mem::take(&mut *bound.lock());
    for (shortcut, _) in held {
        unregister(app, shortcut);
    }
}

/// Runs right away when this is the main thread, and waits for it otherwise.
fn on_main(app: &AppHandle, work: impl FnOnce(&AppHandle) + Send + 'static) {
    let (tell, done) = std::sync::mpsc::channel::<()>();
    let handle = app.clone();
    let sent = app.run_on_main_thread(move || {
        // Dropped at the end, even by a panic, which is what ends the wait.
        let _tell = tell;
        work(&handle);
    });
    match sent {
        Ok(()) => drop(done.recv()),
        Err(error) => tracing::error!(%error, "could not reach the main thread"),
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
        // Only the one just added: with the same keys on two actions, the first keeps working.
        let bound = app.state::<Bound>();
        let mut held = bound.lock();
        if let Some(at) = held.iter().rposition(|(bound, _)| *bound == shortcut) {
            held.remove(at);
        }
        return false;
    }
    true
}

fn unregister(app: &AppHandle, shortcut: Shortcut) {
    if let Err(error) = app.global_shortcut().unregister(shortcut) {
        tracing::warn!(%error, "could not free a shortcut");
    }
}

#[cfg(test)]
mod tests {
    use audie_contract::Settings;

    use super::with_ai;

    #[test]
    fn the_shortcut_with_ai_is_taken_only_with_a_service_set_up() {
        let mut settings = Settings::default();
        assert!(settings.dictation.tidy.shortcut.is_some());
        assert_eq!(with_ai(&settings), None);
        "https://api.example.com/v1".clone_into(&mut settings.assistant.address);
        assert_eq!(with_ai(&settings), None);
        "some-model".clone_into(&mut settings.assistant.model);
        assert!(with_ai(&settings).is_some());
        let own = settings.reading.shortcut.clone();
        settings.reading.shortcut = settings.dictation.tidy.shortcut.clone().unwrap();
        assert_eq!(with_ai(&settings), None);
        settings.reading.shortcut = own;
        settings.reading.screen_shortcut = settings.dictation.tidy.shortcut.clone();
        assert_eq!(with_ai(&settings), None);
        settings.reading.screen_shortcut = None;
        assert!(with_ai(&settings).is_some());
        settings.dictation.tidy.shortcut = None;
        assert_eq!(with_ai(&settings), None);
    }
}
