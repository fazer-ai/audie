import { createContext, useContext } from "react";
import type { AppError } from "@/desktop/bindings.gen";

// Opens the screen that tells us about a problem. None where there is no such screen: the first
// steps, and the screen itself.
export const ReportContext = createContext<(() => void) | null>(null);

export const useReport = () => useContext(ReportContext);

// What the person solves by what the sentence already says, or that the computer cannot do.
const THEIRS = new Set([
  "app_not_answering",
  "audio_device_busy",
  "dictating",
  "disk_full",
  "download_connection",
  "download_stalled",
  "feedback_refused",
  "intel_on_apple",
  "microphone_denied",
  "microphone_not_asked",
  "model_busy",
  "model_missing",
  "no_audio_device",
  "no_picture_language",
  "no_selection",
  "no_text_in_picture",
  "not_allowed",
  "nothing_selected",
  "offline",
  "picture_model_missing",
  "processor_too_old",
  "protected_field",
  "screen_not_allowed",
  "screen_refused",
  "screen_refused_shared",
  "unsupported",
  "unsupported_language",
  "update_check_failed",
]);

export const isWorthReporting = ({ code }: AppError) =>
  !THEIRS.has(code) && !code.startsWith("assistant_");
