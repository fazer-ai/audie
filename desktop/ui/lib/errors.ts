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
        "The settings changed at the same time. Try again.",
      );
    case "settings_invalid":
      return t("desktop.errors.settingsInvalid", "This value is not accepted.");
    case "settings_not_saved":
      return t(
        "desktop.errors.settingsNotSaved",
        "Could not save the settings. Check if the disk is full.",
      );
    case "nothing_selected":
    case "no_selection":
      return t(
        "desktop.errors.noSelection",
        "No text is selected, or the app does not let audie see it.",
      );
    case "not_allowed":
      return t(
        "desktop.errors.notAllowed",
        "The system has not allowed audie to do this.",
      );
    case "screen_not_allowed":
      return t(
        "desktop.errors.screenNotAllowed",
        "audie needs permission to read your screen. Go to Reading in audie and follow the instructions.",
      );
    case "no_text_in_picture":
      return t(
        "desktop.errors.noTextInPicture",
        "audie couldn’t find any text in the area you chose. Try zooming in and selecting it again.",
      );
    case "protected_field":
      return t(
        "desktop.errors.protectedField",
        "This is a password field, and audie stays out of it.",
      );
    case "model_missing":
      return t(
        "desktop.errors.modelMissing",
        "The model is not on this computer. Download it in the settings.",
      );
    case "update_check_failed":
      return t(
        "desktop.errors.updateCheckFailed",
        "Could not look for a new version. Check your connection.",
      );
    case "update_failed":
      return t(
        "desktop.errors.updateFailed",
        "The new version was not installed. Yours still works.",
      );
    case "model_damaged":
      return t(
        "desktop.errors.modelDamaged",
        "A file of this model is damaged. Download it again.",
      );
    case "unsupported_language":
      return t(
        "desktop.errors.noVoice",
        "There is no voice for the language of this text.",
      );
    case "processor_too_old":
      return t(
        "desktop.errors.processorTooOld",
        "The processor of this computer is too old for dictation.",
      );
    case "intel_on_apple":
      return t(
        "desktop.errors.intelOnApple",
        "Dictation needs the version of audie for Apple chips.",
      );
    case "model_not_loaded":
    case "engine_failed":
    case "engine_stopped":
      return t(
        "desktop.errors.engineFailed",
        "The model stopped working. Try again.",
      );
    case "unknown_voice":
      return t(
        "desktop.errors.unknownVoice",
        "The chosen voice is no longer on this computer. Choose another one.",
      );
    case "app_not_answering":
      return t(
        "desktop.errors.appNotAnswering",
        "The app with the text did not answer. Try again.",
      );
    case "no_audio_device":
      return t("desktop.errors.noDevice", "No sound device was found.");
    case "audio_device_busy":
      return t(
        "desktop.errors.deviceBusy",
        "Another app is using the sound device.",
      );
    case "audio_device_not_answering":
    case "audio_failed":
      return t(
        "desktop.errors.audioFailed",
        "The sound system did not answer. Try again.",
      );
    case "microphone_denied":
    case "microphone_not_asked":
      return t(
        "desktop.errors.microphoneDenied",
        "The system has not allowed audie to use the microphone.",
      );
    case "microphone_lost":
    case "microphone_stalled":
    case "microphone_no_sound":
      return t(
        "desktop.errors.microphoneSilent",
        "The microphone sent no sound. Check if it is connected and not muted.",
      );
    case "recording_failed":
    case "recording_lost":
    case "transcript_lost":
      return t(
        "desktop.errors.recordingLost",
        "The recording was lost. Try again.",
      );
    case "disk_full":
      return t(
        "desktop.errors.diskFull",
        "There is not enough space on the disk.",
      );
    case "disk_failed":
      return t("desktop.errors.diskFailed", "Could not write to the disk.");
    case "download_connection":
    case "download_stalled":
      return t(
        "desktop.errors.downloadStopped",
        "The download stopped. Check the internet and try again.",
      );
    case "download_refused":
    case "download_wrong_content":
      return t(
        "desktop.errors.downloadRefused",
        "The server did not send the model. Try again later.",
      );
    case "model_busy":
      return t(
        "desktop.errors.modelBusy",
        "This model is in use. Try again in a moment.",
      );
    case "history_failed":
    case "history_damaged":
      return t("desktop.errors.historyFailed", "Could not open the history.");
    case "assistant_not_set_up":
      return t(
        "desktop.errors.assistantNotSetUp",
        "The AI is not set up. Choose a service and a model in the settings.",
      );
    case "assistant_bad_address":
      return t(
        "desktop.errors.assistantBadAddress",
        "This address does not work. It should look like https://api.example.com/v1.",
      );
    case "assistant_key_in_the_open":
      return t(
        "desktop.errors.assistantKeyInTheOpen",
        "audie does not send a key to an address without https.",
      );
    case "assistant_unreachable":
      return t(
        "desktop.errors.assistantUnreachable",
        "The AI service did not answer. Check the connection and the address.",
      );
    case "assistant_too_slow":
      return t(
        "desktop.errors.assistantTooSlow",
        "The AI took too long to answer. A model on this computer takes longer the first time: try again.",
      );
    case "assistant_bad_key":
      return t(
        "desktop.errors.assistantBadKey",
        "The AI service did not accept the key.",
      );
    case "assistant_no_such_model":
      return t(
        "desktop.errors.assistantNoSuchModel",
        "The AI service does not have this model, or the address is another one.",
      );
    case "assistant_no_credit":
      return t(
        "desktop.errors.assistantNoCredit",
        "The AI account has no credit left, or has asked too much for now.",
      );
    case "assistant_refused":
      return t(
        "desktop.errors.assistantRefused",
        "The AI service refused the request.",
      );
    case "assistant_strange_answer":
      return t(
        "desktop.errors.assistantStrangeAnswer",
        "The AI answered something that is not the text. Try another model.",
      );
    case "keychain_failed":
      return t(
        "desktop.errors.keychainFailed",
        "The keychain of the system did not open, and the key is kept in it.",
      );
    case "history_sound_gone":
      return t(
        "desktop.errors.historySoundGone",
        "The sound of this one is no longer on this computer.",
      );
    case "dictating":
      return t(
        "desktop.errors.dictating",
        "Finish the dictation before listening to the history.",
      );
    case "file_unreadable":
      return t(
        "desktop.errors.fileUnreadable",
        "The file could not be read. See if it is still there.",
      );
    case "file_unsupported":
      return t(
        "desktop.errors.fileUnsupported",
        "audie cannot open this kind of file.",
      );
    case "file_no_sound":
      return t("desktop.errors.fileNoSound", "This file has no sound.");
    case "file_cut_short":
      return t(
        "desktop.errors.fileCutShort",
        "The file is incomplete or damaged. The text in the history goes only as far as it could be read.",
      );
    case "file_no_speech":
      return t(
        "desktop.errors.fileNoSpeech",
        "No speech was heard in this file.",
      );
    case "feedback_refused":
      return t(
        "desktop.errors.feedbackRefused",
        "The message was not accepted. Update audie and try again.",
      );
    case "offline":
      return t("desktop.errors.offline", "There is no internet connection.");
    case "unsupported":
      return t(
        "desktop.errors.unsupported",
        "This does not work on this system yet.",
      );
    default:
      console.error("an error with no text", code, params);
      return t("desktop.errors.unknown", "Something went wrong.");
  }
}
