//! The settings window. It exists only while it is open: a hidden webview costs more than the rest
//! of the app, and nothing in the background may depend on its JavaScript.

use tauri::{AppHandle, Manager as _, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use audie_contract::Topic;

use crate::commands;
use crate::state::AppState;

const SETTINGS: &str = "settings";
/// How long the window may wait for its page before it shows without it.
#[cfg(target_os = "windows")]
const PAGE_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Opens the window, or brings the open one to the front.
pub(crate) fn open_settings(app: &AppHandle) {
    if let Err(error) = try_open(app) {
        tracing::error!(%error, "could not open the settings window");
    }
}

pub(crate) fn close_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS)
        && let Err(error) = window.close()
    {
        tracing::error!(%error, "could not close the settings window");
    }
}

fn try_open(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Regular)?;
    let builder = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("index.html".into()))
        .title("fazer.ai audie")
        .inner_size(900.0, 680.0)
        .min_inner_size(640.0, 480.0)
        .prevent_overflow()
        .center();
    #[cfg(target_os = "windows")]
    return open_with_its_page(app, builder);
    #[cfg(not(target_os = "windows"))]
    builder.build()?.set_focus()
}

/// WebView2 takes seconds to start the first time, and until then the window is blank, which looks
/// broken. So it shows when the page is there.
#[cfg(target_os = "windows")]
fn open_with_its_page(
    app: &AppHandle,
    builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>,
) -> tauri::Result<()> {
    use tauri::webview::PageLoadEvent;

    let window = builder
        .visible(false)
        .on_page_load(|window, page| {
            if matches!(page.event(), PageLoadEvent::Finished) {
                reveal(window.app_handle());
            }
        })
        .build()?;
    let on_main = window.clone();
    window.run_on_main_thread(move || {
        let ignored = on_main
            .hwnd()
            .map(|handle| audie_platform_windows::wait_for_no_hidden_menu(handle.0 as isize));
        if !matches!(ignored, Ok(Ok(()))) {
            tracing::error!(?ignored, "a menu that does not show may freeze the window");
        }
    })?;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PAGE_LIMIT);
        reveal(&app);
    });
    Ok(())
}

/// Shows the window, unless it shows already or was closed.
#[cfg(target_os = "windows")]
fn reveal(app: &AppHandle) {
    let Some(window) = app.get_webview_window(SETTINGS) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        return;
    }
    if let Err(error) = window.show().and_then(|()| window.set_focus()) {
        tracing::error!(%error, "could not show the settings window");
    }
}

pub(crate) fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(SETTINGS).is_some()
}

pub(crate) fn on_event(window: &Window, event: &WindowEvent) {
    if window.label() != SETTINGS {
        return;
    }
    // The person may be back from plugging something in, or from installing a voice.
    if matches!(event, WindowEvent::Focused(true)) {
        commands::announce(window.app_handle(), Topic::Devices);
        commands::announce(window.app_handle(), Topic::Voices);
    }
    // What plays from the history, or is said to be heard, would have no button left to stop it.
    if matches!(event, WindowEvent::Destroyed)
        && let Some(state) = window.try_state::<AppState>()
    {
        state.replay().stop();
        state.previewer().stop();
        crate::shortcuts::window_closed(window.app_handle());
    }
    // Without a window the app has nothing to show in the Dock.
    #[cfg(target_os = "macos")]
    if matches!(event, WindowEvent::Destroyed)
        && let Err(error) = window
            .app_handle()
            .set_activation_policy(tauri::ActivationPolicy::Accessory)
    {
        tracing::warn!(%error, "could not leave the Dock");
    }
}
