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
        <LoginRow
          description={t(
            "desktop.onboarding.loginHint",
            "So the shortcuts always work. It starts with no window.",
          )}
        />
      </SettingsSection>
    </Page>
  );
}
