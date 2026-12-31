import { useTranslation } from "react-i18next";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { LoginRow } from "@/desktop/components/LoginRow";
import { Shortcut } from "@/desktop/components/Shortcut";
import { useBackend } from "@/desktop/lib/backend";
import { Page, type Steps } from "./Page";

export function ReadyStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { info, settings } = useBackend();
  const { reading, dictation } = settings.onboarding;
  return (
    <Page
      steps={steps}
      title={t("desktop.onboarding.ready", "All set")}
      description={
        info.platform === "macos"
          ? t(
              "desktop.onboarding.readyMac",
              "You can close this window. audie stays in the menu bar.",
            )
          : t(
              "desktop.onboarding.readyTray",
              "You can close this window. The audie icon stays near the clock.",
            )
      }
      next={t("desktop.onboarding.finish", "Finish")}
    >
      <SettingsSection
        title={t("desktop.onboarding.remember", "Your shortcuts")}
      >
        {reading && (
          <SettingsRow
            label={t("desktop.onboarding.reading", "Hear text read aloud")}
            description={t(
              "desktop.onboarding.readingRecap",
              "Select the text and press the shortcut.",
            )}
          >
            <Shortcut keys={settings.reading.shortcut} />
          </SettingsRow>
        )}
        {dictation && (
          <SettingsRow
            label={t("desktop.onboarding.dictation", "Dictate text")}
            description={t(
              "desktop.onboarding.dictationRecap",
              "Click where you want to type, press the shortcut, and speak.",
            )}
          >
            <Shortcut keys={settings.dictation.shortcut} />
          </SettingsRow>
        )}
        <LoginRow />
      </SettingsSection>
    </Page>
  );
}
