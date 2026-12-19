use crate::managers::continuation::{SelectionRead, SelectionSource};
use crate::managers::tts::TTSManager;
use log::{debug, info};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;

const SHORTCUT_SETTLE_DELAY_MS: u64 = 40;

// Shortcut Action Trait
pub trait ShortcutAction: Send + Sync {
    fn start(&self, app: &AppHandle, binding_id: &str, shortcut_str: &str);
    fn stop(&self, app: &AppHandle, binding_id: &str, shortcut_str: &str);
}

// Play/Pause Action
struct PlayPauseAction;

impl ShortcutAction for PlayPauseAction {
    fn start(&self, app: &AppHandle, _binding_id: &str, _shortcut_str: &str) {
        if let Some(speech) = app.try_state::<Arc<TTSManager>>() {
            if let Ok(is_paused) = speech.toggle_pause() {
                if let Some(overlay_window) = app.get_webview_window("speaking_overlay") {
                    let _ = overlay_window.emit("tts-pause-state", is_paused);
                }
            }
        }
    }

    fn stop(&self, _app: &AppHandle, _binding_id: &str, _shortcut_str: &str) {
        // Nothing to do on key release
    }
}

// Test Action
struct TestAction;

impl ShortcutAction for TestAction {
    fn start(&self, app: &AppHandle, binding_id: &str, shortcut_str: &str) {
        info!(
            "Shortcut ID '{}': Started - {} (App: {})",
            binding_id,
            shortcut_str,
            app.package_info().name
        );
    }

    fn stop(&self, app: &AppHandle, binding_id: &str, shortcut_str: &str) {
        info!(
            "Shortcut ID '{}': Stopped - {} (App: {})",
            binding_id,
            shortcut_str,
            app.package_info().name
        );
    }
}

// Speak Action — reads selected text via macOS Accessibility API and speaks it with Kokoro TTS.
struct SpeakAction;

/// Serializes AX reads: a bounded read sets the process-wide AX timeout
/// for its focused-element lookup and restores the default afterwards.
#[cfg(target_os = "macos")]
static AX_READ_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Seconds left of an AX read's `limit` after `elapsed`, `None` once spent.
#[cfg(target_os = "macos")]
fn ax_budget_left(limit: std::time::Duration, elapsed: std::time::Duration) -> Option<f32> {
    let left = limit.checked_sub(elapsed)?;
    (left >= std::time::Duration::from_millis(1)).then_some(left.as_secs_f32())
}

/// Whether the focused element belongs to this app (its overlay or
/// windows): the continuation never reads its own text back.
#[cfg(target_os = "macos")]
fn is_own_pid(pid: i32) -> bool {
    u32::try_from(pid).is_ok_and(|pid| pid == std::process::id())
}

/// Only `kAXErrorNoValue` means the app answered that nothing is selected.
/// Any other error leaves the selection unknown: a timeout, accessibility
/// off, a failure, and `kAXErrorAttributeUnsupported` (an element that
/// cannot expose a selection says nothing about what is selected).
#[cfg(target_os = "macos")]
fn ax_error_read(err: i32) -> SelectionRead {
    const NO_VALUE: i32 = -25212;
    match err {
        NO_VALUE => SelectionRead::Empty,
        _ => SelectionRead::Unknown,
    }
}

/// Read the currently selected text using the macOS Accessibility API.
/// Does not touch the clipboard. Tells nothing selected (the app said so)
/// from no answer (a timeout, an error, accessibility unavailable). With
/// `limit` (the continuation), both AX queries share that time budget, the
/// read fails if the timeout cannot be set, and a selection in this app is
/// not read (unknown). Without it the system default timeout applies
/// (several seconds).
#[cfg(target_os = "macos")]
fn read_selected_text(limit: Option<std::time::Duration>) -> SelectionRead {
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr;

    type Ptr = *mut c_void;
    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> Ptr;
        fn AXUIElementCopyAttributeValue(element: Ptr, attribute: Ptr, value: *mut Ptr) -> i32;
        fn AXUIElementSetMessagingTimeout(element: Ptr, timeout_secs: f32) -> i32;
        fn AXUIElementGetPid(element: Ptr, pid: *mut i32) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: Ptr);
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: i64,
            encoding: u32,
            is_external: bool,
        ) -> Ptr;
        fn CFStringGetLength(s: Ptr) -> i64;
        fn CFStringGetCString(s: Ptr, buf: *mut c_char, buf_size: i64, encoding: u32) -> bool;
    }

    unsafe fn cf_str(bytes: &[u8]) -> Ptr {
        CFStringCreateWithBytes(ptr::null(), bytes.as_ptr(), bytes.len() as i64, UTF8, false)
    }

    unsafe fn cf_to_string(ptr: Ptr) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        let len = CFStringGetLength(ptr);
        let buf_size = len * 4 + 1; // worst-case UTF-8 bytes + NUL
        let mut buf = vec![0u8; buf_size as usize];
        let ok = CFStringGetCString(ptr, buf.as_mut_ptr() as *mut c_char, buf_size, UTF8);
        CFRelease(ptr);
        if !ok {
            return None;
        }
        CStr::from_ptr(buf.as_ptr() as *const c_char)
            .to_str()
            .ok()
            .map(str::to_owned)
    }

    let _ax_guard = AX_READ_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let started = std::time::Instant::now();

    unsafe {
        let system = AXUIElementCreateSystemWide();
        if system.is_null() {
            return SelectionRead::Unknown;
        }

        // The timeout set on the system-wide element is the process-wide
        // one: it bounds the focused-element lookup, and is reset to the
        // default (0) right after, under `AX_READ_LOCK`.
        if let Some(limit) = limit {
            if AXUIElementSetMessagingTimeout(system, limit.as_secs_f32()) != 0 {
                CFRelease(system);
                return SelectionRead::Unknown;
            }
        }
        let focused_attr = cf_str(b"AXFocusedUIElement");
        let mut focused: Ptr = ptr::null_mut();
        let err = AXUIElementCopyAttributeValue(system, focused_attr, &mut focused);
        CFRelease(focused_attr);
        if limit.is_some() {
            AXUIElementSetMessagingTimeout(system, 0.0);
        }
        CFRelease(system);
        if err != 0 {
            return ax_error_read(err);
        }
        if focused.is_null() {
            return SelectionRead::Empty;
        }

        if let Some(limit) = limit {
            let mut pid: i32 = 0;
            let own = AXUIElementGetPid(focused, &mut pid) == 0 && is_own_pid(pid);
            // What is left of the budget, on this element only.
            let set = ax_budget_left(limit, started.elapsed())
                .is_some_and(|left| AXUIElementSetMessagingTimeout(focused, left) == 0);
            if own || !set {
                CFRelease(focused);
                return SelectionRead::Unknown;
            }
        }

        let text_attr = cf_str(b"AXSelectedText");
        let mut value: Ptr = ptr::null_mut();
        let err = AXUIElementCopyAttributeValue(focused, text_attr, &mut value);
        CFRelease(text_attr);
        CFRelease(focused);
        if err != 0 {
            return ax_error_read(err);
        }
        if value.is_null() {
            return SelectionRead::Empty;
        }

        match cf_to_string(value) {
            Some(text) if !text.trim().is_empty() => SelectionRead::Text(text),
            Some(_) => SelectionRead::Empty,
            None => SelectionRead::Unknown,
        }
    }
}

/// What the speak shortcut read: the text to speak, and the clean
/// selection when the read was accepted, which a continuation compares
/// against (see `continuation::Baseline`).
pub struct ShortcutSelection {
    pub text: Option<String>,
    pub baseline: SelectionRead,
}

/// The selection for the speak shortcut: a clean read first where there is
/// one, then the copy fallback. The clean read is also the read's
/// baseline: taken right here, it cannot see a selection made later.
#[cfg(target_os = "macos")]
pub fn selection_for_shortcut(
    source: &Arc<dyn SelectionSource>,
    _continuing: bool,
) -> ShortcutSelection {
    // Retry AX selection reads because some apps only expose selection once the
    // shortcut state has settled.
    let mut baseline = SelectionRead::Unknown;
    for delay_ms in [0_u64, 40, 90] {
        if delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        match source.shortcut_clean_selection() {
            SelectionRead::Text(text) => {
                return ShortcutSelection {
                    text: Some(text.clone()),
                    baseline: SelectionRead::Text(text),
                }
            }
            read => baseline = read,
        }
    }
    ShortcutSelection {
        text: source.clipboard_selection(),
        baseline,
    }
}

/// How long the Cmd+C fallback waits for the app to put the copied
/// selection on the clipboard.
#[cfg(target_os = "macos")]
const COPY_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(300);

/// The general pasteboard's change count, which macOS increments on every
/// clipboard write.
#[cfg(target_os = "macos")]
fn clipboard_change_count() -> isize {
    objc2_app_kit::NSPasteboard::generalPasteboard().changeCount()
}

/// Held for a whole copy fallback, from reading the clipboard before the
/// copy to putting it back. A shortcut stopped and pressed again starts a
/// second read while the first may still be polling, and without the lock
/// the first could take the second's copy, restore its old clipboard, and
/// hand the second that old text as the selection.
static COPY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `copy` as the only clipboard copy fallback in flight.
fn with_copy_lock<T>(copy: impl FnOnce() -> T) -> T {
    let _guard = COPY_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    copy()
}

/// Fallback: send Cmd+C and read the clipboard once its change count moves.
/// Nothing is written before the copy, so a copy that fails leaves the
/// clipboard as it was. When the copy changed the clipboard, the previous
/// text is put back, or the clipboard is cleared if it held no text.
#[cfg(target_os = "macos")]
fn copy_selection_with_cmd_c(app: &AppHandle) -> Option<String> {
    with_copy_lock(|| copy_selection_with_cmd_c_locked(app))
}

/// The app in front, which receives the Cmd+C.
#[cfg(target_os = "macos")]
fn frontmost_app() -> Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> {
    objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()
}

#[cfg(target_os = "macos")]
fn copy_selection_with_cmd_c_locked(app: &AppHandle) -> Option<String> {
    let clipboard = app.clipboard();
    let previous = clipboard.read_text().ok();
    let copied_from = frontmost_app();
    copy_by_change_count(
        COPY_TIMEOUT,
        clipboard_change_count,
        || frontmost_app() == copied_from,
        || {
            use crate::input::{send_copy_ctrl_c, EnigoState};
            let Some(enigo_state) = app.try_state::<EnigoState>() else {
                return false;
            };
            let Ok(mut enigo) = enigo_state.0.lock() else {
                return false;
            };
            send_copy_ctrl_c(&mut enigo).is_ok()
        },
        || clipboard.read_text().ok(),
        || {
            // With no text before the copy, the copied selection must not
            // stay behind for the next paste.
            let _ = match previous {
                Some(previous) => clipboard.write_text(previous),
                None => clipboard.clear(),
            };
        },
    )
}

/// The copy fallback's logic, apart from the clipboard: records the change
/// count, sends the copy, then polls until the count moves and the clipboard
/// holds text (apps often clear the clipboard before writing to it), or
/// `timeout` passes.
///
/// A clipboard change is taken as the copy's only while the app that got
/// the keystroke stays in front (`same_app`). Once another app comes to the
/// front, a change may be the user copying there, so the fallback stops
/// without reading or restoring. `restore` runs only when the count moved
/// and is still the last one seen, so a copy that changed nothing is left
/// alone (including when the keystroke reports an error) and a newer write
/// is never overwritten with the old clipboard.
#[cfg(any(target_os = "macos", test))]
fn copy_by_change_count(
    timeout: std::time::Duration,
    mut change_count: impl FnMut() -> isize,
    mut same_app: impl FnMut() -> bool,
    send_copy: impl FnOnce() -> bool,
    mut read_text: impl FnMut() -> Option<String>,
    restore: impl FnOnce(),
) -> Option<String> {
    let before = change_count();
    if !send_copy() {
        // The keystroke can fail after C was already pressed (releasing
        // Command), so the app may have copied anyway.
        if same_app() && change_count() != before {
            restore();
        }
        return None;
    }
    let mut seen = before;
    let mut left = false;
    let copied = poll_until(timeout, || {
        if !same_app() {
            left = true;
            return Some(None);
        }
        let now = change_count();
        if now == before {
            return None;
        }
        seen = now;
        let text = read_text()?;
        let text = text.trim();
        (!text.is_empty()).then(|| Some(text.to_string()))
    })
    .flatten();
    if left {
        return None;
    }
    if seen != before && change_count() == seen {
        restore();
    }
    copied
}

/// Calls `f` every 10 ms until it returns `Some`, or returns `None` once
/// `timeout` has passed.
#[cfg(any(target_os = "macos", test))]
fn poll_until<T>(timeout: std::time::Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if let Some(value) = f() {
            return Some(value);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Text put on the clipboard before the copy keystroke, to tell whether the
/// copy produced anything. Clipboard history apps can keep it, so it names the
/// app.
#[cfg(not(target_os = "macos"))]
fn selection_probe(millis: u128) -> String {
    format!("__FAZER_AI_READER_SELECTION_PROBE_{millis}__")
}

/// Returns the copied text, or `None` if the copy left the probe sentinel (or nothing) behind.
#[cfg(not(target_os = "macos"))]
fn copied_text_from_probe(copied_text: Option<String>, sentinel: &str) -> Option<String> {
    let copied = copied_text?.trim().to_string();
    if copied.is_empty() || copied == sentinel {
        None
    } else {
        Some(copied)
    }
}

/// On Wayland, enigo's synthetic Ctrl+C only reaches XWayland windows, so native
/// Wayland apps never copy. Fall back to the PRIMARY selection, which Wayland apps
/// update whenever the user highlights text.
#[cfg(not(target_os = "macos"))]
fn prefer_copied_then_primary(
    copied: Option<String>,
    read_primary: impl FnOnce() -> Option<String>,
) -> Option<String> {
    copied.or_else(|| {
        read_primary()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
    })
}

/// PRIMARY keeps its last value after text is deselected, so it is only used where
/// Ctrl+C cannot work. On X11 a failed Ctrl+C really means nothing is selected.
#[cfg(target_os = "linux")]
fn is_wayland_session(wayland_display: Option<&str>, session_type: Option<&str>) -> bool {
    wayland_display.is_some_and(|display| !display.is_empty())
        || session_type.is_some_and(|kind| kind.eq_ignore_ascii_case("wayland"))
}

#[cfg(target_os = "linux")]
fn read_primary_selection() -> Option<String> {
    use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind};

    let wayland_display = std::env::var("WAYLAND_DISPLAY").ok();
    let session_type = std::env::var("XDG_SESSION_TYPE").ok();
    if !is_wayland_session(wayland_display.as_deref(), session_type.as_deref()) {
        return None;
    }

    let mut clipboard = Clipboard::new().ok()?;
    clipboard
        .get()
        .clipboard(LinuxClipboardKind::Primary)
        .text()
        .ok()
}

/// The PRIMARY selection on X11 and Wayland alike, for the continuation,
/// which never copies. Unlike the shortcut's fallback it is read on X11 too:
/// there the copy is what the shortcut tries first.
#[cfg(target_os = "linux")]
fn read_primary_selection_any_session() -> SelectionRead {
    use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind};

    let Ok(mut clipboard) = Clipboard::new() else {
        return SelectionRead::Unknown;
    };
    primary_read(
        clipboard
            .get()
            .clipboard(LinuxClipboardKind::Primary)
            .text(),
    )
}

/// Only a PRIMARY that answers with blank text is nothing selected. Any
/// error leaves the selection unknown, `ContentNotAvailable` included:
/// arboard also returns it when the owner of a selection offers no text
/// format, so it does not confirm that nothing is selected.
#[cfg(target_os = "linux")]
fn primary_read(text: Result<String, arboard::Error>) -> SelectionRead {
    match text {
        Ok(text) if !text.trim().is_empty() => SelectionRead::Text(text),
        Ok(_) => SelectionRead::Empty,
        Err(_) => SelectionRead::Unknown,
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_primary_selection() -> Option<String> {
    None
}

/// The selection for the speak shortcut: the copy first (and on Wayland
/// the PRIMARY selection). With `continuing` (the continuation is on), the
/// baseline is a clean read taken first, as the read is accepted, bounded
/// by the continuation's deadline (unknown if the app does not answer in
/// time).
#[cfg(not(target_os = "macos"))]
pub fn selection_for_shortcut(
    source: &Arc<dyn SelectionSource>,
    continuing: bool,
) -> ShortcutSelection {
    let baseline = if continuing && clean_selection_supported() {
        crate::managers::continuation::snapshot(
            source,
            crate::managers::continuation::SELECTION_READ_DEADLINE,
        )
    } else {
        SelectionRead::Unknown
    };
    let copied = source.clipboard_selection();
    if copied.is_none() {
        debug!("Ctrl+C produced no selection; trying the PRIMARY selection");
    }
    ShortcutSelection {
        text: prefer_copied_then_primary(copied, read_primary_selection),
        baseline,
    }
}

/// Whether this platform can read the selection without the clipboard
/// (what the continuation needs). Windows has no such read here: UI
/// Automation's TextPattern would need new bindings, so the continuation
/// is off there.
pub fn clean_selection_supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "linux"))
}

/// Budget the continuation gives the focused app to answer both AX queries
/// (under the selection read's own deadline).
#[cfg(target_os = "macos")]
const CONTINUATION_AX_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(250);

/// The selection of the app in front.
pub struct PlatformSelection {
    app: AppHandle,
}

impl PlatformSelection {
    pub fn new(app: &AppHandle) -> Self {
        Self { app: app.clone() }
    }
}

impl SelectionSource for PlatformSelection {
    fn clean_selection(&self) -> SelectionRead {
        #[cfg(target_os = "macos")]
        {
            read_selected_text(Some(CONTINUATION_AX_TIMEOUT))
        }
        #[cfg(target_os = "linux")]
        {
            read_primary_selection_any_session()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            SelectionRead::Unknown
        }
    }

    #[cfg(target_os = "macos")]
    fn shortcut_clean_selection(&self) -> SelectionRead {
        read_selected_text(None)
    }

    fn clipboard_selection(&self) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            copy_selection_with_cmd_c(&self.app)
        }
        #[cfg(not(target_os = "macos"))]
        {
            copy_selection_with_ctrl_c(&self.app)
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn copy_selection_with_ctrl_c(app: &AppHandle) -> Option<String> {
    with_copy_lock(|| copy_selection_with_ctrl_c_locked(app))
}

#[cfg(not(target_os = "macos"))]
fn copy_selection_with_ctrl_c_locked(app: &AppHandle) -> Option<String> {
    let clipboard = app.clipboard();
    let previous_clipboard = clipboard.read_text().ok();
    let restore_clipboard = |value: Option<String>| {
        let restore_value = value.unwrap_or_default();
        let _ = clipboard.write_text(restore_value);
    };

    // Use a sentinel so we can reliably tell whether copy actually produced text.
    let sentinel = selection_probe(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_millis())
            .unwrap_or_default(),
    );
    let _ = clipboard.write_text(&sentinel);

    {
        use crate::input::{send_copy_ctrl_c, EnigoState};
        let enigo_state = app.try_state::<EnigoState>()?;
        let mut enigo = enigo_state.0.lock().ok()?;
        if send_copy_ctrl_c(&mut enigo).is_err() {
            restore_clipboard(previous_clipboard);
            return None;
        }
    }

    std::thread::sleep(std::time::Duration::from_millis(120));
    let copied_text = clipboard.read_text().ok();

    restore_clipboard(previous_clipboard);

    copied_text_from_probe(copied_text, &sentinel)
}

impl ShortcutAction for SpeakAction {
    fn start(&self, app: &AppHandle, _binding_id: &str, _shortcut_str: &str) {
        let speech = Arc::clone(&app.state::<Arc<TTSManager>>());
        let Some(request_id) = speech.begin_request_or_toggle_stop() else {
            return;
        };

        speech.initiate_model_load();
        let app_handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(SHORTCUT_SETTLE_DELAY_MS));

            let source: Arc<dyn SelectionSource> = Arc::new(PlatformSelection::new(&app_handle));
            let continuing = crate::settings::get_settings(&app_handle).tts_continue_with_selection;
            let selection = selection_for_shortcut(&source, continuing);
            match selection.text {
                Some(text) => {
                    // Show overlay only after grabbing text — showing it before
                    // the copy causes WM_ACTIVATE to steal focus from the source
                    // app on Windows, so the injected Ctrl+C lands in the overlay
                    // instead of the text the user had selected. Checked and
                    // shown under the request lock, so a stop wins.
                    if !speech.show_processing_if_active(request_id) {
                        return;
                    }
                    debug!("Speaking {} chars via TTS", text.len());
                    speech.speak(text, request_id, selection.baseline);
                }
                None => {
                    if !speech.stop_if_request_active(request_id) {
                        return;
                    }
                    debug!("No selected text found for TTS hotkey");
                    let _ = app_handle.emit("tts-no-selection", ());
                }
            }
        });
    }

    fn stop(&self, _app: &AppHandle, _binding_id: &str, _shortcut_str: &str) {
        // Nothing to do on key release — playback continues until interrupted by another press or cancel.
    }
}

pub static ACTION_MAP: Lazy<HashMap<String, Arc<dyn ShortcutAction>>> = Lazy::new(|| {
    let mut map = HashMap::new();
    map.insert(
        "speak".to_string(),
        Arc::new(SpeakAction) as Arc<dyn ShortcutAction>,
    );
    map.insert(
        "play_pause".to_string(),
        Arc::new(PlayPauseAction) as Arc<dyn ShortcutAction>,
    );
    map.insert(
        "test".to_string(),
        Arc::new(TestAction) as Arc<dyn ShortcutAction>,
    );
    map
});

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_primary_without_text_is_an_empty_selection() {
        use super::primary_read;
        use crate::managers::continuation::SelectionRead;
        assert_eq!(
            primary_read(Ok("texto".into())),
            SelectionRead::Text("texto".into())
        );
        assert_eq!(primary_read(Ok("  ".into())), SelectionRead::Empty);
        // Also what a selection without a text format gives.
        assert_eq!(
            primary_read(Err(arboard::Error::ContentNotAvailable)),
            SelectionRead::Unknown
        );
        assert_eq!(
            primary_read(Err(arboard::Error::ClipboardOccupied)),
            SelectionRead::Unknown
        );
    }

    use super::{copied_text_from_probe, prefer_copied_then_primary};

    #[test]
    fn probe_rejects_unchanged_sentinel_and_blank_text() {
        assert_eq!(
            copied_text_from_probe(Some("__probe__".into()), "__probe__"),
            None
        );
        assert_eq!(
            copied_text_from_probe(Some("  \n ".into()), "__probe__"),
            None
        );
        assert_eq!(copied_text_from_probe(None, "__probe__"), None);
        assert_eq!(
            copied_text_from_probe(Some("  hello world \n".into()), "__probe__"),
            Some("hello world".into())
        );
    }

    #[test]
    fn copied_text_wins_without_reading_primary() {
        let selection = prefer_copied_then_primary(Some("copied".into()), || {
            panic!("PRIMARY must not be read when Ctrl+C worked")
        });
        assert_eq!(selection, Some("copied".into()));
    }

    #[test]
    fn falls_back_to_primary_selection_when_copy_fails() {
        let selection = prefer_copied_then_primary(None, || Some("  highlighted text \n".into()));
        assert_eq!(selection, Some("highlighted text".into()));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn primary_fallback_is_wayland_only() {
        use super::is_wayland_session;
        assert!(is_wayland_session(Some("wayland-1"), None));
        assert!(is_wayland_session(None, Some("wayland")));
        assert!(!is_wayland_session(None, Some("x11")));
        assert!(!is_wayland_session(Some(""), None));
        assert!(!is_wayland_session(None, None));
    }

    #[test]
    fn empty_primary_selection_is_no_selection() {
        assert_eq!(
            prefer_copied_then_primary(None, || Some("   ".into())),
            None
        );
        assert_eq!(prefer_copied_then_primary(None, || None), None);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    #[test]
    fn only_an_answer_of_no_value_is_an_empty_selection() {
        use super::ax_error_read;
        use crate::managers::continuation::SelectionRead;
        // No value: the app answered that nothing is selected.
        assert_eq!(ax_error_read(-25212), SelectionRead::Empty);
        // Attribute unsupported, cannot complete (a timeout), API
        // disabled, failure: unknown.
        for err in [-25205, -25204, -25211, -25200, -25202] {
            assert_eq!(ax_error_read(err), SelectionRead::Unknown, "{err}");
        }
    }

    use super::{ax_budget_left, is_own_pid};
    use std::time::Duration;

    #[test]
    fn ax_budget_discounts_the_time_already_spent() {
        let limit = Duration::from_millis(250);
        let left = ax_budget_left(limit, Duration::from_millis(100)).unwrap();
        assert!((left - 0.15).abs() < 1e-3, "{left}");
        assert_eq!(ax_budget_left(limit, Duration::from_millis(250)), None);
        assert_eq!(ax_budget_left(limit, Duration::from_millis(400)), None);
    }

    #[test]
    fn the_app_recognizes_its_own_selection() {
        assert!(is_own_pid(std::process::id() as i32));
        assert!(!is_own_pid(1));
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod probe_tests {
    /// The probe sits on the clipboard for a moment, so clipboard history
    /// apps keep it: it must carry the app's name, not Parrot's.
    #[test]
    fn selection_probe_names_the_app_not_parrot() {
        let probe = super::selection_probe(1234);
        assert_eq!(probe, "__FAZER_AI_READER_SELECTION_PROBE_1234__");
        assert!(!probe.to_lowercase().contains("parrot"));
    }
}

#[cfg(test)]
mod copy_fallback_tests {
    use super::{copy_by_change_count, poll_until, with_copy_lock};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    #[test]
    fn poll_until_returns_the_first_value() {
        let mut calls = 0;
        let value = poll_until(Duration::from_millis(500), || {
            calls += 1;
            (calls == 3).then_some("text")
        });
        assert_eq!(value, Some("text"));
        assert_eq!(calls, 3);
    }

    #[test]
    fn a_copy_that_changes_the_clipboard_is_read_and_restored() {
        let count = Cell::new(7);
        let reads = Cell::new(0);
        let restored = Cell::new(false);
        let copied = copy_by_change_count(
            Duration::from_millis(500),
            || count.get(),
            || true,
            || {
                count.set(count.get() + 1);
                true
            },
            || {
                reads.set(reads.get() + 1);
                // The app cleared the clipboard first: no text yet.
                (reads.get() > 1).then(|| "  selected text \n".to_string())
            },
            || restored.set(true),
        );
        assert_eq!(copied, Some("selected text".into()));
        assert_eq!(reads.get(), 2);
        assert!(restored.get());
    }

    #[test]
    fn a_copy_that_changes_nothing_times_out_without_restoring() {
        let timeout = Duration::from_millis(60);
        let started = Instant::now();
        let restored = Cell::new(false);
        let copied = copy_by_change_count(
            timeout,
            || 7,
            || true,
            || true,
            || panic!("the clipboard must not be read when its count did not move"),
            || restored.set(true),
        );
        assert_eq!(copied, None);
        assert!(started.elapsed() >= timeout);
        assert!(!restored.get());
    }

    #[test]
    fn a_change_without_text_times_out_and_still_restores() {
        let count = Cell::new(7);
        let restored = Cell::new(false);
        let copied = copy_by_change_count(
            Duration::from_millis(60),
            || count.get(),
            || true,
            || {
                count.set(8);
                true
            },
            || Some("   ".into()),
            || restored.set(true),
        );
        assert_eq!(copied, None);
        assert!(restored.get());
    }

    #[test]
    fn a_copy_keystroke_that_fails_does_not_wait_or_restore() {
        let started = Instant::now();
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || 7,
            || true,
            || false,
            || panic!("nothing to read when the copy was never sent"),
            || panic!("nothing to restore when the copy was never sent"),
        );
        assert_eq!(copied, None);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_failed_keystroke_that_still_copied_restores_without_reading() {
        let count = Cell::new(7);
        let restored = Cell::new(false);
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || count.get(),
            || true,
            || {
                // C went through, then releasing Command failed.
                count.set(8);
                false
            },
            || panic!("a failed keystroke is not read"),
            || restored.set(true),
        );
        assert_eq!(copied, None);
        assert!(restored.get());
    }

    /// A second copy waits until the first has restored the clipboard, so
    /// the two never run at the same time.
    #[test]
    fn copy_fallbacks_never_overlap() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let inside = Arc::new(AtomicUsize::new(0));
        let overlapped = Arc::new(AtomicUsize::new(0));
        let workers: Vec<_> = (0..4)
            .map(|_| {
                let inside = Arc::clone(&inside);
                let overlapped = Arc::clone(&overlapped);
                std::thread::spawn(move || {
                    with_copy_lock(|| {
                        if inside.fetch_add(1, Ordering::SeqCst) > 0 {
                            overlapped.fetch_add(1, Ordering::SeqCst);
                        }
                        std::thread::sleep(Duration::from_millis(30));
                        inside.fetch_sub(1, Ordering::SeqCst);
                    })
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        assert_eq!(overlapped.load(Ordering::SeqCst), 0);
    }

    /// Another app came to the front while the copy was pending: a change
    /// then may be the user copying there, so it is neither read nor
    /// overwritten.
    #[test]
    fn a_change_after_the_app_lost_focus_is_neither_read_nor_restored() {
        let count = Cell::new(7);
        let checks = Cell::new(0);
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || count.get(),
            || {
                checks.set(checks.get() + 1);
                if checks.get() < 3 {
                    return true;
                }
                // The user switched apps and copied there.
                count.set(8);
                false
            },
            || true,
            || panic!("a change once another app is in front is not read"),
            || panic!("a change once another app is in front is not restored"),
        );
        assert_eq!(copied, None);
        assert_eq!(count.get(), 8);
    }

    /// A focus change stops the wait at once, without waiting out the
    /// timeout.
    #[test]
    fn losing_focus_stops_the_wait() {
        let started = Instant::now();
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || 7,
            || false,
            || true,
            || panic!("nothing is read once another app is in front"),
            || panic!("nothing is restored once another app is in front"),
        );
        assert_eq!(copied, None);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    /// A keystroke that failed while another app came to the front restores
    /// nothing, since the change may be the user's.
    #[test]
    fn a_failed_keystroke_after_focus_moved_restores_nothing() {
        let count = Cell::new(7);
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || count.get(),
            || false,
            || {
                count.set(9);
                false
            },
            || panic!("a failed keystroke is not read"),
            || panic!("nothing is restored once another app is in front"),
        );
        assert_eq!(copied, None);
    }

    /// The clipboard changed again after the copy was read: that newer
    /// write is kept, not overwritten with the old clipboard.
    #[test]
    fn a_newer_write_after_the_copy_is_not_overwritten() {
        let count = Cell::new(7);
        let restored = Cell::new(false);
        let copied = copy_by_change_count(
            Duration::from_secs(5),
            || count.get(),
            || true,
            || {
                count.set(8);
                true
            },
            || {
                let text = Some("selected text".to_string());
                count.set(9);
                text
            },
            || restored.set(true),
        );
        assert_eq!(copied, Some("selected text".into()));
        assert!(!restored.get());
    }
}
