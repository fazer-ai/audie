//! The menu at the top of the screen while the window is open. macOS only.
//!
//! Tauri has one of its own, always in English. The items macOS adds by itself (dictation, emoji,
//! tiling) follow the language of the system, from the `.lproj` folders of the app.

use tauri::menu::{
    AboutMetadata, HELP_SUBMENU_ID, Menu, PredefinedMenuItem as Item, Submenu, WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Manager as _, Wry};

use crate::native_text::{MenuText as Text, NativeText};
use crate::state::AppState;

/// The app goes by its full name here, as macOS writes the title of the first menu.
const NAME: &str = "fazer.ai audie";

/// Draws the menu in the language of the app.
pub(crate) fn apply(app: &AppHandle) {
    let on_main = app.clone();
    let drawn = app.run_on_main_thread(move || {
        if let Err(error) = menu(&on_main).and_then(|menu| on_main.set_menu(menu)) {
            tracing::warn!(%error, "could not draw the menu bar");
        }
    });
    if let Err(error) = drawn {
        tracing::warn!(%error, "could not reach the main thread");
    }
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let settings = app.state::<AppState>().settings().current().settings;
    let texts = NativeText::new(settings.language);
    let text = |text: Text| texts.menu(text);
    let about = AboutMetadata {
        name: Some(NAME.to_owned()),
        version: Some(app.package_info().version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };
    let line = || Item::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                NAME,
                true,
                &[
                    &Item::about(app, Some(text(Text::About)), Some(about))?,
                    &line()?,
                    &Item::services(app, Some(text(Text::Services)))?,
                    &line()?,
                    &Item::hide(app, Some(text(Text::Hide)))?,
                    &Item::hide_others(app, Some(text(Text::HideOthers)))?,
                    &line()?,
                    &Item::quit(app, Some(text(Text::Quit)))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                text(Text::File),
                true,
                &[&Item::close_window(app, Some(text(Text::CloseWindow)))?],
            )?,
            &Submenu::with_items(
                app,
                text(Text::Edit),
                true,
                &[
                    &Item::undo(app, Some(text(Text::Undo)))?,
                    &Item::redo(app, Some(text(Text::Redo)))?,
                    &line()?,
                    &Item::cut(app, Some(text(Text::Cut)))?,
                    &Item::copy(app, Some(text(Text::Copy)))?,
                    &Item::paste(app, Some(text(Text::Paste)))?,
                    &Item::select_all(app, Some(text(Text::SelectAll)))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                text(Text::View),
                true,
                &[&Item::fullscreen(app, Some(text(Text::FullScreen)))?],
            )?,
            // macOS finds these two by their ids: the list of windows and the search go inside.
            &Submenu::with_id_and_items(
                app,
                WINDOW_SUBMENU_ID,
                text(Text::Window),
                true,
                &[
                    &Item::minimize(app, Some(text(Text::Minimize)))?,
                    &Item::maximize(app, Some(text(Text::Zoom)))?,
                    &line()?,
                    &Item::close_window(app, Some(text(Text::CloseWindow)))?,
                ],
            )?,
            &Submenu::with_id_and_items(app, HELP_SUBMENU_ID, text(Text::Help), true, &[])?,
        ],
    )
}
