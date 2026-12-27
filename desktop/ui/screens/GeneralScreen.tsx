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
import { SwitchRow } from "@/desktop/components/SwitchRow";
import { useBackend } from "@/desktop/lib/backend";
import { barWorks } from "@/desktop/lib/needs";

export function GeneralScreen() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const hasBar = barWorks(info);
  const themeId = useId();
  const barId = useId();
  const loginId = useId();
  const readingsId = useId();
  const dictationsId = useId();
  const audioId = useId();
  const keepId = useId();
  return (
    <>
      <SettingsSection title={t("desktop.general.appearance", "Appearance")}>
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
                label: t("desktop.general.themeSystem", "System"),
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
        <SettingsRow
          label={t("desktop.general.language", "Language of the app")}
        >
          <LanguageMenu withSystem />
        </SettingsRow>
        <SwitchRow
          label={t("desktop.general.bar", "Show a bar over the other apps")}
          description={
            hasBar
              ? t(
                  "desktop.general.barHint",
                  "It shows up while audie listens or reads.",
                )
              : t(
                  "desktop.general.barNotHere",
                  "This version of Ubuntu does not let audie show the bar yet. To know when it is listening, turn on the sound in Dictation.",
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
            label={t("desktop.general.barPlace", "Where the bar shows up")}
          >
            <BarPicker
              aria-labelledby={barId}
              value={settings.bar}
              onChange={(bar) => void change((s) => ({ ...s, bar }))}
            />
          </SettingsRow>
        )}
      </SettingsSection>
      <SettingsSection title={t("desktop.general.startup", "Startup")}>
        <SettingsRow
          labelId={loginId}
          label={t("desktop.general.launchAtLogin", "Open at login")}
          description={t(
            "desktop.general.launchAtLoginHint",
            "The app starts in the tray, with no window.",
          )}
        >
          <Switch
            aria-labelledby={loginId}
            checked={settings.launchAtLogin}
            onCheckedChange={(launchAtLogin) =>
              change((s) => ({ ...s, launchAtLogin }))
            }
          />
        </SettingsRow>
        <SettingsRow
          label={t("desktop.general.steps", "First steps")}
          description={t(
            "desktop.general.stepsHint",
            "Voices, permissions and a try of each shortcut, one at a time.",
          )}
        >
          <Button
            variant="secondary"
            onClick={() =>
              void change((s) => ({
                ...s,
                onboarding: { step: "welcome", reading: true, dictation: true },
              }))
            }
          >
            {t("desktop.general.stepsAgain", "See again")}
          </Button>
        </SettingsRow>
      </SettingsSection>
      <SettingsSection
        title={t("desktop.general.history", "History")}
        description={t(
          "desktop.general.historyHint",
          "It stays on this computer. Favorites are never deleted by age.",
        )}
      >
        <SettingsRow
          labelId={readingsId}
          label={t("desktop.general.keepReadings", "Keep what I read")}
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
          label={t("desktop.general.keepDictations", "Keep what I dictate")}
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
          label={t("desktop.general.keepAudio", "Keep the sound too")}
          description={t(
            "desktop.general.keepAudioHint",
            "To listen again later. An hour takes about 45 MB on the disk.",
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
              {t("desktop.general.keepFor", "Keep for")}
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
                {t("desktop.general.keepForever", "For good")}
              </option>
            </Select>
          </div>
        </SettingsRow>
      </SettingsSection>
    </>
  );
}
