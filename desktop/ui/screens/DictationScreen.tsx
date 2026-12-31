import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Select } from "@/client/components/Select";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { commands } from "@/desktop/bindings.gen";
import { AfterDictating } from "@/desktop/components/AfterDictating";
import { DeviceSelect } from "@/desktop/components/DeviceSelect";
import { ModelRow } from "@/desktop/components/ModelRow";
import { Setup } from "@/desktop/components/Setup";
import { ShortcutField } from "@/desktop/components/ShortcutField";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { languageName } from "@/desktop/lib/language";
import { useLive } from "@/desktop/lib/live";
import { missingModel } from "@/desktop/lib/models";

export function DictationScreen() {
  const { t, i18n } = useTranslation();
  const { settings, change } = useBackend();
  const { dictation } = settings;
  const models = useLive("models", commands.modelsList) ?? [];
  const devices = useLive("devices", commands.devicesList);
  const languageId = useId();
  const languages = [
    ...new Set(
      models
        .filter((model) => model.kind === "transcription")
        .flatMap((model) => model.languages),
    ),
  ]
    .map((code) => ({ code, name: languageName(code, i18n.language) }))
    .sort((a, b) => a.name.localeCompare(b.name, i18n.language));
  const edit = (next: Partial<Settings["dictation"]>) =>
    change((s) => ({ ...s, dictation: { ...s.dictation, ...next } }));
  return (
    <>
      <Setup
        uses={{ reading: false, dictation: true }}
        model={missingModel(models, "transcription")}
      />
      <SettingsSection
        title={t("desktop.dictation.title", "Dictate")}
        description={t(
          "desktop.dictation.hint",
          "Click where you want to write, press the shortcut and speak.",
        )}
      >
        <SettingsRow label={t("desktop.dictation.shortcut", "Shortcut")}>
          <ShortcutField
            keys={dictation.shortcut}
            onChange={(shortcut) => void edit({ shortcut })}
          />
        </SettingsRow>
        <SettingsRow
          label={
            <label htmlFor={languageId}>
              {t("desktop.dictation.language", "Language")}
            </label>
          }
        >
          <div className="@lg:w-56">
            <Select
              id={languageId}
              value={dictation.spokenLanguage ?? ""}
              onChange={(event) =>
                void edit({ spokenLanguage: event.target.value || null })
              }
            >
              <option value="">
                {t("desktop.dictation.languageAny", "Detect automatically")}
              </option>
              {languages.map(({ code, name }) => (
                <option key={code} value={code}>
                  {name}
                </option>
              ))}
            </Select>
          </div>
        </SettingsRow>
        {devices && (
          <DeviceSelect
            label={t("desktop.dictation.microphone", "Microphone")}
            devices={devices.inputs}
            value={dictation.microphone}
            onChange={(microphone) => void edit({ microphone })}
          />
        )}
      </SettingsSection>
      <SettingsSection
        title={t("desktop.dictation.model", "Speech recognition")}
        description={t(
          "desktop.dictation.modelHint",
          "Download once to dictate offline.",
        )}
      >
        {models
          .filter((model) => model.kind === "transcription")
          .map((model) => (
            <ModelRow key={model.id} model={model} />
          ))}
      </SettingsSection>
      <AfterDictating />
    </>
  );
}
