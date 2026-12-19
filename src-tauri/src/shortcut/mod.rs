//! Keyboard shortcut management module
//!
//! This module provides a unified interface for keyboard shortcuts with
//! multiple backend implementations:
//!
//! - `tauri`: Uses Tauri's built-in global-shortcut plugin
//! - `handy_keys`: Uses the handy-keys library for more control
//!
//! The active implementation is determined by the `keyboard_implementation`
//! setting and can be changed at runtime.

mod handler;
pub mod handy_keys;
mod tauri_impl;

use crate::language::Lang;
use log::{error, info, warn};
use serde::Serialize;
use specta::Type;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

use crate::settings::{
    self, get_settings, KeyboardImplementation, ModelUnloadTimeout, OverlayPosition,
    ReadingWindowMode, ShortcutBinding, SoundTheme, WordHighlightColor, WordHighlightStyle,
};
use crate::tray;

// Note: Commands are accessed via shortcut::handy_keys:: in lib.rs

/// Initialize shortcuts using the configured implementation
pub fn init_shortcuts(app: &AppHandle) {
    let user_settings = settings::load_or_create_app_settings(app);

    // Check which implementation to use
    match user_settings.keyboard_implementation {
        KeyboardImplementation::Tauri => {
            tauri_impl::init_shortcuts(app);
        }
        KeyboardImplementation::HandyKeys => {
            if let Err(e) = handy_keys::init_shortcuts(app) {
                error!("Failed to initialize handy-keys shortcuts: {}", e);
                // Fall back to Tauri implementation and persist this fallback
                warn!("Falling back to Tauri global shortcut implementation and saving fallback to settings");

                // Update settings to persist the fallback so we don't retry HandyKeys on next launch
                settings::update_settings(app, |s| {
                    s.keyboard_implementation = KeyboardImplementation::Tauri
                });

                tauri_impl::init_shortcuts(app);
            }
        }
    }
}

/// Returned by `change_binding` when another action already uses the
/// shortcut. The settings screen shows its own message for it
/// (src/lib/shortcutErrors.ts).
pub const SHORTCUT_IN_USE_ERROR: &str = "shortcut-in-use";

/// Whether `a` and `b` are the same keys for `implementation`, so "alt+p" and
/// "option+P" match. A string the backend cannot parse only matches itself.
fn same_shortcut(a: &str, b: &str, implementation: KeyboardImplementation) -> bool {
    let parsed = match implementation {
        KeyboardImplementation::Tauri => a
            .parse::<tauri_plugin_global_shortcut::Shortcut>()
            .ok()
            .zip(b.parse::<tauri_plugin_global_shortcut::Shortcut>().ok())
            .map(|(a, b)| a == b),
        KeyboardImplementation::HandyKeys => a
            .parse::<::handy_keys::Hotkey>()
            .ok()
            .zip(b.parse::<::handy_keys::Hotkey>().ok())
            .map(|(a, b)| a == b),
    };
    parsed.unwrap_or_else(|| a.trim().eq_ignore_ascii_case(b.trim()))
}

/// Whether a binding other than `id` already uses `shortcut`. Both would fire
/// on one key press, and play/pause unregistering its key at the end of a
/// read would take the other action's key with it. A turned off binding
/// uses no key.
fn shortcut_in_use(
    bindings: &HashMap<String, ShortcutBinding>,
    id: &str,
    shortcut: &str,
    implementation: KeyboardImplementation,
) -> bool {
    bindings.iter().any(|(other_id, other)| {
        other_id != id
            && !other.current_binding.eq_ignore_ascii_case("disabled")
            && same_shortcut(&other.current_binding, shortcut, implementation)
    })
}

/// A key play/pause holds: the shortcut and the implementation it was
/// registered with.
type HeldKey = (String, KeyboardImplementation);

/// The key play/pause holds right now, if any. Its lock also serializes
/// applying [`PLAY_PAUSE_WANTED`], so the latest request wins even when the
/// background tasks run out of order.
static PLAY_PAUSE_HELD: Mutex<Option<HeldKey>> = Mutex::new(None);
/// Whether play/pause should be registered: true while speech plays.
static PLAY_PAUSE_WANTED: AtomicBool = AtomicBool::new(false);
/// True while the settings screen records new keys for play/pause, so its
/// current key does not pause or resume the read meanwhile.
static PLAY_PAUSE_SUSPENDED: AtomicBool = AtomicBool::new(false);

/// What play/pause must release and take so it holds exactly the key it
/// should: its current shortcut with the active implementation while speech
/// plays, nothing otherwise. The release comes from what it holds, not from
/// the settings, so turning it off or changing its keys during a read frees
/// the old key instead of leaving it registered.
#[derive(Debug, PartialEq)]
struct PlayPauseSteps {
    release: Option<HeldKey>,
    take: Option<HeldKey>,
}

fn play_pause_steps(
    held: Option<&HeldKey>,
    wanted: bool,
    shortcut: Option<&str>,
    implementation: KeyboardImplementation,
) -> PlayPauseSteps {
    let target = shortcut
        .filter(|shortcut| wanted && !shortcut.eq_ignore_ascii_case("disabled"))
        .map(|shortcut| (shortcut.to_string(), implementation));
    if held == target.as_ref() {
        return PlayPauseSteps {
            release: None,
            take: None,
        };
    }
    PlayPauseSteps {
        release: held.cloned(),
        take: target,
    }
}

/// Registers or unregisters play/pause to match the latest request and its
/// current settings. A read that ends right after it starts spawns both
/// tasks back to back, and either may run first, so each applies the latest
/// request instead of its own: play/pause never stays registered after
/// speech ends, nor missing while it plays. `wanted` is None when only the
/// settings changed. Runs on a background task, because callers include the
/// main thread, which the global shortcut plugin needs. Not supported on
/// Linux.
fn sync_play_pause_shortcut(app: &AppHandle, wanted: Option<bool>) {
    if cfg!(target_os = "linux") {
        return;
    }
    if let Some(wanted) = wanted {
        PLAY_PAUSE_WANTED.store(wanted, Ordering::SeqCst);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut held = PLAY_PAUSE_HELD.lock().unwrap_or_else(|e| e.into_inner());
        let wanted = PLAY_PAUSE_WANTED.load(Ordering::SeqCst);
        let settings = get_settings(&app);
        let current = settings.bindings.get("play_pause").cloned();
        let steps = play_pause_steps(
            held.as_ref(),
            wanted && !PLAY_PAUSE_SUSPENDED.load(Ordering::SeqCst),
            current.as_ref().map(|b| b.current_binding.as_str()),
            settings.keyboard_implementation,
        );
        // The binding only carries the id and names into the calls below.
        let Some(binding) = current.or_else(|| {
            settings::get_default_settings()
                .bindings
                .get("play_pause")
                .cloned()
        }) else {
            return;
        };
        if let Some((shortcut, implementation)) = steps.release {
            let mut old = binding.clone();
            old.current_binding = shortcut;
            if let Err(e) = unregister_shortcut_with(&app, old, implementation) {
                warn!("Failed to release the play/pause shortcut: {}", e);
            }
            *held = None;
        }
        if let Some((shortcut, implementation)) = steps.take {
            let mut new = binding;
            new.current_binding = shortcut.clone();
            match register_shortcut_with(&app, new, implementation) {
                Ok(()) => *held = Some((shortcut, implementation)),
                Err(e) => warn!("Failed to register the play/pause shortcut: {}", e),
            }
        }
    });
}

/// Releases play/pause while its keys are being recorded, or takes it back
/// when recording ends, if a read still plays.
fn set_play_pause_suspended(app: &AppHandle, suspended: bool) {
    PLAY_PAUSE_SUSPENDED.store(suspended, Ordering::SeqCst);
    sync_play_pause_shortcut(app, None);
}

/// Register the play/pause shortcut (called when speaking starts)
pub fn register_play_pause_shortcut(app: &AppHandle) {
    sync_play_pause_shortcut(app, Some(true));
}

/// Unregister the play/pause shortcut (called when speaking stops)
pub fn unregister_play_pause_shortcut(app: &AppHandle) {
    sync_play_pause_shortcut(app, Some(false));
}

fn register_shortcut_with(
    app: &AppHandle,
    binding: ShortcutBinding,
    implementation: KeyboardImplementation,
) -> Result<(), String> {
    match implementation {
        KeyboardImplementation::Tauri => tauri_impl::register_shortcut(app, binding),
        KeyboardImplementation::HandyKeys => handy_keys::register_shortcut(app, binding),
    }
}

fn unregister_shortcut_with(
    app: &AppHandle,
    binding: ShortcutBinding,
    implementation: KeyboardImplementation,
) -> Result<(), String> {
    match implementation {
        KeyboardImplementation::Tauri => tauri_impl::unregister_shortcut(app, binding),
        KeyboardImplementation::HandyKeys => handy_keys::unregister_shortcut(app, binding),
    }
}

/// Register a shortcut using the appropriate implementation
pub fn register_shortcut(app: &AppHandle, binding: ShortcutBinding) -> Result<(), String> {
    register_shortcut_with(app, binding, get_settings(app).keyboard_implementation)
}

/// Unregister a shortcut using the appropriate implementation
pub fn unregister_shortcut(app: &AppHandle, binding: ShortcutBinding) -> Result<(), String> {
    unregister_shortcut_with(app, binding, get_settings(app).keyboard_implementation)
}

// ============================================================================
// Binding Management Commands
// ============================================================================

#[derive(Serialize, Type)]
pub struct BindingResponse {
    success: bool,
    binding: Option<ShortcutBinding>,
    error: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub fn change_binding(
    app: AppHandle,
    id: String,
    binding: String,
) -> Result<BindingResponse, String> {
    // Recording play/pause ends here, whether the change is saved or
    // refused, so its suspension ends too.
    if id == "play_pause" {
        set_play_pause_suspended(&app, false);
    }

    // Reject empty bindings — every shortcut should have a value
    if binding.trim().is_empty() {
        return Err("Binding cannot be empty".to_string());
    }

    let settings = settings::get_settings(&app);

    // Refused before anything is unregistered, so the binding being edited
    // keeps working.
    if !binding.eq_ignore_ascii_case("disabled")
        && shortcut_in_use(
            &settings.bindings,
            &id,
            &binding,
            settings.keyboard_implementation,
        )
    {
        warn!(
            "change_binding: '{}' is already used by another shortcut",
            binding
        );
        return Err(SHORTCUT_IN_USE_ERROR.to_string());
    }

    // Get the binding to modify, or create it from defaults if it doesn't exist
    let binding_to_modify = match settings.bindings.get(&id) {
        Some(binding) => binding.clone(),
        None => {
            // Try to get the default binding for this id
            let default_settings = settings::get_default_settings();
            match default_settings.bindings.get(&id) {
                Some(default_binding) => {
                    warn!(
                        "Binding '{}' not found in settings, creating from defaults",
                        id
                    );
                    default_binding.clone()
                }
                None => {
                    let error_msg = format!("Binding with id '{}' not found in defaults", id);
                    warn!("change_binding error: {}", error_msg);
                    return Ok(BindingResponse {
                        success: false,
                        binding: None,
                        error: Some(error_msg),
                    });
                }
            }
        }
    };

    // Validate the new shortcut for the current keyboard implementation,
    // before the existing one is unregistered (or, for play/pause, released
    // during a read), so a refused change leaves it working. Turning a
    // binding off needs no validation.
    if !binding.eq_ignore_ascii_case("disabled") {
        if let Err(e) =
            validate_shortcut_for_implementation(&binding, settings.keyboard_implementation)
        {
            warn!("change_binding validation error: {}", e);
            return Err(e);
        }
    }

    // Play/pause holds its key only while speech plays, so its change is
    // saved and then synced: during a read that releases the old key and
    // takes the new one, or none when it was turned off.
    if id == "play_pause" {
        if let Some(mut b) = settings.bindings.get(&id).cloned() {
            b.current_binding = binding;
            settings::update_settings(&app, |s| {
                s.bindings.insert(id.clone(), b.clone());
            });
            sync_play_pause_shortcut(&app, None);
            return Ok(BindingResponse {
                success: true,
                binding: Some(b.clone()),
                error: None,
            });
        }
    }

    // Unregister the existing binding
    if let Err(e) = unregister_shortcut(&app, binding_to_modify.clone()) {
        let error_msg = format!("Failed to unregister shortcut: {}", e);
        error!("change_binding error: {}", error_msg);
    }

    // Create an updated binding
    let mut updated_binding = binding_to_modify;
    updated_binding.current_binding = binding;

    // Register the new binding
    if let Err(e) = register_shortcut(&app, updated_binding.clone()) {
        let error_msg = format!("Failed to register shortcut: {}", e);
        error!("change_binding error: {}", error_msg);
        return Ok(BindingResponse {
            success: false,
            binding: None,
            error: Some(error_msg),
        });
    }

    // Update the binding in the settings
    settings::update_settings(&app, |s| {
        s.bindings.insert(id, updated_binding.clone());
    });

    // Return the updated binding
    Ok(BindingResponse {
        success: true,
        binding: Some(updated_binding),
        error: None,
    })
}

#[tauri::command]
#[specta::specta]
pub fn reset_binding(app: AppHandle, id: String) -> Result<BindingResponse, String> {
    let binding = settings::get_stored_binding(&app, &id);
    change_binding(app, id, binding.default_binding)
}

/// Temporarily unregister a binding while the user is editing it in the UI.
/// This avoids firing the action while keys are being recorded.
#[tauri::command]
#[specta::specta]
pub fn suspend_binding(app: AppHandle, id: String) -> Result<(), String> {
    // Play/pause holds a key only while speech plays, so it is released
    // through its sync, which also keeps it released if a read starts.
    if id == "play_pause" {
        set_play_pause_suspended(&app, true);
        return Ok(());
    }
    if let Some(b) = settings::get_bindings(&app).get(&id).cloned() {
        if let Err(e) = unregister_shortcut(&app, b) {
            error!("suspend_binding error for id '{}': {}", id, e);
            return Err(e);
        }
    }
    Ok(())
}

/// Re-register the binding after the user has finished editing.
#[tauri::command]
#[specta::specta]
pub fn resume_binding(app: AppHandle, id: String) -> Result<(), String> {
    // Play/pause takes its key back only if a read still plays, so
    // finishing an edit never leaves it holding a key while nothing is read.
    if id == "play_pause" {
        set_play_pause_suspended(&app, false);
        return Ok(());
    }
    if let Some(b) = settings::get_bindings(&app).get(&id).cloned() {
        if let Err(e) = register_shortcut(&app, b) {
            error!("resume_binding error for id '{}': {}", id, e);
            return Err(e);
        }
    }
    Ok(())
}

// ============================================================================
// Keyboard Implementation Switching
// ============================================================================

/// Result of changing keyboard implementation
#[derive(Serialize, Type)]
pub struct ImplementationChangeResult {
    pub success: bool,
    /// List of binding IDs that were reset to defaults due to incompatibility
    pub reset_bindings: Vec<String>,
}

/// Change the keyboard implementation with runtime switching.
/// This will unregister all shortcuts from the old implementation,
/// validate shortcuts for the new implementation (resetting invalid ones to defaults),
/// and register them with the new implementation.
#[tauri::command]
#[specta::specta]
pub fn change_keyboard_implementation_setting(
    app: AppHandle,
    implementation: String,
) -> Result<ImplementationChangeResult, String> {
    let current_settings = settings::get_settings(&app);
    let current_impl = current_settings.keyboard_implementation;
    let new_impl = parse_keyboard_implementation(&implementation);

    // If same implementation, nothing to do
    if current_impl == new_impl {
        return Ok(ImplementationChangeResult {
            success: true,
            reset_bindings: vec![],
        });
    }

    info!(
        "Switching keyboard implementation from {:?} to {:?}",
        current_impl, new_impl
    );

    // Unregister all shortcuts from the current implementation
    unregister_all_shortcuts(&app, current_impl);

    // Update the setting
    settings::update_settings(&app, |s| s.keyboard_implementation = new_impl);

    // Initialize new implementation if needed (HandyKeys needs state)
    if new_impl == KeyboardImplementation::HandyKeys && initialize_handy_keys_with_rollback(&app)? {
        // Shortcuts already registered during init, except play/pause.
        sync_play_pause_shortcut(&app, None);
        return Ok(ImplementationChangeResult {
            success: true,
            reset_bindings: vec![],
        });
    }

    // Register all shortcuts with new implementation, resetting invalid ones
    let reset_bindings = register_all_shortcuts_for_implementation(&app, new_impl);

    // Emit event to notify frontend of the change
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "keyboard_implementation",
            "value": implementation,
            "reset_bindings": reset_bindings
        }),
    );

    // Move play/pause to the new implementation if a read holds its key.
    sync_play_pause_shortcut(&app, None);

    info!("Keyboard implementation switched to {:?}", new_impl);

    Ok(ImplementationChangeResult {
        success: true,
        reset_bindings,
    })
}

/// Get the current keyboard implementation
#[tauri::command]
#[specta::specta]
pub fn get_keyboard_implementation(app: AppHandle) -> String {
    let settings = settings::get_settings(&app);
    match settings.keyboard_implementation {
        KeyboardImplementation::Tauri => "tauri".to_string(),
        KeyboardImplementation::HandyKeys => "handy_keys".to_string(),
    }
}

// ============================================================================
// Validation Helpers
// ============================================================================

/// Validate a shortcut for a specific implementation
fn validate_shortcut_for_implementation(
    raw: &str,
    implementation: KeyboardImplementation,
) -> Result<(), String> {
    match implementation {
        KeyboardImplementation::Tauri => tauri_impl::validate_shortcut(raw),
        KeyboardImplementation::HandyKeys => handy_keys::validate_shortcut(raw),
    }
}

/// Parse a keyboard implementation string into the enum
fn parse_keyboard_implementation(s: &str) -> KeyboardImplementation {
    match s {
        "tauri" => KeyboardImplementation::Tauri,
        "handy_keys" => KeyboardImplementation::HandyKeys,
        other => {
            warn!(
                "Invalid keyboard implementation '{}', defaulting to tauri",
                other
            );
            KeyboardImplementation::Tauri
        }
    }
}

/// Unregister all shortcuts for the current implementation
fn unregister_all_shortcuts(app: &AppHandle, implementation: KeyboardImplementation) {
    let bindings = settings::get_bindings(app);

    for (id, binding) in bindings {
        // Skip dynamically-managed shortcuts
        if id == "play_pause" {
            continue;
        }

        let result = match implementation {
            KeyboardImplementation::Tauri => tauri_impl::unregister_shortcut(app, binding),
            KeyboardImplementation::HandyKeys => handy_keys::unregister_shortcut(app, binding),
        };

        if let Err(e) = result {
            warn!(
                "Failed to unregister shortcut '{}' during switch: {}",
                id, e
            );
        }
    }
}

/// Register all shortcuts for a specific implementation, validating and resetting invalid ones
fn register_all_shortcuts_for_implementation(
    app: &AppHandle,
    implementation: KeyboardImplementation,
) -> Vec<String> {
    let mut reset_bindings = Vec::new();
    let default_bindings = settings::get_default_settings().bindings;
    let current_settings = settings::get_settings(app);
    let mut reset_to_default = Vec::new();

    for (id, default_binding) in &default_bindings {
        // Skip dynamically-managed shortcuts
        if id == "play_pause" {
            continue;
        }

        let mut binding = current_settings
            .bindings
            .get(id)
            .cloned()
            .unwrap_or_else(|| default_binding.clone());

        // Validate the shortcut for the target implementation
        if let Err(e) =
            validate_shortcut_for_implementation(&binding.current_binding, implementation)
        {
            info!(
                "Shortcut '{}' ({}) is invalid for {:?}: {}. Resetting to default.",
                id, binding.current_binding, implementation, e
            );

            // Reset to default
            binding.current_binding = default_binding.current_binding.clone();
            reset_to_default.push((id.clone(), binding.clone()));
            reset_bindings.push(id.clone());
        }

        // Register with the appropriate implementation
        let result = match implementation {
            KeyboardImplementation::Tauri => tauri_impl::register_shortcut(app, binding),
            KeyboardImplementation::HandyKeys => handy_keys::register_shortcut(app, binding),
        };

        if let Err(e) = result {
            error!(
                "Failed to register shortcut '{}' for {:?}: {}",
                id, implementation, e
            );
        }
    }

    // Save settings if any bindings were reset
    if !reset_to_default.is_empty() {
        settings::update_settings(app, |s| {
            for (id, binding) in reset_to_default {
                s.bindings.insert(id, binding);
            }
        });
    }

    reset_bindings
}

/// Initialize HandyKeys if not already initialized, with rollback on failure
fn initialize_handy_keys_with_rollback(app: &AppHandle) -> Result<bool, String> {
    if app.try_state::<handy_keys::HandyKeysState>().is_some() {
        return Ok(false); // Already initialized, caller should continue
    }

    if let Err(e) = handy_keys::init_shortcuts(app) {
        error!("Failed to initialize HandyKeys: {}", e);
        // Rollback to Tauri
        settings::update_settings(app, |s| {
            s.keyboard_implementation = KeyboardImplementation::Tauri
        });
        tauri_impl::init_shortcuts(app);
        return Err(format!(
            "Failed to initialize HandyKeys: {}. Reverted to Tauri.",
            e
        ));
    }

    // init_shortcuts already registered shortcuts
    Ok(true)
}

// ============================================================================
// General Settings Commands
// ============================================================================

#[tauri::command]
#[specta::specta]
pub fn change_show_close_button_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.show_close_button = enabled);

    // Notify frontend
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "show_close_button",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_audio_feedback_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.audio_feedback = enabled);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_audio_feedback_volume_setting(app: AppHandle, volume: f32) -> Result<(), String> {
    settings::update_settings(&app, |s| s.audio_feedback_volume = volume);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_sound_theme_setting(app: AppHandle, theme: String) -> Result<(), String> {
    let parsed = match theme.as_str() {
        "marimba" => SoundTheme::Marimba,
        "pop" => SoundTheme::Pop,
        "custom" => SoundTheme::Custom,
        other => {
            warn!("Invalid sound theme '{}', defaulting to marimba", other);
            SoundTheme::Marimba
        }
    };
    settings::update_settings(&app, |s| s.sound_theme = parsed);
    Ok(())
}

/// A voice name as stored: trimmed, `None` when empty (the app picks one).
fn voice_setting(voice: Option<String>) -> Option<String> {
    voice
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The main language. Its voice goes back to the app's pick, and a second
/// language equal to it is dropped.
#[tauri::command]
#[specta::specta]
pub fn change_primary_language_setting(app: AppHandle, language: Lang) -> Result<(), String> {
    settings::update_settings(&app, |s| {
        if s.primary_language != Some(language) {
            s.primary_voice = None;
        }
        s.primary_language = Some(language);
        if s.secondary_language
            .is_some_and(|second| !second.detected_apart_from(language))
        {
            s.secondary_language = None;
            s.secondary_voice = None;
        }
    });
    sync_companion(&app);
    Ok(())
}

/// The read languages changed: load, download or drop the model that
/// reads the ones the selected model does not declare.
fn sync_companion(app: &AppHandle) {
    if let Some(tts) = app.try_state::<std::sync::Arc<crate::managers::tts::TTSManager>>() {
        tts.sync_companion(true);
    }
}

#[tauri::command]
#[specta::specta]
pub fn change_primary_voice_setting(app: AppHandle, voice: Option<String>) -> Result<(), String> {
    let voice = voice_setting(voice);
    settings::update_settings(&app, |s| {
        if !voice_fits(voice.as_deref(), s.primary_language) {
            return Err("The voice is not of the main language".to_string());
        }
        s.primary_voice = voice;
        Ok(())
    })
}

/// Whether `voice` may be stored for a language slot holding `language`:
/// none (the app's pick), or a voice the app cannot place (a custom one),
/// or a voice of that language. A choice sent for a slot whose language
/// changed meanwhile is refused.
fn voice_fits(voice: Option<&str>, language: Option<Lang>) -> bool {
    match voice.and_then(Lang::of_voice) {
        None => true,
        Some(of_voice) => Some(of_voice) == language,
    }
}

/// The second language (`None`: none). Its voice goes back to the app's
/// pick. The main language itself is refused.
#[tauri::command]
#[specta::specta]
pub fn change_secondary_language_setting(
    app: AppHandle,
    language: Option<Lang>,
) -> Result<(), String> {
    settings::update_settings(&app, |s| {
        if let (Some(second), Some(main)) = (language, s.primary_language) {
            if !second.detected_apart_from(main) {
                return Err("The second language must differ from the main one".to_string());
            }
        }
        if s.secondary_language != language {
            s.secondary_voice = None;
        }
        s.secondary_language = language;
        Ok(())
    })?;
    sync_companion(&app);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_secondary_voice_setting(app: AppHandle, voice: Option<String>) -> Result<(), String> {
    let voice = voice_setting(voice);
    settings::update_settings(&app, |s| {
        if !voice_fits(voice.as_deref(), s.secondary_language) {
            return Err("The voice is not of the second language".to_string());
        }
        s.secondary_voice = voice;
        Ok(())
    })
}

/// The languages that have a normalizer, for the screen that turns it on.
#[tauri::command]
#[specta::specta]
pub fn get_normalizer_languages() -> Vec<Lang> {
    crate::normalizer::languages()
}

#[tauri::command]
#[specta::specta]
pub fn change_overlay_position_setting(app: AppHandle, position: String) -> Result<(), String> {
    let parsed = match position.as_str() {
        "none" => OverlayPosition::None,
        "top" => OverlayPosition::Top,
        "bottom" => OverlayPosition::Bottom,
        other => {
            warn!("Invalid overlay position '{}', defaulting to bottom", other);
            OverlayPosition::Bottom
        }
    };
    settings::update_settings(&app, |s| s.overlay_position = parsed);

    // Update overlay position without recreating window
    crate::utils::update_overlay_position(&app);

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_model_unload_timeout_setting(app: AppHandle, timeout: String) -> Result<(), String> {
    let timeout = ModelUnloadTimeout::from_setting_value(&timeout)?;
    settings::update_settings(&app, |s| s.model_unload_timeout = timeout);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_debug_mode_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.debug_mode = enabled);

    // Emit event to notify frontend of debug mode change
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "debug_mode",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_start_hidden_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.start_hidden = enabled);

    // Notify frontend
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "start_hidden",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_autostart_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.autostart_enabled = enabled);

    // Apply the autostart setting immediately
    crate::app_identity::apply_autostart(&app, enabled);

    // Notify frontend
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "autostart_enabled",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_update_checks_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.update_checks_enabled = enabled);

    let _ = app.emit(
        "settings-changed",
        serde_json::json!({
            "setting": "update_checks_enabled",
            "value": enabled
        }),
    );

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_app_language_setting(app: AppHandle, language: String) -> Result<(), String> {
    settings::update_settings(&app, |s| s.app_language = language.clone());

    // Refresh the tray menu with the new language
    tray::update_tray_menu(&app, Some(&language));

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_show_tray_icon_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.show_tray_icon = enabled);

    // Apply change immediately
    tray::set_tray_visibility(&app, enabled);

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_tts_speed_setting(app: AppHandle, speed: f32) -> Result<(), String> {
    settings::update_settings(&app, |s| s.tts_speed = speed.clamp(0.5, 2.0));
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_tts_shorten_first_chunk_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.tts_shorten_first_chunk = enabled);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_text_normalizer_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.text_normalizer_enabled = enabled);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_tts_continue_with_selection_setting(
    app: AppHandle,
    enabled: bool,
) -> Result<(), String> {
    settings::update_settings(&app, |s| s.tts_continue_with_selection = enabled);
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn change_word_highlight_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.word_highlight = enabled);
    Ok(())
}

/// Refuses an unknown mode and `auto_long` on Windows.
#[tauri::command]
#[specta::specta]
pub fn change_reading_window_mode_setting(app: AppHandle, mode: String) -> Result<(), String> {
    let mode = ReadingWindowMode::from_setting_value(&mode)?;
    settings::update_settings(&app, |s| s.reading_window_mode = mode);
    Ok(())
}

/// Refuses an unknown style. Tells the open views, so the overlay changes
/// the look of a read in progress.
#[tauri::command]
#[specta::specta]
pub fn change_word_highlight_style_setting(app: AppHandle, style: String) -> Result<(), String> {
    let parsed = WordHighlightStyle::from_setting_value(&style)?;
    settings::update_settings(&app, |s| s.word_highlight_style = parsed);
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({ "setting": "word_highlight_style", "value": style }),
    );
    Ok(())
}

/// Refuses a color outside the palette. Tells the open views, like the
/// style.
#[tauri::command]
#[specta::specta]
pub fn change_word_highlight_color_setting(app: AppHandle, color: String) -> Result<(), String> {
    let parsed = WordHighlightColor::from_setting_value(&color)?;
    settings::update_settings(&app, |s| s.word_highlight_color = parsed);
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({ "setting": "word_highlight_color", "value": color }),
    );
    Ok(())
}

/// Draws the highlight over the source app (macOS). Tells the open views,
/// so a read in progress follows the change.
#[tauri::command]
#[specta::specta]
pub fn change_in_place_highlight_setting(app: AppHandle, enabled: bool) -> Result<(), String> {
    settings::update_settings(&app, |s| s.in_place_highlight = enabled);
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({ "setting": "in_place_highlight", "value": enabled }),
    );
    Ok(())
}

#[cfg(test)]
mod play_pause_tests {
    use super::{play_pause_steps, KeyboardImplementation, PlayPauseSteps};

    const TAURI: KeyboardImplementation = KeyboardImplementation::Tauri;
    const HANDY: KeyboardImplementation = KeyboardImplementation::HandyKeys;

    fn key(
        shortcut: &str,
        implementation: KeyboardImplementation,
    ) -> (String, KeyboardImplementation) {
        (shortcut.to_string(), implementation)
    }

    #[test]
    fn a_read_takes_the_key_and_its_end_releases_it() {
        assert_eq!(
            play_pause_steps(None, true, Some("option+p"), TAURI),
            PlayPauseSteps {
                release: None,
                take: Some(key("option+p", TAURI))
            }
        );
        assert_eq!(
            play_pause_steps(
                Some(&key("option+p", TAURI)),
                false,
                Some("option+p"),
                TAURI
            ),
            PlayPauseSteps {
                release: Some(key("option+p", TAURI)),
                take: None
            }
        );
    }

    #[test]
    fn turning_it_off_during_a_read_releases_the_held_key() {
        let held = key("option+p", TAURI);
        assert_eq!(
            play_pause_steps(Some(&held), true, Some("disabled"), TAURI),
            PlayPauseSteps {
                release: Some(held.clone()),
                take: None
            }
        );
        // The read then ends with it still off: the key is already free.
        assert_eq!(
            play_pause_steps(None, false, Some("disabled"), TAURI),
            PlayPauseSteps {
                release: None,
                take: None
            }
        );
    }

    #[test]
    fn new_keys_during_a_read_swap_the_held_key() {
        let held = key("option+p", TAURI);
        assert_eq!(
            play_pause_steps(Some(&held), true, Some("option+k"), TAURI),
            PlayPauseSteps {
                release: Some(held),
                take: Some(key("option+k", TAURI))
            }
        );
    }

    #[test]
    fn the_held_key_is_released_with_the_implementation_that_took_it() {
        let held = key("option+p", TAURI);
        assert_eq!(
            play_pause_steps(Some(&held), true, Some("option+p"), HANDY),
            PlayPauseSteps {
                release: Some(held),
                take: Some(key("option+p", HANDY))
            }
        );
    }

    #[test]
    fn nothing_changes_when_it_already_holds_the_right_key() {
        let held = key("option+p", TAURI);
        assert_eq!(
            play_pause_steps(Some(&held), true, Some("option+p"), TAURI),
            PlayPauseSteps {
                release: None,
                take: None
            }
        );
        assert_eq!(
            play_pause_steps(None, true, None, TAURI),
            PlayPauseSteps {
                release: None,
                take: None
            }
        );
    }
}

#[cfg(test)]
mod binding_tests {
    use super::{shortcut_in_use, KeyboardImplementation, ShortcutBinding};
    use std::collections::HashMap;

    fn bindings(speak: &str, play_pause: &str) -> HashMap<String, ShortcutBinding> {
        [("speak", speak), ("play_pause", play_pause)]
            .into_iter()
            .map(|(id, current)| {
                (
                    id.to_string(),
                    ShortcutBinding {
                        id: id.to_string(),
                        name: id.to_string(),
                        description: String::new(),
                        default_binding: current.to_string(),
                        current_binding: current.to_string(),
                    },
                )
            })
            .collect()
    }

    const BOTH: [KeyboardImplementation; 2] = [
        KeyboardImplementation::Tauri,
        KeyboardImplementation::HandyKeys,
    ];

    #[test]
    fn another_action_cannot_take_a_shortcut_in_use() {
        let bindings = bindings("option+space", "disabled");
        for implementation in BOTH {
            assert!(shortcut_in_use(
                &bindings,
                "play_pause",
                "option+space",
                implementation
            ));
            // Spelled differently, still the same keys.
            assert!(shortcut_in_use(
                &bindings,
                "play_pause",
                "alt+Space",
                implementation
            ));
        }
    }

    #[test]
    fn a_binding_keeping_its_own_shortcut_is_no_conflict() {
        let bindings = bindings("option+space", "option+p");
        for implementation in BOTH {
            assert!(!shortcut_in_use(
                &bindings,
                "speak",
                "option+space",
                implementation
            ));
            assert!(!shortcut_in_use(
                &bindings,
                "play_pause",
                "option+p",
                implementation
            ));
        }
    }

    #[test]
    fn free_keys_and_turned_off_bindings_never_conflict() {
        let bindings = bindings("option+space", "disabled");
        for implementation in BOTH {
            assert!(!shortcut_in_use(
                &bindings,
                "play_pause",
                "ctrl+shift+k",
                implementation
            ));
            // Turning speak off must not clash with play/pause being off.
            assert!(!shortcut_in_use(
                &bindings,
                "speak",
                "disabled",
                implementation
            ));
        }
    }
}

#[cfg(test)]
mod language_setting_tests {
    use super::voice_fits;
    use crate::language::Lang;

    #[test]
    fn a_voice_must_be_of_its_slot_language() {
        assert!(voice_fits(None, Some(Lang::PtBr)));
        assert!(voice_fits(Some("pf_dora"), Some(Lang::PtBr)));
        assert!(!voice_fits(Some("af_heart"), Some(Lang::PtBr)));
        assert!(!voice_fits(Some("af_heart"), None));
        assert!(voice_fits(Some("custom"), Some(Lang::PtBr)));
    }
}
