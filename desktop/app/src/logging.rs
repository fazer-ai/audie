//! One log file a day, a week kept. No user text gets here: it travels in a type that does not print
//! itself (`audie_user_text::UserText`).

use tauri::{AppHandle, Manager as _};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

const FILTER_VARIABLE: &str = "AUDIE_LOG";
const DAYS_KEPT: usize = 7;

pub(crate) fn start(app: &AppHandle) {
    let filter = EnvFilter::try_from_env(FILTER_VARIABLE).unwrap_or_else(|_| {
        EnvFilter::new("warn,audie_app=info,audie_core=info,audie_inplace=info")
    });
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);
    // An app that does not open because it cannot write its log is worse than one without a log.
    let result = match file(app) {
        Some(file) if !cfg!(debug_assertions) => builder.with_writer(file).try_init(),
        _ => builder.with_writer(std::io::stderr).try_init(),
    };
    if result.is_err() {
        tracing::debug!("logging had already started");
    }
}

fn file(app: &AppHandle) -> Option<RollingFileAppender> {
    let folder = app.path().app_log_dir().ok()?;
    // It would make the folder too, after complaining on stderr that it is not there.
    std::fs::create_dir_all(&folder).ok()?;
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("audie")
        .filename_suffix("log")
        .max_log_files(DAYS_KEPT)
        .build(folder)
        .ok()
}
