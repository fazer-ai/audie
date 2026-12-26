import { Hand, MousePointerClick, SquareStack, Volume2 } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SegmentedControl } from "@/client/components/SegmentedControl";
import { Select } from "@/client/components/Select";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import {
  type Activation,
  commands,
  type Loudness,
} from "@/desktop/bindings.gen";
import { AfterDictating } from "@/desktop/components/AfterDictating";
import { DeviceSelect } from "@/desktop/components/DeviceSelect";
import { ModelRow } from "@/desktop/components/ModelRow";
import { SelectRow } from "@/desktop/components/SelectRow";
import { Setup } from "@/desktop/components/Setup";
import { ShortcutField } from "@/desktop/components/ShortcutField";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { languageName } from "@/desktop/lib/language";
import { useLive } from "@/desktop/lib/live";
import { missingModel } from "@/desktop/lib/models";

export function DictationScreen() {
  const { t, i18n } = useTranslation();
  const { info, settings, change } = useBackend();
  const { dictation } = settings;
  const models = useLive("models", commands.modelsList) ?? [];
  const devices = useLive("devices", commands.devicesList);
  const activationId = useId();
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
          "Speak, and the text is typed where the cursor is. The audio never leaves this computer.",
        )}
      >
        <SettingsRow label={t("desktop.dictation.shortcut", "Shortcut")}>
          <ShortcutField
            keys={dictation.shortcut}
            onChange={(shortcut) => void edit({ shortcut })}
          />
        </SettingsRow>
        {info.canHoldShortcut ? (
          <SettingsRow
            labelId={activationId}
            label={t("desktop.dictation.activation", "How the shortcut works")}
            stacked
          >
            <SegmentedControl<Activation>
              aria-labelledby={activationId}
              value={dictation.activation}
              onChange={(activation) => edit({ activation })}
              options={[
                {
                  value: "holdOrToggle",
                  label: t("desktop.dictation.holdOrToggle", "Hold or tap"),
                  icon: SquareStack,
                },
                {
                  value: "pushToTalk",
                  label: t("desktop.dictation.pushToTalk", "Only hold"),
                  icon: Hand,
                },
                {
                  value: "toggle",
                  label: t("desktop.dictation.toggle", "Only tap"),
                  icon: MousePointerClick,
                },
              ]}
            />
          </SettingsRow>
        ) : (
          <SettingsRow
            label={t("desktop.dictation.activation", "How the shortcut works")}
            description={t(
              "desktop.dictation.noHold",
              "Press it to start and press it again to finish. This version of Ubuntu does not say when the keys are let go.",
            )}
          />
        )}
        <SettingsRow
          label={
            <label htmlFor={languageId}>
              {t("desktop.dictation.language", "Language you speak")}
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
                {t("desktop.dictation.languageAny", "Detect by itself")}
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
        <SelectRow<Loudness>
          label={t(
            "desktop.dictation.sounds",
            "Sound when it starts and stops",
          )}
          value={dictation.sounds}
          onChange={(sounds) => void edit({ sounds })}
          options={[
            { value: "off", label: t("desktop.dictation.soundsOff", "Off") },
            { value: "low", label: t("desktop.dictation.soundsLow", "Low") },
            {
              value: "medium",
              label: t("desktop.dictation.soundsMedium", "Medium"),
            },
            { value: "high", label: t("desktop.dictation.soundsHigh", "High") },
          ]}
          action={
            dictation.sounds !== "off" && (
              <Button
                variant="ghost"
                aria-label={t("desktop.dictionary.listen", "Listen")}
                onClick={() => void commands.soundPreview()}
              >
                <Volume2 aria-hidden="true" />
              </Button>
            )
          }
        />
      </SettingsSection>
      <SettingsSection
        title={t("desktop.dictation.model", "Speech model")}
        description={t(
          "desktop.dictation.modelHint",
          "It turns your voice into text on this computer.",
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
