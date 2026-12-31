import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Select } from "@/client/components/Select";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import {
  commands,
  type HighlightColor,
  type HighlightStyle,
} from "@/desktop/bindings.gen";
import { BeforeReading } from "@/desktop/components/BeforeReading";
import { DeviceSelect } from "@/desktop/components/DeviceSelect";
import { Dictionary } from "@/desktop/components/Dictionary";
import { ModelRow } from "@/desktop/components/ModelRow";
import { PermissionRow } from "@/desktop/components/PermissionRow";
import { Setup } from "@/desktop/components/Setup";
import { ShortcutField } from "@/desktop/components/ShortcutField";
import {
  SpeedSlider,
  WPM_AT_NORMAL_SPEED,
} from "@/desktop/components/SpeedSlider";
import { Voices } from "@/desktop/components/Voices";
import { type Settings, useBackend } from "@/desktop/lib/backend";
import { useLive } from "@/desktop/lib/live";
import { missingModel } from "@/desktop/lib/models";
import { barWorks } from "@/desktop/lib/needs";

export function ReadingScreen() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const { reading } = settings;
  const voices = useLive("voices", commands.voicesList);
  const models = useLive("models", commands.modelsList) ?? [];
  const devices = useLive("devices", commands.devicesList);
  const speedId = useId();
  const highlightId = useId();
  const styleId = useId();
  const colorId = useId();
  const edit = (next: Partial<Settings["reading"]>) =>
    change((s) => ({ ...s, reading: { ...s.reading, ...next } }));
  return (
    <>
      <Setup
        uses={{ reading: true, dictation: false }}
        model={
          voices?.length === 0 ? missingModel(models, "voices") : undefined
        }
      />
      <SettingsSection
        title={t("desktop.reading.title", "Read aloud")}
        description={t(
          "desktop.reading.hint",
          "Select a text in any app and press the shortcut. Press it again to stop.",
        )}
      >
        <SettingsRow label={t("desktop.reading.shortcut", "Shortcut")}>
          <ShortcutField
            keys={reading.shortcut}
            onChange={(shortcut) => void edit({ shortcut })}
          />
        </SettingsRow>
        <SettingsRow
          label={t("desktop.reading.pause", "Shortcut to pause and go on")}
        >
          <ShortcutField
            keys={reading.pauseShortcut}
            onChange={(pauseShortcut) => void edit({ pauseShortcut })}
            onClear={() => void edit({ pauseShortcut: null })}
          />
        </SettingsRow>
        <SettingsRow
          labelId={speedId}
          label={t("desktop.reading.speed", "Speed")}
          description={t(
            "desktop.reading.speedHint",
            "At 1x, about {{wpm}} words per minute (WPM).",
            { wpm: WPM_AT_NORMAL_SPEED },
          )}
          stacked
        >
          <SpeedSlider
            aria-labelledby={speedId}
            value={reading.speed}
            onChange={(speed) => edit({ speed })}
          />
        </SettingsRow>
        {devices && (
          <DeviceSelect
            label={t("desktop.reading.output", "Where it plays")}
            devices={devices.outputs}
            value={reading.outputDevice}
            onChange={(outputDevice) => void edit({ outputDevice })}
          />
        )}
      </SettingsSection>
      {info.canReadScreen && (
        <SettingsSection
          title={t("desktop.reading.screenTitle", "Reading text on the screen")}
          description={t(
            "desktop.reading.screenHint",
            "To hear text you can’t select, like words in a photo, choose “Read part of the screen” from the audie menu. Drag around the text. Press the space bar to choose an entire window or Esc to cancel.",
          )}
        >
          <SettingsRow
            label={t("desktop.reading.screenShortcut", "Shortcut (optional)")}
          >
            <ShortcutField
              keys={reading.screenShortcut}
              onChange={(screenShortcut) => void edit({ screenShortcut })}
              onClear={() => void edit({ screenShortcut: null })}
            />
          </SettingsRow>
          <PermissionRow kind="screen" />
        </SettingsSection>
      )}
      <Voices
        voices={voices ?? []}
        chosen={reading.voices}
        onChange={(voices) => void edit({ voices })}
      />
      {models.some((model) => model.kind === "voices") && (
        <SettingsSection
          title={t("desktop.voices.more", "More voices")}
          description={t(
            "desktop.voices.moreHint",
            "They sound more natural and run on this computer.",
          )}
        >
          {models
            .filter((model) => model.kind === "voices")
            .map((model) => (
              <ModelRow key={model.id} model={model} />
            ))}
        </SettingsSection>
      )}
      <BeforeReading />
      <Dictionary
        entries={reading.dictionary}
        onChange={(dictionary) => void edit({ dictionary })}
      />
      <SettingsSection
        title={t("desktop.reading.highlight", "Highlight")}
        description={t(
          "desktop.reading.highlightHint",
          "Marks each word over the text of the app it came from, as it is spoken.",
        )}
      >
        <SettingsRow
          labelId={highlightId}
          label={t("desktop.reading.highlightOn", "Mark the spoken word")}
          description={
            !info.highlightProblem
              ? undefined
              : barWorks(info)
                ? t(
                    "desktop.reading.highlightNotHere",
                    "This computer does not let audie draw over the other apps. The text shows up in the bar.",
                  )
                : t(
                    "desktop.reading.highlightNorBar",
                    "This version of Ubuntu does not let audie draw over the other apps yet. Reading works without it.",
                  )
          }
        >
          <Switch
            aria-labelledby={highlightId}
            checked={reading.highlight.enabled}
            onCheckedChange={(enabled) =>
              edit({ highlight: { ...reading.highlight, enabled } })
            }
          />
        </SettingsRow>
        <SettingsRow
          label={
            <label htmlFor={styleId}>
              {t("desktop.reading.style", "Style")}
            </label>
          }
        >
          <div className="@lg:w-40">
            <Select
              id={styleId}
              value={reading.highlight.style}
              disabled={!reading.highlight.enabled}
              onChange={(event) =>
                edit({
                  highlight: {
                    ...reading.highlight,
                    style: event.target.value as HighlightStyle,
                  },
                })
              }
            >
              <option value="marker">
                {t("desktop.reading.marker", "Marker")}
              </option>
              <option value="underline">
                {t("desktop.reading.underline", "Underline")}
              </option>
            </Select>
          </div>
        </SettingsRow>
        <SettingsRow
          label={
            <label htmlFor={colorId}>
              {t("desktop.reading.color", "Color")}
            </label>
          }
        >
          <div className="@lg:w-40">
            <Select
              id={colorId}
              value={reading.highlight.color}
              disabled={!reading.highlight.enabled}
              onChange={(event) =>
                edit({
                  highlight: {
                    ...reading.highlight,
                    color: event.target.value as HighlightColor,
                  },
                })
              }
            >
              <option value="yellow">
                {t("desktop.colors.yellow", "Yellow")}
              </option>
              <option value="green">
                {t("desktop.colors.green", "Green")}
              </option>
              <option value="blue">{t("desktop.colors.blue", "Blue")}</option>
              <option value="pink">{t("desktop.colors.pink", "Pink")}</option>
              <option value="orange">
                {t("desktop.colors.orange", "Orange")}
              </option>
              <option value="purple">
                {t("desktop.colors.purple", "Purple")}
              </option>
            </Select>
          </div>
        </SettingsRow>
      </SettingsSection>
    </>
  );
}
