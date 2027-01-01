import type { Notice_Serialize as Notice } from "@/desktop/bindings.gen";
import i18n from "./i18n";

// The sentence for a notice of the session (`audie_session::Notice`).
export function noticeText({ code }: Notice): string {
  const { t } = i18n;
  switch (code) {
    case "dictation_off":
      return t(
        "desktop.notices.dictationOff",
        "Dictation is off. Turn it on to use the shortcut.",
      );
    case "reading_while_dictating":
      return t(
        "desktop.notices.readingWhileDictating",
        "Finish dictating before listening to the text.",
      );
    case "recording_failed":
      return t(
        "desktop.notices.recordingFailed",
        "Couldn't record your dictation. Try again.",
      );
    case "nothing_heard":
      return t(
        "desktop.notices.nothingHeard",
        "No speech detected in the recording.",
      );
    case "transcription_failed":
      return t(
        "desktop.notices.transcriptionFailed",
        "Transcription failed. If you save audio, the recording is in your history.",
      );
    case "insert_failed":
      return t(
        "desktop.notices.insertFailed",
        "audie couldn't type in this app. Your text is in your history.",
      );
    case "read_as_is":
      return t(
        "desktop.notices.readAsIs",
        "AI failed. audie is reading the original text.",
      );
    case "typed_as_is":
      return t(
        "desktop.notices.typedAsIs",
        "AI failed. audie typed your dictation without edits.",
      );
    case "picture_model_missing":
      return t(
        "desktop.notices.pictureModelMissing",
        "Download a model to read text in images.",
      );
    case "speech_failed":
      return t(
        "desktop.notices.speechFailed",
        "Couldn't read the text aloud. Try again.",
      );
    case "microphone_lost":
      return t(
        "desktop.notices.microphoneLost",
        "Your microphone disconnected. audie typed what it heard up to that point.",
      );
    case "recording_full":
      return t(
        "desktop.notices.recordingFull",
        "Dictation reached the 30-minute limit. audie typed what you said.",
      );
    case "microphone_silent":
      return t(
        "desktop.notices.microphoneSilent",
        "No sound from your microphone. Check if it's muted.",
      );
    case "microphone_not_allowed":
      return t(
        "desktop.notices.microphoneNotAllowed",
        "audie lost microphone access. Allow access again.",
      );
    case "shortcuts_lost":
      return t(
        "desktop.notices.shortcutsLost",
        "audie lost permission to work in other apps. Allow access again.",
      );
    case "speaker_lost":
      return t(
        "desktop.notices.speakerLost",
        "Reading paused. Your speaker or headphones disconnected.",
      );
    default:
      console.error("a notice with no text", code);
      return t("desktop.errors.unknown", "Something went wrong. Try again.");
  }
}
