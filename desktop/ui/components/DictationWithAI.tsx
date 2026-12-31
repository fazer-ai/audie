import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { useBackend } from "@/desktop/lib/backend";
import { isSetUp } from "@/desktop/lib/services";
import { AssistantMissing } from "./AssistantMissing";
import { AssistantTry } from "./AssistantTry";
import { Prompts, type Tidy } from "./Prompts";
import { ShortcutField } from "./ShortcutField";
import { SwitchRow } from "./SwitchRow";
import { WithHelp } from "./WithHelp";

// What the AI does to a dictation between the voice and the app it is typed in.
export function DictationWithAI() {
  const { t } = useTranslation();
  const { settings, change } = useBackend();
  const { tidy } = settings.dictation;
  // Over what is saved by then: leaving a field and the click that leaves it both save.
  const editTidy = (next: (tidy: Tidy) => Tidy) =>
    change((s) => ({
      ...s,
      dictation: { ...s.dictation, tidy: next(s.dictation.tidy) },
    }));
  // The shortcut comes with keys of its own, which do nothing until there is a service.
  const hasService = isSetUp(settings.assistant);
  // The person may have given those keys to something else before.
  const isTaken = [
    settings.reading.shortcut,
    settings.reading.pauseShortcut,
    settings.reading.screenShortcut,
    settings.dictation.shortcut,
  ].includes(tidy.shortcut);
  const shortcut = isTaken ? null : tidy.shortcut;
  const isTidyOn = tidy.always || (hasService && shortcut !== null);
  return (
    <SettingsSection title={t("desktop.tidy.title", "AI in Dictation")}>
      <SwitchRow
        label={t("desktop.tidy.always", "Improve before typing")}
        description={t(
          "desktop.tidy.alwaysHint",
          "Corrects, summarizes or translates based on the instruction below.",
        )}
        checked={tidy.always}
        onChange={(always) => editTidy((tidy) => ({ ...tidy, always }))}
      />
      {hasService && (
        <SettingsRow
          label={
            <WithHelp
              label={t("desktop.tidy.shortcut", "AI dictation shortcut")}
              help={t(
                "desktop.tidy.shortcutHelp",
                "When the option above is off, only this shortcut uses AI. The regular shortcut types what you say.",
              )}
            />
          }
        >
          <ShortcutField
            keys={shortcut}
            onChange={(shortcut) =>
              void editTidy((tidy) => ({ ...tidy, shortcut }))
            }
            onClear={() =>
              void editTidy((tidy) => ({ ...tidy, shortcut: null }))
            }
          />
        </SettingsRow>
      )}
      {tidy.always && <AssistantMissing />}
      {isTidyOn && (
        <Prompts tidy={tidy} onChange={(next) => void editTidy(next)} />
      )}
      {isTidyOn && hasService && (
        <AssistantTry
          use="dictation"
          title={t("desktop.tidy.testTitle", "Try with AI")}
          sample={t(
            "desktop.tidy.sample",
            "hi anna um can you deliver the the chairs on thursday i mean friday morning uh i'll be home until eleven",
          )}
        />
      )}
    </SettingsSection>
  );
}
