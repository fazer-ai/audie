//! What the window can ask for. A command reads its input, calls the core and maps the error.

use audie_contract::{
    AppError, AppInfo, AppStatus, AssistantKey, AssistantTexts, AssistantUse, Devices, Feedback,
    FeedbackContext, FeedbackOutcome, FileJob, HistoryPage, HistoryPlayback, HistoryQuery,
    HistoryTrack, Language, Model, Page, SettingsDocument, Topic, Trigger, UpdateState, Voice,
};
use audie_settings::SettingsError;
use audie_text::language::Lang;
use audie_user_text::UserText;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event as _;

use crate::language::own_language;
use crate::native_text::NativeText;
use crate::permissions::{self, PermissionKind};
use crate::state::{self, AppState};
use crate::{
    assistance, files, history, intel_on_apple, login, shortcuts, store, system, tray, updates,
    windows,
};

/// "This changed, fetch it again." It carries no data, so a lost or late one costs nothing.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub topic: Topic,
}

pub(crate) fn announce(app: &AppHandle, topic: Topic) {
    if let Err(error) = (Changed { topic }).emit(app) {
        tracing::warn!(%error, ?topic, "could not tell the window about a change");
    }
}

#[tauri::command(async)]
pub(crate) fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS.to_owned(),
        highlight_problem: system::highlight_problem().map(str::to_owned),
        can_read_screen: system::reads_screen(),
        can_hold_shortcut: shortcuts::can_hold(),
        intel_on_apple: intel_on_apple::is_to_warn(),
        from_store: store::is_here(),
    }
}

#[tauri::command]
pub(crate) fn settings_get(state: State<'_, AppState>) -> SettingsDocument {
    state.settings().current()
}

/// Answers `settings_changed` when somebody else saved first. The window fetches and asks again.
#[tauri::command(async)]
pub(crate) fn settings_save(
    app: AppHandle,
    state: State<'_, AppState>,
    document: SettingsDocument,
) -> Result<SettingsDocument, AppError> {
    let before = state.settings().current().settings;
    let saved = state
        .settings()
        .save(document)
        .map_err(|error| settings_error(&error))?;
    shortcuts::apply(&app);
    login::changed(&app, before.launch_at_login, saved.settings.launch_at_login);
    state.over_apps().apply(&saved.settings);
    tray::refresh(&app);
    #[cfg(target_os = "macos")]
    crate::menu_bar::apply(&app);
    state::trim_history(&app);
    announce(&app, Topic::Settings);
    if saved.settings.language != before.language {
        // The recommended voice is the one of the language.
        announce(&app, Topic::Models);
    }
    Ok(saved)
}

/// Opening at login was turned off in the settings of Windows, where only the person can undo it.
#[tauri::command(async)]
pub(crate) fn login_blocked(app: AppHandle) -> bool {
    store::is_here() && store::login::is_off_in_windows(&app)
}

/// In the language the window is in, which may not be saved yet.
#[tauri::command]
pub(crate) fn assistant_texts(language: Language) -> AssistantTexts {
    assistance::texts(language)
}

#[tauri::command(async)]
pub(crate) fn assistant_key(state: State<'_, AppState>) -> AssistantKey {
    let settings = state.settings().current().settings;
    state.assistance().key(&settings.assistant)
}

/// For the address in the settings. An empty key takes the saved one away.
#[tauri::command(async)]
pub(crate) fn assistant_set_key(state: State<'_, AppState>, key: String) -> Result<(), AppError> {
    let settings = state.settings().current().settings;
    state.assistance().set_key(&settings.assistant, &key)
}

/// The models the server says it has.
#[tauri::command(async)]
pub(crate) fn assistant_models(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    let settings = state.settings().current().settings;
    state.assistance().models(&settings.assistant)
}

/// `text` the way it would be read or typed, by the settings of now.
#[tauri::command(async)]
pub(crate) fn assistant_try(
    state: State<'_, AppState>,
    wanted: AssistantUse,
    text: String,
) -> Result<String, AppError> {
    let settings = state.settings().current().settings;
    state
        .assistance()
        .try_on(&settings, wanted, &UserText::new(text))
        .map(UserText::into_exposed)
}

/// What goes along with a feedback.
#[tauri::command(async)]
pub(crate) fn feedback_context(app: AppHandle, state: State<'_, AppState>) -> FeedbackContext {
    state
        .feedbacks()
        .context(app.package_info().version.to_string())
}

/// The code of something that went wrong for the window, such as a command that failed.
#[tauri::command]
pub(crate) fn feedback_note(state: State<'_, AppState>, code: String) {
    state.feedbacks().note(&code);
}

#[tauri::command(async)]
pub(crate) fn feedback_send(
    app: AppHandle,
    state: State<'_, AppState>,
    feedback: Feedback,
) -> Result<FeedbackOutcome, AppError> {
    state
        .feedbacks()
        .send(feedback, app.package_info().version.to_string())
}

/// Puts an address on the list of who wants to be told of audie Pro.
#[tauri::command(async)]
pub(crate) fn waitlist_join(
    state: State<'_, AppState>,
    email: String,
    locale: String,
) -> Result<FeedbackOutcome, AppError> {
    state.feedbacks().sign_up(email, locale)
}

#[tauri::command]
pub(crate) fn sound_preview(state: State<'_, AppState>) {
    let settings = state.settings().current().settings;
    state.sounds().sample(&settings);
}

/// Gets the voice that would read `text` ready, so that its first reading does not wait for it.
#[tauri::command(async)]
pub(crate) fn voice_warm_up(state: State<'_, AppState>, text: String) -> Result<(), AppError> {
    let (_, voice) = state.voice_for(&text)?;
    state
        .voices()
        .warm_up(&voice)
        .map_err(|error| AppError::new(error.code()))
}

/// Says `text` with the voice of its language, for the person to hear how it comes out. Returns when
/// it starts to sound.
#[tauri::command(async)]
pub(crate) fn text_preview(state: State<'_, AppState>, text: String) -> Result<(), AppError> {
    let (language, voice) = state.voice_for(&text)?;
    state.previewer().play(&text, language, &voice)
}

/// Returns when what [`text_preview`] started ends, or is stopped.
#[tauri::command]
pub(crate) async fn preview_end(app: AppHandle) -> Result<(), AppError> {
    let previewer = app.state::<AppState>().previewer().clone();
    // A long text takes minutes, on a thread that has nothing else to do.
    tauri::async_runtime::spawn_blocking(move || previewer.wait())
        .await
        .unwrap_or_else(|_| Err(AppError::new("engine_failed")))
}

#[tauri::command]
pub(crate) fn preview_stop(state: State<'_, AppState>) {
    state.previewer().stop();
}

#[tauri::command]
pub(crate) fn status_get(state: State<'_, AppState>) -> AppStatus {
    state.core().status()
}

#[tauri::command]
pub(crate) fn trigger(state: State<'_, AppState>, action: Trigger) {
    state.core().trigger(action);
}

#[tauri::command]
pub(crate) fn dismiss_notice(state: State<'_, AppState>) {
    state.core().dismiss_notice();
}

/// While the window records a shortcut, the ones in use must reach it as plain keys.
#[tauri::command(async)]
pub(crate) fn shortcuts_suspend(app: AppHandle, suspended: bool) {
    if suspended {
        shortcuts::suspend(&app);
    } else {
        shortcuts::apply(&app);
    }
}

#[tauri::command(async)]
pub(crate) fn models_list(state: State<'_, AppState>) -> Vec<Model> {
    let own = own_language(&state.settings().current().settings);
    state.models().list(&own)
}

#[tauri::command(async)]
pub(crate) fn model_download(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.models().download(&id)
}

#[tauri::command(async)]
pub(crate) fn model_cancel(state: State<'_, AppState>, id: String) {
    state.models().cancel(&id);
}

#[tauri::command(async)]
pub(crate) fn model_remove(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    state.remove_model(&id)
}

#[tauri::command(async)]
pub(crate) fn voices_list(state: State<'_, AppState>) -> Vec<Voice> {
    state.voices().refresh()
}

/// Returns when the voice is about to sound.
#[tauri::command(async)]
pub(crate) fn voice_preview(state: State<'_, AppState>, id: String) -> Result<(), AppError> {
    let voice = state.voices().find(&id);
    let language = voice.and_then(|voice| Lang::from_tag(&voice.language));
    let language = language.ok_or_else(|| AppError::new("unknown_voice"))?;
    let sample = sample(language);
    state.previewer().play(sample, language, &id)
}

/// What a voice says when the person wants to hear it.
fn sample(language: Lang) -> &'static str {
    match language {
        Lang::PtBr => "Oi! É assim que eu leio os seus textos.",
        Lang::EnUs | Lang::EnGb => "Hi! This is how I read your texts.",
        Lang::Es => "¡Hola! Así leo tus textos.",
        Lang::Fr => "Bonjour ! Voici comment je lis vos textes.",
        Lang::It => "Ciao! Ecco come leggo i tuoi testi.",
        Lang::Hi => "नमस्ते! मैं आपके लेख इस तरह पढ़ती हूँ।",
        Lang::Ja => "こんにちは。このように文章を読みます。",
        Lang::Zh => "你好！我就是这样朗读你的文字的。",
    }
}

#[tauri::command(async)]
pub(crate) fn devices_list(state: State<'_, AppState>) -> Devices {
    state.devices()
}

/// The files that wait, the one being transcribed and the ones that failed.
#[tauri::command(async)]
pub(crate) fn files_list(state: State<'_, AppState>) -> Vec<FileJob> {
    state.files().list()
}

/// Asks for files with the dialog of the system. They become entries of the history.
#[tauri::command(async)]
pub(crate) fn files_pick(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    files_wanted(&state)?;
    let texts = NativeText::new(state.settings().current().settings.language);
    let picked = files::pick(&window, &texts);
    if !picked.is_empty() {
        state.files().add(picked);
    }
    Ok(())
}

/// Files dropped on the window.
#[tauri::command(async)]
pub(crate) fn files_add(
    state: State<'_, AppState>,
    paths: Vec<std::path::PathBuf>,
) -> Result<(), AppError> {
    files_wanted(&state)?;
    state.files().add(paths);
    Ok(())
}

/// What a file needs before it goes in the queue: a model, and a place for the text.
fn files_wanted(state: &AppState) -> Result<(), AppError> {
    state.dictation().check()?;
    state.history().map(drop)
}

/// Takes a file out of the list: one that waits, the one being transcribed or one that failed.
#[tauri::command(async)]
pub(crate) fn files_cancel(state: State<'_, AppState>, id: u32) {
    state.files().cancel(id);
}

#[tauri::command(async)]
pub(crate) fn history_list(
    state: State<'_, AppState>,
    query: HistoryQuery,
) -> Result<HistoryPage, AppError> {
    history::list(state.history()?, query)
}

/// The list only has the beginning of a long text. None when the entry is gone.
#[tauri::command(async)]
pub(crate) fn history_text(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, AppError> {
    history::text(state.history()?, &id)
}

/// What a dictation sounded like to the model, before the clean-up.
#[tauri::command(async)]
pub(crate) fn history_heard(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, AppError> {
    history::heard(state.history()?, &id)
}

#[tauri::command(async)]
pub(crate) fn history_track(
    state: State<'_, AppState>,
    id: String,
) -> Result<HistoryTrack, AppError> {
    history::track(state.history()?, &id)
}

/// `at` is in milliseconds. Playing the entry that already plays takes it there.
#[tauri::command(async)]
pub(crate) fn history_play(
    state: State<'_, AppState>,
    id: String,
    at: u32,
) -> Result<(), AppError> {
    state.play_history(id, at)
}

#[tauri::command(async)]
pub(crate) fn history_pause(state: State<'_, AppState>, paused: bool) {
    state.replay().pause(paused);
}

#[tauri::command(async)]
pub(crate) fn history_stop(state: State<'_, AppState>) {
    state.replay().stop();
}

/// What plays, or is paused. None when there is nothing.
#[tauri::command(async)]
pub(crate) fn history_playback(state: State<'_, AppState>) -> Option<HistoryPlayback> {
    state.replay().now()
}

#[tauri::command(async)]
pub(crate) fn history_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    favorite: bool,
) -> Result<(), AppError> {
    history::set_favorite(state.history()?, &id, favorite)?;
    announce(&app, Topic::History);
    Ok(())
}

#[tauri::command(async)]
pub(crate) fn history_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), AppError> {
    state.replay().stop_entry(&id);
    history::remove(state.history()?, &id)?;
    announce(&app, Topic::History);
    Ok(())
}

#[tauri::command(async)]
pub(crate) fn history_clear(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    state.replay().stop();
    history::clear(state.history()?)?;
    announce(&app, Topic::History);
    Ok(())
}

/// The question of the system the first time, and its own screen after that.
#[tauri::command(async)]
pub(crate) fn open_permission_settings(
    app: AppHandle,
    permission: PermissionKind,
) -> Result<(), AppError> {
    permissions::ask(&app, permission)?;
    permissions::refresh(&app);
    Ok(())
}

/// Undoes the refusal to see the screen and reads it, which asks the person again. The window goes,
/// or it would be over what they want to read.
#[tauri::command(async)]
pub(crate) fn ask_about_screen_again(app: AppHandle) -> Result<(), AppError> {
    system::ask_about_screen_again(&app).map_err(|error| {
        tracing::error!(%error, "the refusal to see the screen stayed");
        AppError::new(error.code())
    })?;
    windows::close_settings(&app);
    app.state::<AppState>().core().trigger(Trigger::ReadScreen);
    Ok(())
}

#[tauri::command]
pub(crate) fn update_state(app: AppHandle) -> UpdateState {
    updates::state(&app)
}

/// How it went is in [`update_state`].
#[tauri::command]
pub(crate) async fn update_check(app: AppHandle) {
    updates::check(&app).await;
}

/// The app opens again by itself, so this only answers when it failed.
#[tauri::command]
pub(crate) async fn update_install(app: AppHandle) {
    updates::install(&app).await;
}

#[tauri::command(async)]
pub(crate) fn page_open(app: AppHandle, page: Page) -> Result<(), AppError> {
    updates::open(&app, page)
}

/// Goes on with the version for Intel until the app closes.
#[tauri::command]
pub(crate) fn intel_keep() {
    intel_on_apple::go_on();
}

/// Opens the page with the right version, and closes the app for it to be replaced.
#[tauri::command(async)]
pub(crate) fn intel_change(app: AppHandle) -> Result<(), AppError> {
    intel_on_apple::change(&app)
}

fn settings_error(error: &SettingsError) -> AppError {
    match error {
        SettingsError::Changed { .. } => AppError::new("settings_changed"),
        SettingsError::Invalid { field } => AppError::new("settings_invalid").with("field", field),
        SettingsError::Write(cause) => {
            tracing::error!(%cause, "could not write the settings");
            AppError::new("settings_not_saved")
        }
        SettingsError::Serialize(cause) => {
            tracing::error!(%cause, "could not serialize the settings");
            AppError::new("settings_not_saved")
        }
    }
}
