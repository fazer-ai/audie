import { useId } from "react";
import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import { Shortcut } from "@/desktop/components/Shortcut";
import { useBackend } from "@/desktop/lib/backend";
import { Page, type Steps } from "./Page";

export function ReadyStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const { reading, dictation } = settings.onboarding;
  const loginId = useId();
  return (
    <Page
      steps={steps}
      title={t("desktop.onboarding.ready", "All set")}
      description={
        info.platform === "macos"
          ? t(
              "desktop.onboarding.readyMac",
              "You can close this window. audie stays in the menu bar, at the top of the screen.",
            )
          : t(
              "desktop.onboarding.readyTray",
              "You can close this window. audie stays beside the clock.",
            )
      }
      next={t("desktop.onboarding.finish", "Finish")}
    >
      <SettingsSection
        title={t("desktop.onboarding.remember", "To use in any app")}
      >
        {reading && (
          <SettingsRow
            label={t("desktop.onboarding.reading", "Listen to texts")}
            description={t(
              "desktop.onboarding.readingRecap",
              "Select a text and press.",
            )}
          >
            <Shortcut keys={settings.reading.shortcut} />
          </SettingsRow>
        )}
        {dictation && (
          <SettingsRow
            label={t("desktop.onboarding.dictation", "Dictate")}
            description={t(
              "desktop.onboarding.dictationRecap",
              "With the cursor where the text goes.",
            )}
          >
            <Shortcut keys={settings.dictation.shortcut} />
          </SettingsRow>
        )}
        <SettingsRow
          labelId={loginId}
          label={t("desktop.general.launchAtLogin", "Open at login")}
          description={t(
            "desktop.onboarding.loginHint",
            "So the shortcuts always work. It starts with no window.",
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
      </SettingsSection>
    </Page>
  );
}
