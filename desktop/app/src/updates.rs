//! New versions, from the releases of the public repository. The app looks for them and says so, and
//! only installs one when the person asks.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_contract::{AppError, Page, Topic, UpdateState};
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager as _, Wry};
use tauri_plugin_opener::OpenerExt as _;
use tauri_plugin_updater::{Error, Update, UpdaterExt as _};

use crate::commands::announce;
use crate::language::{own_language, site_page};
use crate::state::AppState;
use crate::{store, tray};

const REPOSITORY: &str = "https://github.com/fazer-ai/audie";
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
struct Updates(Mutex<Known>);

#[derive(Default)]
struct Known {
    state: UpdateState,
    /// The one that `state` says is available.
    found: Option<Update>,
}

pub(crate) fn plugin() -> TauriPlugin<Wry, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new().build()
}

/// Looks now and once a day, while the person lets it.
pub(crate) fn start(app: &AppHandle) {
    app.manage(Updates::default());
    // A development build would offer to replace itself with a release, and the Store updates its own.
    if cfg!(debug_assertions) || store::is_here() {
        return;
    }
    let app = app.clone();
    let started = std::thread::Builder::new()
        .name("updates".to_owned())
        .spawn(move || {
            loop {
                let settings = app.state::<AppState>().settings().current().settings;
                if settings.check_for_updates {
                    tauri::async_runtime::block_on(check(&app));
                }
                std::thread::sleep(EVERY);
            }
        });
    if let Err(error) = started {
        tracing::error!(%error, "nobody looks for updates");
    }
}

pub(crate) fn state(app: &AppHandle) -> UpdateState {
    lock(app).state.clone()
}

pub(crate) async fn check(app: &AppHandle) {
    // The version found would be the one of the normal installer, which makes a second app.
    if store::is_here() {
        return;
    }
    {
        let mut known = lock(app);
        if matches!(
            known.state,
            UpdateState::Checking | UpdateState::Installing { .. }
        ) {
            return;
        }
        known.state = UpdateState::Checking;
    }
    changed(app);
    let answer = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    {
        if let Err(error) = &answer {
            tracing::error!(%error, "could not look for updates");
        }
        let mut known = lock(app);
        let answer = still_known(known.found.take(), answer);
        known.state = match &answer {
            Ok(Some(update)) => UpdateState::Available {
                version: update.version.clone(),
                by_hand: is_installed_by_hand(),
            },
            Ok(None) => UpdateState::UpToDate,
            Err(error) => failed(app, error, "update_check_failed"),
        };
        known.found = answer.ok().flatten();
    }
    changed(app);
}

/// A check that fails, with no connection for example, does not take back what an earlier one found.
fn still_known<T, E>(found: Option<T>, answer: Result<Option<T>, E>) -> Result<Option<T>, E> {
    match (found, answer) {
        (Some(found), Err(_)) => Ok(Some(found)),
        (_, answer) => answer,
    }
}

/// Replaces the app and opens it again. Only returns when it did not.
pub(crate) async fn install(app: &AppHandle) {
    let update = {
        let mut known = lock(app);
        // Not while a check runs, which would then say something else over the installation.
        if !matches!(known.state, UpdateState::Available { .. }) {
            return;
        }
        let Some(update) = known.found.take() else {
            return;
        };
        known.state = UpdateState::Installing { percent: None };
        update
    };
    changed(app);
    let mut done = 0_u64;
    let result = update
        .download_and_install(
            |piece, size| {
                done += piece as u64;
                let percent = size.and_then(|size| (done * 100).checked_div(size));
                let state = UpdateState::Installing {
                    percent: percent.map(|percent| percent.min(100) as u8),
                };
                if std::mem::replace(&mut lock(app).state, state.clone()) != state {
                    changed(app);
                }
            },
            || {},
        )
        .await;
    match result {
        Ok(()) => app.restart(),
        Err(error) => {
            lock(app).state = failed(app, &error, "update_failed");
            changed(app);
        }
    }
}

pub(crate) fn open(app: &AppHandle, page: Page) -> Result<(), AppError> {
    let opener = app.opener();
    let result = match page {
        Page::Download => opener.open_url(format!("{REPOSITORY}/releases/latest"), None::<&str>),
        Page::Source => opener.open_url(REPOSITORY, None::<&str>),
        Page::Waitlist => {
            let settings = app.state::<AppState>().settings().current().settings;
            let page = site_page(&own_language(&settings), "/audie#lista");
            opener.open_url(page, None::<&str>)
        }
        // The ones of this very build, which came with it.
        Page::Licenses => app
            .path()
            .resource_dir()
            .map(|folder| folder.join("licenses").join("THIRD-PARTY.txt"))
            .map_err(|error| tauri_plugin_opener::Error::Io(std::io::Error::other(error)))
            .and_then(|file| opener.open_path(file.to_string_lossy(), None::<&str>)),
        Page::Logs => app
            .path()
            .app_log_dir()
            .map_err(|error| tauri_plugin_opener::Error::Io(std::io::Error::other(error)))
            .and_then(|folder| {
                let folder = store::as_seen_outside(&folder);
                opener.open_path(folder.to_string_lossy(), None::<&str>)
            }),
        Page::Startup => opener.open_url("ms-settings:startupapps", None::<&str>),
    };
    result.map_err(|error| {
        tracing::error!(%error, ?page, "a page did not open");
        AppError::new("system_failed")
    })
}

/// On Linux only an `AppImage` replaces itself. It is the one that sets this variable.
fn is_installed_by_hand() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_none_or(|path| path.is_empty())
}

fn failed(app: &AppHandle, error: &Error, code: &'static str) -> UpdateState {
    app.state::<AppState>().feedbacks().note(code);
    tracing::error!(%error, code, "no update");
    UpdateState::Failed {
        error: AppError::new(code),
    }
}

fn changed(app: &AppHandle) {
    announce(app, Topic::Update);
    tray::refresh(app);
}

fn lock(app: &AppHandle) -> MutexGuard<'_, Known> {
    app.state::<Updates>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::still_known;

    #[test]
    fn a_failed_check_keeps_the_version_found_before() {
        assert_eq!(still_known(Some("0.6.0"), Err(())), Ok(Some("0.6.0")));
        assert_eq!(still_known::<&str, _>(None, Err(())), Err(()));
        assert_eq!(
            still_known(Some("0.6.0"), Ok::<_, ()>(Some("0.7.0"))),
            Ok(Some("0.7.0"))
        );
        // A version that was taken back.
        assert_eq!(still_known(Some("0.6.0"), Ok::<_, ()>(None)), Ok(None));
    }

    /// With another feed or key, the installed copies would take somebody else's build, or refuse
    /// ours.
    #[test]
    fn updates_come_from_the_feed_and_the_key_the_installed_copies_trust() {
        let config: Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("it is JSON");
        let updater = &config["plugins"]["updater"];
        assert_eq!(
            updater["endpoints"],
            serde_json::json!([format!(
                "{}/releases/latest/download/latest.json",
                super::REPOSITORY
            )])
        );
        // Key id EAAD73EC5CF53D66.
        assert_eq!(
            updater["pubkey"],
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVBQUQ3M0VDNUNGNTNENjYKUldSbVBmVmM3SE90NmpjNG5SWnZZWDY1a3o2WG0rejVOV2YrSlExbDFzM3prV2k4S3dEbUdRb24K"
        );
    }
}
