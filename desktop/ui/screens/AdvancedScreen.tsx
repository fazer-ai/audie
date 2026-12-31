import { Hand, MousePointerClick, SquareStack, Volume2 } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SegmentedControl } from "@/client/components/SegmentedControl";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import {
  type Activation,
  commands,
  type Loudness,
  type SendWith,
} from "@/desktop/bindings.gen";
import { AssistantService } from "@/desktop/components/AssistantService";
import { DeviceSelect } from "@/desktop/components/DeviceSelect";
import { DictationWithAI } from "@/desktop/components/DictationWithAI";
import { Dictionary } from "@/desktop/components/Dictionary";
import { ReadingWithAI } from "@/desktop/components/ReadingWithAI";
import { SelectRow } from "@/desktop/components/SelectRow";
import { SwitchRow } from "@/desktop/components/SwitchRow";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { useLive } from "@/desktop/lib/live";

// What most people never change. The rest is in Reading, Dictation and General.
export function AdvancedScreen() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const { reading, dictation } = settings;
  const devices = useLive("devices", commands.devicesList);
  const activationId = useId();
  const editReading = (next: Partial<Settings["reading"]>) =>
    change((s) => ({ ...s, reading: { ...s.reading, ...next } }));
  const editDictation = (next: Partial<Settings["dictation"]>) =>
    change((s) => ({ ...s, dictation: { ...s.dictation, ...next } }));
  const modifier = info.platform === "macos" ? "⌘" : "Ctrl";
  return (
    <>
      <AssistantService />
      <ReadingWithAI />
      <DictationWithAI />
      <SettingsSection title={t("desktop.advanced.reading", "Reading")}>
        <SwitchRow
          label={t(
            "desktop.before.spellOut",
            "Say numbers, dates and acronyms in full",
          )}
          description={t(
            "desktop.before.spellOutHint",
            "In Portuguese, R$ 20 becomes “vinte reais” and 15/08 becomes “quinze de agosto”.",
          )}
          checked={reading.spellOut}
          onChange={(spellOut) => void editReading({ spellOut })}
        />
        {devices && (
          <DeviceSelect
            label={t("desktop.reading.output", "Audio output")}
            devices={devices.outputs}
            value={reading.outputDevice}
            onChange={(outputDevice) => void editReading({ outputDevice })}
          />
        )}
      </SettingsSection>
      <SettingsSection title={t("desktop.advanced.dictation", "Dictation")}>
        {info.canHoldShortcut ? (
          <SettingsRow
            labelId={activationId}
            label={t("desktop.dictation.activation", "Shortcut behavior")}
            stacked
          >
            <SegmentedControl<Activation>
              aria-labelledby={activationId}
              value={dictation.activation}
              onChange={(activation) => editDictation({ activation })}
              options={[
                {
                  value: "holdOrToggle",
                  label: t("desktop.dictation.holdOrToggle", "Hold or tap"),
                  icon: SquareStack,
                },
                {
                  value: "pushToTalk",
                  label: t("desktop.dictation.pushToTalk", "Hold only"),
                  icon: Hand,
                },
                {
                  value: "toggle",
                  label: t("desktop.dictation.toggle", "Tap only"),
                  icon: MousePointerClick,
                },
              ]}
            />
          </SettingsRow>
        ) : (
          <SettingsRow
            label={t("desktop.dictation.activation", "Shortcut behavior")}
            description={t(
              "desktop.dictation.noHold",
              "Holding doesn't work on this version of Ubuntu. Tap to start and again to stop.",
            )}
          />
        )}
        <SelectRow<Loudness>
          label={t("desktop.dictation.sounds", "Start and stop sounds")}
          value={dictation.sounds}
          onChange={(sounds) => void editDictation({ sounds })}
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
        <SelectRow<SendWith>
          label={t("desktop.after.send", "Send key")}
          description={t(
            "desktop.after.sendHint",
            "The message is sent before you can review it.",
          )}
          value={dictation.send}
          onChange={(send) => void editDictation({ send })}
          options={[
            {
              value: "nothing",
              label: t("desktop.after.sendNothing", "Don't send"),
            },
            { value: "enter", label: "Enter" },
            { value: "modifierEnter", label: `${modifier} + Enter` },
          ]}
        />
      </SettingsSection>
      <Dictionary
        entries={reading.dictionary}
        onChange={(dictionary) => void editReading({ dictionary })}
      />
    </>
  );
}
