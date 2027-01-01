import { useEffect, useId, useRef } from "react";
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
  const { info, settings, change, status } = useBackend();
  const { reading } = settings;
  const voices = useLive("voices", commands.voicesList);
  const models = useLive("models", commands.modelsList) ?? [];
  const speedId = useId();
  const highlightId = useId();
  const styleId = useId();
  const colorId = useId();
  const pictureModels = models.filter(({ kind }) => kind === "pictures");
  const images = useRef<HTMLDivElement>(null);
  const isAsked =
    status.notice?.code === "picture_model_missing" && pictureModels.length > 0;
  // What the person came to download is further down than the window shows.
  useEffect(() => {
    if (isAsked) images.current?.scrollIntoView({ block: "nearest" });
  }, [isAsked]);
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
          "Select text and press the shortcut. Press again to stop.",
        )}
      >
        <SettingsRow label={t("desktop.reading.shortcut", "Shortcut")}>
          <ShortcutField
            keys={reading.shortcut}
            onChange={(shortcut) => void edit({ shortcut })}
          />
        </SettingsRow>
        <SettingsRow label={t("desktop.reading.pause", "Pause and resume")}>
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
            "WPM means words per minute.",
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
      </SettingsSection>
      {info.canReadScreen && (
        <div ref={images} className="scroll-my-6">
          <SettingsSection
            title={t("desktop.reading.screenTitle", "Text in images")}
            description={t(
              "desktop.reading.screenHint",
              "For images, videos and text you can't select. In the audie menu, choose “Read text from an image” and drag around the text.",
            )}
          >
            <SettingsRow
              label={t("desktop.reading.screenShortcut", "Shortcut")}
            >
              <ShortcutField
                keys={reading.screenShortcut}
                onChange={(screenShortcut) => void edit({ screenShortcut })}
                onClear={() => void edit({ screenShortcut: null })}
              />
            </SettingsRow>
            {status.permissions.screen !== "notNeeded" && (
              <PermissionRow kind="screen" />
            )}
            {pictureModels.map((model) => (
              <ModelRow
                key={model.id}
                model={model}
                reason={
                  isAsked
                    ? t(
                        "desktop.reading.downloadThis",
                        "To read text in images, download this model.",
                      )
                    : undefined
                }
              />
            ))}
          </SettingsSection>
        </div>
      )}
      <Voices
        voices={voices ?? []}
        chosen={reading.voices}
        onChange={(voices) => void edit({ voices })}
      />
      {models.some((model) => model.kind === "voices") && (
        <SettingsSection
          title={t("desktop.voices.more", "More natural voices")}
          description={t(
            "desktop.voices.moreHint",
            "Download once and use offline.",
          )}
        >
          {models
            .filter((model) => model.kind === "voices")
            .map((model) => (
              <ModelRow key={model.id} model={model} />
            ))}
        </SettingsSection>
      )}
      <SettingsSection
        title={t("desktop.reading.highlight", "Word highlighting")}
      >
        <SettingsRow
          labelId={highlightId}
          label={t("desktop.reading.highlightOn", "Highlight each word")}
          description={
            !info.highlightProblem
              ? undefined
              : barWorks(info)
                ? t(
                    "desktop.reading.highlightNotHere",
                    "Words can't be highlighted in other apps. To follow along, open the text in the audie bar.",
                  )
                : t(
                    "desktop.reading.highlightNorBar",
                    "This version of Ubuntu can't highlight words in other apps. Reading still works.",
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
                {t("desktop.reading.marker", "Highlighter")}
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
