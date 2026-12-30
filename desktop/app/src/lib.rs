//! The shell: the only crate that knows Tauri.
//!
//! It turns what the system says (a key, a menu click, a command from the window) into calls to
//! `audie-core`, and what the core publishes into the tray and the window. No rule lives here.

mod assistance;
pub mod bindings;
mod cli;
mod command_names;
mod commands;
mod dictation;
mod feedback;
mod files;
mod history;
mod intel_on_apple;
mod keys;
mod language;
mod logging;
mod login;
#[cfg(target_os = "macos")]
mod menu_bar;
mod models;
mod native_text;
mod old_version;
mod onboarding;
mod over_apps;
mod permissions;
#[cfg(test)]
mod real;
mod replay;
mod shortcuts;
mod sounds;
mod state;
mod store;
mod system;
mod tray;
mod updates;
mod voices;
mod windows;
mod workers;

use std::process::ExitCode;

use tauri::{Manager as _, RunEvent};

pub use command_names::COMMANDS;

/// Runs the app until the person quits.
pub fn main() -> ExitCode {
    workers::serve_if_asked();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "the app could not start");
            ExitCode::FAILURE
        }
    }
}

fn run() -> tauri::Result<()> {
    let specta = bindings::builder();
    let app = tauri::Builder::default()
        // `menu_bar` has one in the language of the app.
        .enable_macos_default_menu(false)
        // First, so a second copy hands over its request and leaves before touching anything.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            cli::from_another_copy(app, args);
        }))
        .plugin(shortcuts::plugin())
        .plugin(login::plugin())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(updates::plugin())
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            logging::start(app.handle());
            specta.mount_events(app)?;
            state::start(app)?;
            updates::start(app.handle());
            feedback::start(app.handle());
            tray::create(app.handle())?;
            #[cfg(target_os = "macos")]
            menu_bar::apply(app.handle());
            shortcuts::start(app.handle())?;
            shortcuts::apply(app.handle());
            permissions::refresh(app.handle());
            login::start(app.handle());
            cli::handle(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .on_window_event(windows::on_event)
        .build(tauri::generate_context!())?;
    app.run(|app, event| match event {
        // Closing the window is not quitting: the app lives in the tray.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => windows::open_settings(app),
        RunEvent::Exit => app.state::<state::AppState>().stop(),
        _ => {}
    });
    Ok(())
}
