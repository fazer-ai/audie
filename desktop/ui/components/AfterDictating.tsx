import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import type { Fillers, SendWith } from "@/desktop/bindings.gen";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { isSetUp } from "@/desktop/lib/services";
import { AssistantMissing } from "./AssistantMissing";
import { AssistantTry } from "./AssistantTry";
import { Prompts, type Tidy } from "./Prompts";
import { SelectRow } from "./SelectRow";
import { ShortcutField } from "./ShortcutField";
import { SwitchRow } from "./SwitchRow";
import { WordsField } from "./WordsField";

// What happens to a dictation between the voice and the app it is typed in.
export function AfterDictating() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const { dictation } = settings;
  const { tidy } = dictation;
  const edit = (next: Partial<Settings["dictation"]>) =>
    change((s) => ({ ...s, dictation: { ...s.dictation, ...next } }));
  // Over what is saved by then: leaving a field and the click that leaves it both save.
  const editTidy = (next: (tidy: Tidy) => Tidy) =>
    change((s) => ({
      ...s,
      dictation: { ...s.dictation, tidy: next(s.dictation.tidy) },
    }));
  const isTidyOn = tidy.always || tidy.shortcut !== null;
  const modifier = info.platform === "macos" ? "⌘" : "Ctrl";
  return (
    <>
      <SettingsSection
        title={t("desktop.after.title", "After dictating")}
        description={t(
          "desktop.after.hint",
          "What changes in the text before it is typed.",
        )}
      >
        <SelectRow<Fillers>
          label={t("desktop.after.fillers", "Hesitations")}
          description={t(
            "desktop.after.fillersHint",
            "Repeated words go out together with them.",
          )}
          value={dictation.fillers}
          onChange={(fillers) => void edit({ fillers })}
          options={[
            {
              value: "keep",
              label: t("desktop.after.fillersKeep", "Keep everything"),
            },
            {
              value: "sounds",
              label: t("desktop.after.fillersSounds", 'Take out "uh" and "hm"'),
            },
            {
              value: "soundsAndWords",
              label: t(
                "desktop.after.fillersWords",
                'Also "né" and "tipo" (Portuguese)',
              ),
            },
          ]}
        />
        <WordsField
          words={dictation.words}
          onChange={(words) => edit({ words })}
        />
        <SelectRow<SendWith>
          label={t("desktop.after.send", "Send by itself")}
          description={t(
            "desktop.after.sendHint",
            "Presses the key that sends the message, right after the text.",
          )}
          value={dictation.send}
          onChange={(send) => void edit({ send })}
          options={[
            {
              value: "nothing",
              label: t("desktop.after.sendNothing", "Do not send"),
            },
            { value: "enter", label: "Enter" },
            { value: "modifierEnter", label: `${modifier} + Enter` },
          ]}
        />
      </SettingsSection>
      <SettingsSection
        title={t("desktop.tidy.title", "Tidy up with AI")}
        description={t(
          "desktop.tidy.hint",
          "The text of the dictation goes to your AI service, and what comes back is typed. If it fails, what you said is typed.",
        )}
      >
        <SwitchRow
          label={t("desktop.tidy.always", "In every dictation")}
          checked={tidy.always}
          onChange={(always) => editTidy((tidy) => ({ ...tidy, always }))}
        />
        <SettingsRow
          label={t("desktop.tidy.shortcut", "With another shortcut")}
          description={t(
            "desktop.tidy.shortcutHint",
            "It dictates and tidies up. The usual one goes on as it is.",
          )}
        >
          <ShortcutField
            keys={tidy.shortcut}
            onChange={(shortcut) =>
              void editTidy((tidy) => ({ ...tidy, shortcut }))
            }
            onClear={() =>
              void editTidy((tidy) => ({ ...tidy, shortcut: null }))
            }
          />
        </SettingsRow>
        {isTidyOn && <AssistantMissing />}
        {isTidyOn && (
          <Prompts tidy={tidy} onChange={(next) => void editTidy(next)} />
        )}
        {isTidyOn && isSetUp(settings.assistant) && (
          <AssistantTry
            use="dictation"
            sample={t(
              "desktop.tidy.sample",
              "uh so the meeting is on thursday no wait friday at ten in the morning",
            )}
          />
        )}
      </SettingsSection>
    </>
  );
}
