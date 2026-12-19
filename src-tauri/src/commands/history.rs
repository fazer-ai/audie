use crate::managers::history::{HistoryEntry, HistoryManager};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime};

/// Returned by the history commands when the history database could not be
/// opened at startup. The history screen shows its own message for it
/// (src/components/settings/history/HistorySettings.tsx).
pub const HISTORY_UNAVAILABLE: &str = "history-unavailable";

/// The history manager, or [`HISTORY_UNAVAILABLE`] when the app started
/// without one because its database could not be opened.
pub fn history_manager<R: Runtime>(app: &AppHandle<R>) -> Result<Arc<HistoryManager>, String> {
    app.try_state::<Arc<HistoryManager>>()
        .map(|state| Arc::clone(state.inner()))
        .ok_or_else(|| HISTORY_UNAVAILABLE.to_string())
}

/// Applies the stored limit and retention period to the history. Without a
/// history there is nothing to trim, and the setting is kept for when the
/// history opens again.
fn clean_up_history<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    match history_manager(app) {
        Ok(history_manager) => history_manager
            .cleanup_old_entries()
            .map_err(|e| e.to_string()),
        Err(_) => Ok(()),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn get_history_entries(app: AppHandle) -> Result<Vec<HistoryEntry>, String> {
    let history_manager = history_manager(&app)?;
    history_manager
        .get_history_entries()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_history_entry_saved(app: AppHandle, id: i64) -> Result<(), String> {
    let history_manager = history_manager(&app)?;
    history_manager
        .toggle_saved_status(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn get_audio_file_path(app: AppHandle, file_name: String) -> Result<String, String> {
    let history_manager = history_manager(&app)?;
    let path = history_manager.get_audio_file_path(&file_name);
    path.to_str()
        .ok_or_else(|| "Invalid file path".to_string())
        .map(|s| s.to_string())
}

/// The timeline saved with the history entry of `file_name`, for the
/// highlight in its player. `None` when the entry has none (saved before
/// the highlight, or by a voice that built no timeline), when its file was
/// written by a newer version, or when the history is unavailable.
#[tauri::command]
#[specta::specta]
pub async fn get_history_timeline(
    app: AppHandle,
    file_name: String,
) -> Option<crate::timeline::HistoryTimeline> {
    let history_manager = history_manager(&app).ok()?;
    tauri::async_runtime::spawn_blocking(move || history_manager.get_timeline(&file_name))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
#[specta::specta]
pub async fn delete_history_entry(app: AppHandle, id: i64) -> Result<(), String> {
    let history_manager = history_manager(&app)?;
    history_manager
        .delete_entry(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn update_history_limit(app: AppHandle, limit: usize) -> Result<(), String> {
    crate::settings::update_settings(&app, |s| s.history_limit = limit);

    clean_up_history(&app)
}

#[tauri::command]
#[specta::specta]
pub async fn update_history_retention_period(app: AppHandle, period: String) -> Result<(), String> {
    use crate::settings::HistoryRetentionPeriod;

    let retention_period = match period.as_str() {
        "never" => HistoryRetentionPeriod::Never,
        "preserve_limit" => HistoryRetentionPeriod::PreserveLimit,
        "days3" => HistoryRetentionPeriod::Days3,
        "weeks2" => HistoryRetentionPeriod::Weeks2,
        "months3" => HistoryRetentionPeriod::Months3,
        _ => return Err(format!("Invalid retention period: {}", period)),
    };

    crate::settings::update_settings(&app, |s| s.history_retention_period = retention_period);

    clean_up_history(&app)
}

#[cfg(test)]
mod tests {
    use super::{clean_up_history, history_manager, HISTORY_UNAVAILABLE};

    /// An app whose history database could not be opened never manages a
    /// history manager, and every history command reports it instead of
    /// failing the whole app.
    #[test]
    fn history_commands_report_unavailable_without_a_database() {
        let app = tauri::test::mock_app();
        assert_eq!(
            history_manager(app.handle()).err().as_deref(),
            Some(HISTORY_UNAVAILABLE)
        );
    }

    /// The history limit and retention period still save without a history:
    /// only the trimming is skipped.
    #[test]
    fn history_settings_save_without_a_database() {
        let app = tauri::test::mock_app();
        assert_eq!(clean_up_history(app.handle()), Ok(()));
    }
}
