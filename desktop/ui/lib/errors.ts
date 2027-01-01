import type { AppError } from "@/desktop/bindings.gen";
import i18n from "./i18n";

// What a command throws: an AppError from ours, a plain text from Tauri itself.
export function toAppError(thrown: unknown): AppError {
  if (typeof thrown === "object" && thrown !== null && "code" in thrown) {
    return thrown as AppError;
  }
  return { code: "unknown", params: {} };
}

// The sentence for a code of Rust. A code with no sentence is a bug, and still says something.
export function errorText({ code, params }: AppError): string {
  const { t } = i18n;
  switch (code) {
    case "settings_changed":
      return t(
        "desktop.errors.settingsChanged",
        "Nothing was saved because this setting changed in two places at once. Try again.",
      );
    case "settings_invalid":
      return t(
        "desktop.errors.settingsInvalid",
        "Invalid value. Choose another one.",
      );
    case "settings_not_saved":
      return t(
        "desktop.errors.settingsNotSaved",
        "Couldn't save settings. Check your disk space.",
      );
    case "nothing_selected":
    case "no_selection":
      return t(
        "desktop.errors.noSelection",
        "No text is selected, or the app won't let audie read the selection.",
      );
    case "not_allowed":
      return t(
        "desktop.errors.notAllowed",
        "audie needs permission. Allow access in your system settings.",
      );
    case "screen_not_allowed":
      return t(
        "desktop.errors.screenNotAllowed",
        "audie needs permission to read text in images. See the steps in Reading.",
      );
    case "screen_refused":
    case "screen_refused_shared":
      return t(
        "desktop.errors.screenRefused",
        "audie doesn't have permission to see your screen.",
      );
    case "no_text_in_picture":
      return t(
        "desktop.errors.noTextInPicture",
        "No text found. Zoom in and try again.",
      );
    case "no_picture_language":
      return t(
        "desktop.errors.noPictureLanguage",
        "Windows can't read text in this language yet. Add it in Settings, Time & language.",
      );
    case "picture_model_missing":
      return t(
        "desktop.errors.pictureModelMissing",
        "The model is in Reading, under Text in images.",
      );
    case "protected_field":
      return t(
        "desktop.errors.protectedField",
        "audie never reads or types in password fields.",
      );
    case "model_missing":
      return t(
        "desktop.errors.modelMissing",
        "The voice or speech recognition is missing. Download it in settings.",
      );
    case "update_check_failed":
      return t(
        "desktop.errors.updateCheckFailed",
        "Couldn't check for updates. Check your internet connection.",
      );
    case "update_failed":
      return t(
        "desktop.errors.updateFailed",
        "The update failed. You can keep using the current version.",
      );
    case "model_damaged":
      return t(
        "desktop.errors.modelDamaged",
        "A file is damaged. Download it again.",
      );
    case "unsupported_language":
      return t(
        "desktop.errors.noVoice",
        "No voice installed for this language. Download one in settings.",
      );
    case "processor_too_old":
      return t(
        "desktop.errors.processorTooOld",
        "This processor is too old for Dictation.",
      );
    case "intel_on_apple":
      return t(
        "desktop.errors.intelOnApple",
        "To dictate on this Mac, download the Apple silicon version of audie.",
      );
    case "model_not_loaded":
    case "engine_failed":
    case "engine_stopped":
      return t(
        "desktop.errors.engineFailed",
        "The voice or Dictation stopped working. Try again.",
      );
    case "unknown_voice":
      return t(
        "desktop.errors.unknownVoice",
        "This voice is no longer installed. Choose another one.",
      );
    case "app_not_answering":
      return t(
        "desktop.errors.appNotAnswering",
        "The app with your text didn't respond. Try again.",
      );
    case "no_audio_device":
      return t(
        "desktop.errors.noDevice",
        "No speaker, headphones or microphone found. Check the connection.",
      );
    case "audio_device_busy":
      return t(
        "desktop.errors.deviceBusy",
        "Another app is using the audio device. Close it and try again.",
      );
    case "audio_device_not_answering":
    case "audio_failed":
      return t(
        "desktop.errors.audioFailed",
        "Your computer's audio didn't respond. Try again.",
      );
    case "microphone_denied":
    case "microphone_not_asked":
      return t(
        "desktop.errors.microphoneDenied",
        "Microphone access denied. Allow access in your system settings.",
      );
    case "microphone_lost":
    case "microphone_stalled":
    case "microphone_no_sound":
      return t(
        "desktop.errors.microphoneSilent",
        "No sound from your microphone. Check that it's connected and isn't muted.",
      );
    case "recording_failed":
    case "recording_lost":
    case "transcript_lost":
      return t(
        "desktop.errors.recordingLost",
        "The recording was lost. Dictate again.",
      );
    case "disk_full":
      return t(
        "desktop.errors.diskFull",
        "Your disk is full. Free up space and try again.",
      );
    case "disk_failed":
      return t(
        "desktop.errors.diskFailed",
        "Couldn't save to disk. Try again.",
      );
    case "download_connection":
    case "download_stalled":
      return t(
        "desktop.errors.downloadStopped",
        "Download interrupted. Check your internet connection and try again.",
      );
    case "download_refused":
    case "download_wrong_content":
      return t(
        "desktop.errors.downloadRefused",
        "The server didn't send the file. Try again later.",
      );
    case "model_busy":
      return t(
        "desktop.errors.modelBusy",
        "The voice or Dictation is in use. Wait a moment and try again.",
      );
    case "history_failed":
    case "history_damaged":
      return t(
        "desktop.errors.historyFailed",
        "Couldn't open your history. Try again.",
      );
    case "assistant_not_set_up":
      return t(
        "desktop.errors.assistantNotSetUp",
        "AI isn't set up. Under Advanced, choose a service and a model.",
      );
    case "assistant_bad_address":
      return t(
        "desktop.errors.assistantBadAddress",
        "Invalid address. Use the format https://api.example.com/v1.",
      );
    case "assistant_key_in_the_open":
      return t(
        "desktop.errors.assistantKeyInTheOpen",
        "To protect your key, use an address that starts with https://.",
      );
    case "assistant_unreachable":
      return t(
        "desktop.errors.assistantUnreachable",
        "The service didn't respond. Check your internet connection and the service address.",
      );
    case "assistant_too_slow":
      return t(
        "desktop.errors.assistantTooSlow",
        "AI took too long to respond. Try again.",
      );
    case "assistant_bad_key":
      return t(
        "desktop.errors.assistantBadKey",
        "The service rejected your key. Check it or create a new one.",
      );
    case "assistant_no_such_model":
      return t(
        "desktop.errors.assistantNoSuchModel",
        "Model not found. Check the model name and service address.",
      );
    case "assistant_no_credit":
      return t(
        "desktop.errors.assistantNoCredit",
        "You're out of credit or sent too many requests. Check your balance or try later.",
      );
    case "assistant_refused":
      return t(
        "desktop.errors.assistantRefused",
        "The service declined the request.",
      );
    case "assistant_strange_answer":
      return t(
        "desktop.errors.assistantStrangeAnswer",
        "AI didn't return the revised text. Try another model.",
      );
    case "keychain_failed":
      return t(
        "desktop.errors.keychainFailed",
        "Couldn't open the password vault where your service key is stored.",
      );
    case "history_sound_gone":
      return t(
        "desktop.errors.historySoundGone",
        "This audio was deleted from your computer.",
      );
    case "dictating":
      return t(
        "desktop.errors.dictating",
        "Finish dictating before playing audio from your history.",
      );
    case "file_unreadable":
      return t(
        "desktop.errors.fileUnreadable",
        "Couldn't open the file. It may have been moved or deleted.",
      );
    case "file_unsupported":
      return t(
        "desktop.errors.fileUnsupported",
        "Unsupported file format. Choose another format.",
      );
    case "file_no_sound":
      return t(
        "desktop.errors.fileNoSound",
        "This file has no audio. Choose another one.",
      );
    case "file_cut_short":
      return t(
        "desktop.errors.fileCutShort",
        "The file is incomplete or damaged. The partial transcript is in your history.",
      );
    case "file_no_speech":
      return t("desktop.errors.fileNoSpeech", "No speech found in the file.");
    case "feedback_refused":
      return t(
        "desktop.errors.feedbackRefused",
        "Message rejected. Update audie and try again.",
      );
    case "offline":
      return t(
        "desktop.errors.offline",
        "You're offline. Check your connection and try again.",
      );
    case "unsupported":
      return t(
        "desktop.errors.unsupported",
        "This feature isn't available on your system yet.",
      );
    default:
      console.error("an error with no text", code, params);
      return t("desktop.errors.unknown", "Something went wrong. Try again.");
  }
}
