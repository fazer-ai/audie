//! The icon in the menu bar or the system tray.

use audie_contract::{Activity, Trigger, UpdateState};
use tauri::image::Image;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager as _, Wry};

use crate::native_text::{NativeText, Text};
use crate::onboarding::{self, Use};
use crate::state::AppState;
use crate::{system, updates, windows};

const TRAY: &str = "main";
const OPEN: &str = "open";
const READ: &str = "read";
const READ_SCREEN: &str = "read-screen";
const PAUSE: &str = "pause";
const COPY: &str = "copy";
const UPDATE: &str = "update";
const QUIT: &str = "quit";

pub(crate) fn create(app: &AppHandle) -> tauri::Result<()> {
    let icon = if cfg!(target_os = "macos") {
        Image::from_bytes(include_bytes!("../icons/tray_idle_dark.png"))?
    } else {
        // Windows and Ubuntu do not tint the icon, and their bars come in any color.
        Image::from_bytes(include_bytes!("../icons/tray_colored.png"))?
    };
    let builder = TrayIconBuilder::with_id(TRAY);
    let builder = if cfg!(target_os = "macos") {
        builder.icon_templated(icon)
    } else {
        builder.icon(icon)
    };
    builder
        .tooltip("fazer.ai audie")
        .menu(&menu(app, Activity::Idle)?)
        .show_menu_on_left_click(true)
        .on_menu_event(on_click)
        .build(app)?;
    #[cfg(target_os = "linux")]
    system::look_at_screen(app);
    Ok(())
}

/// Redraws the menu for what the app is doing. Runs on the main thread.
pub(crate) fn follow(app: &AppHandle, activity: Activity) {
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    if let Err(error) = menu(app, activity).and_then(|menu| tray.set_menu(Some(menu))) {
        tracing::warn!(%error, "could not redraw the tray menu");
    }
}

pub(crate) fn refresh(app: &AppHandle) {
    let activity = app.state::<AppState>().core().status().activity;
    let on_main = app.clone();
    if let Err(error) = app.run_on_main_thread(move || follow(&on_main, activity)) {
        tracing::warn!(%error, "could not reach the main thread");
    }
}

fn menu(app: &AppHandle, activity: Activity) -> tauri::Result<Menu<Wry>> {
    let texts = NativeText::new(
        app.state::<AppState>()
            .settings()
            .current()
            .settings
            .language,
    );
    let (read, pause) = reading_items(activity);
    let item =
        |id: &str, text: Text| MenuItem::with_id(app, id, texts.get(text), true, None::<&str>);
    let menu = Menu::new(app)?;
    menu.append(&item(READ, read)?)?;
    if system::reads_screen_so_far() && activity == Activity::Idle {
        menu.append(&item(READ_SCREEN, Text::ReadScreen)?)?;
    }
    if let Some(pause) = pause {
        menu.append(&item(PAUSE, pause)?)?;
    }
    if app.state::<AppState>().over_apps().has_dictated() {
        menu.append(&item(COPY, Text::CopyDictation)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&item(OPEN, Text::Open)?)?;
    if matches!(updates::state(app), UpdateState::Available { .. }) {
        menu.append(&item(UPDATE, Text::Update)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&item(QUIT, Text::Quit)?)?;
    Ok(menu)
}

/// What the item that reads does now, and the one that pauses, when there is something to pause.
fn reading_items(activity: Activity) -> (Text, Option<Text>) {
    match activity {
        Activity::Reading { speaking, paused } => (
            Text::Stop,
            speaking.then_some(if paused { Text::Resume } else { Text::Pause }),
        ),
        // The same click gives up choosing.
        Activity::Choosing => (Text::Stop, None),
        _ => (Text::Read, None),
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature is the menu's callback"
)]
fn on_click(app: &AppHandle, event: MenuEvent) {
    let core = app.state::<AppState>().core().clone();
    match event.id().as_ref() {
        // The window shows what is new and has the button.
        OPEN | UPDATE => windows::open_settings(app),
        READ if onboarding::takes_over(app, Use::Reading) => {}
        READ => core.trigger(Trigger::Read),
        READ_SCREEN if onboarding::takes_over(app, Use::ReadingScreen) => {}
        READ_SCREEN => core.trigger(Trigger::ReadScreen),
        PAUSE => core.trigger(Trigger::Pause),
        COPY => app.state::<AppState>().over_apps().copy_dictated(app),
        QUIT => app.exit(0),
        other => tracing::warn!(id = other, "an unknown menu item"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_that_reads_says_that_it_stops_whenever_it_would() {
        let reading = |speaking, paused| Activity::Reading { speaking, paused };
        for (activity, items) in [
            (Activity::Idle, (Text::Read, None)),
            (Activity::Choosing, (Text::Stop, None)),
            (reading(false, false), (Text::Stop, None)),
            (reading(true, false), (Text::Stop, Some(Text::Pause))),
            (reading(true, true), (Text::Stop, Some(Text::Resume))),
        ] {
            assert_eq!(reading_items(activity), items, "{activity:?}");
        }
    }
}
