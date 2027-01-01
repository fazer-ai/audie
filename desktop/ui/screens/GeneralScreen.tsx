import { Monitor, Moon, Sun } from "lucide-react";
import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SegmentedControl } from "@/client/components/SegmentedControl";
import { Select } from "@/client/components/Select";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import type { HistoryKeep, Theme } from "@/desktop/bindings.gen";
import { BarPicker } from "@/desktop/components/BarPicker";
import { LanguageMenu } from "@/desktop/components/LanguageMenu";
import { LoginRow } from "@/desktop/components/LoginRow";
import { SwitchRow } from "@/desktop/components/SwitchRow";
import { useBackend } from "@/desktop/lib/backend";
import { barWorks } from "@/desktop/lib/needs";

export function GeneralScreen() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const hasBar = barWorks(info);
  const themeId = useId();
  const barId = useId();
  const readingsId = useId();
  const dictationsId = useId();
  const audioId = useId();
  const keepId = useId();
  return (
    <>
      <SettingsSection
        title={t("desktop.general.appearance", "Appearance and language")}
      >
        <SettingsRow
          labelId={themeId}
          label={t("desktop.general.theme", "Theme")}
        >
          <SegmentedControl<Theme>
            aria-labelledby={themeId}
            value={settings.theme}
            onChange={(theme) => change((s) => ({ ...s, theme }))}
            options={[
              {
                value: "system",
                label: t("desktop.general.themeSystem", "System theme"),
                icon: Monitor,
              },
              {
                value: "light",
                label: t("desktop.general.themeLight", "Light"),
                icon: Sun,
              },
              {
                value: "dark",
                label: t("desktop.general.themeDark", "Dark"),
                icon: Moon,
              },
            ]}
          />
        </SettingsRow>
        <SettingsRow label={t("desktop.general.language", "App language")}>
          <LanguageMenu withSystem />
        </SettingsRow>
        <SwitchRow
          label={t("desktop.general.bar", "Show floating bar")}
          description={
            hasBar
              ? t(
                  "desktop.general.barHint",
                  "Shows what audie is reading or hearing.",
                )
              : t(
                  "desktop.general.barNotHere",
                  "The bar does not work on this Ubuntu. Under Advanced, turn on sounds to hear when recording starts.",
                )
          }
          checked={hasBar && settings.bar !== "nowhere"}
          disabled={!hasBar}
          onChange={(isShown) =>
            change((s) => ({ ...s, bar: isShown ? "bottom" : "nowhere" }))
          }
        />
        {hasBar && settings.bar !== "nowhere" && (
          <SettingsRow
            labelId={barId}
            label={t("desktop.general.barPlace", "Position")}
          >
            <BarPicker
              aria-labelledby={barId}
              value={settings.bar}
              onChange={(bar) => void change((s) => ({ ...s, bar }))}
            />
          </SettingsRow>
        )}
        {hasBar && settings.bar !== "nowhere" && (
          <SwitchRow
            label={t("desktop.general.barText", "Show the text in the bar")}
            description={t(
              "desktop.general.barTextHint",
              "Only when the words can't be highlighted in the app itself.",
            )}
            checked={settings.barText}
            onChange={(barText) => change((s) => ({ ...s, barText }))}
          />
        )}
      </SettingsSection>
      <SettingsSection title={t("desktop.general.startup", "Startup")}>
        <LoginRow />
        <SettingsRow label={t("desktop.general.steps", "First steps")}>
          <Button
            variant="secondary"
            onClick={() =>
              void change((s) => ({
                ...s,
                onboarding: { step: "welcome", reading: true, dictation: true },
              }))
            }
          >
            {t("desktop.general.stepsAgain", "Review")}
          </Button>
        </SettingsRow>
      </SettingsSection>
      <SettingsSection
        title={t("desktop.general.history", "History")}
        description={t(
          "desktop.general.historyHint",
          "Stays on this computer only.",
        )}
      >
        <SettingsRow
          labelId={readingsId}
          label={t("desktop.general.keepReadings", "Save text read aloud")}
        >
          <Switch
            aria-labelledby={readingsId}
            checked={settings.reading.keepHistory}
            onCheckedChange={(keepHistory) =>
              change((s) => ({ ...s, reading: { ...s.reading, keepHistory } }))
            }
          />
        </SettingsRow>
        <SettingsRow
          labelId={dictationsId}
          label={t("desktop.general.keepDictations", "Save dictated text")}
        >
          <Switch
            aria-labelledby={dictationsId}
            checked={settings.dictation.keepHistory}
            onCheckedChange={(keepHistory) =>
              change((s) => ({
                ...s,
                dictation: { ...s.dictation, keepHistory },
              }))
            }
          />
        </SettingsRow>
        <SettingsRow
          labelId={audioId}
          label={t("desktop.general.keepAudio", "Save audio")}
          description={t(
            "desktop.general.keepAudioHint",
            "About 45 MB per hour.",
          )}
        >
          <Switch
            aria-labelledby={audioId}
            checked={settings.history.keepAudio}
            onCheckedChange={(keepAudio) =>
              change((s) => ({ ...s, history: { ...s.history, keepAudio } }))
            }
          />
        </SettingsRow>
        <SettingsRow
          label={
            <label htmlFor={keepId}>
              {t("desktop.general.keepFor", "Delete after")}
            </label>
          }
        >
          <div className="@lg:w-56">
            <Select
              id={keepId}
              value={settings.history.keep}
              onChange={(event) => {
                const keep = event.target.value as HistoryKeep;
                void change((s) => ({
                  ...s,
                  history: { ...s.history, keep },
                }));
              }}
            >
              <option value="week">
                {t("desktop.general.keepWeek", "One week")}
              </option>
              <option value="month">
                {t("desktop.general.keepMonth", "One month")}
              </option>
              <option value="year">
                {t("desktop.general.keepYear", "One year")}
              </option>
              <option value="forever">
                {t("desktop.general.keepForever", "Never delete")}
              </option>
            </Select>
          </div>
        </SettingsRow>
      </SettingsSection>
    </>
  );
}
