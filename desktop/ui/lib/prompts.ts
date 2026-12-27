import type { TFunction } from "i18next";

// The name of a prompt that comes with the app (`audie_assistant::PRESETS`).
export function presetName(id: string, t: TFunction): string {
  switch (id) {
    case "clean":
      return t("desktop.prompts.clean", "Clean up");
    case "formal":
      return t("desktop.prompts.formal", "Professional message");
    case "summary":
      return t("desktop.prompts.summary", "Topics");
    case "english":
      return t("desktop.prompts.english", "Translate into English");
    default:
      return id;
  }
}
