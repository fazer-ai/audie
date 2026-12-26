import type { Notice_Serialize as Notice } from "@/desktop/bindings.gen";
import i18n from "./i18n";

// The sentence for a notice of the session (`audie_session::Notice`).
export function noticeText({ code }: Notice): string {
  const { t } = i18n;
  switch (code) {
    case "dictation_off":
      return t("desktop.notices.dictationOff", "Dictation is turned off.");
    case "reading_while_dictating":
      return t(
        "desktop.notices.readingWhileDictating",
        "Finish the dictation before reading a text.",
      );
    case "recording_failed":
      return t(
        "desktop.notices.recordingFailed",
        "Could not record what you said.",
      );
    case "nothing_heard":
      return t("desktop.notices.nothingHeard", "No speech was heard.");
    case "transcription_failed":
      return t(
        "desktop.notices.transcriptionFailed",
        "Could not turn what you said into text.",
      );
    case "insert_failed":
      return t(
        "desktop.notices.insertFailed",
        "Could not type the text. It is in the history.",
      );
    case "read_as_is":
      return t(
        "desktop.notices.readAsIs",
        "The text is being read without the AI.",
      );
    case "typed_as_is":
      return t(
        "desktop.notices.typedAsIs",
        "The text was typed without the AI.",
      );
    case "speech_failed":
      return t("desktop.notices.speechFailed", "Could not read the text.");
    case "microphone_lost":
      return t(
        "desktop.notices.microphoneLost",
        "The microphone was disconnected. What was heard until then was typed.",
      );
    case "microphone_not_allowed":
      return t(
        "desktop.notices.microphoneNotAllowed",
        "The system no longer lets audie use the microphone.",
      );
    case "shortcuts_lost":
      return t(
        "desktop.notices.shortcutsLost",
        "The system no longer lets audie work in other apps.",
      );
    case "speaker_lost":
      return t(
        "desktop.notices.speakerLost",
        "The sound output was disconnected, and the reading stopped.",
      );
    default:
      console.error("a notice with no text", code);
      return t("desktop.errors.unknown", "Something went wrong.");
  }
}
