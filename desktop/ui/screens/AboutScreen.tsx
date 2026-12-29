import { useId } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import {
  SettingsRow,
  SettingsSection,
} from "@/client/components/SettingsSection";
import { Switch } from "@/client/components/Switch";
import { commands, type Page } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import { useLive } from "@/desktop/lib/live";
import { useAction } from "@/desktop/lib/useAction";

export function AboutScreen() {
  const { t } = useTranslation();
  const { info, settings, change } = useBackend();
  const checkId = useId();
  return (
    <>
      <SettingsSection title={t("desktop.about.app", "fazer.ai audie")}>
        <SettingsRow
          label={t("desktop.about.version", "Version {{version}}", {
            version: info.version,
          })}
          description={
            info.fromStore ? (
              t("desktop.about.store", "The Microsoft Store updates audie.")
            ) : (
              <UpdateText />
            )
          }
        >
          {!info.fromStore && <UpdateButton />}
        </SettingsRow>
        {!info.fromStore && (
          <SettingsRow
            labelId={checkId}
            label={t("desktop.about.checkAlways", "Look for new versions")}
            description={t(
              "desktop.about.checkAlwaysHint",
              "Once a day. Nothing is installed without you.",
            )}
          >
            <Switch
              aria-labelledby={checkId}
              checked={settings.checkForUpdates}
              onCheckedChange={(checkForUpdates) =>
                change((s) => ({ ...s, checkForUpdates }))
              }
            />
          </SettingsRow>
        )}
        <SettingsRow
          label={t("desktop.about.pro", "audie Pro is on its way")}
          description={t(
            "desktop.about.proHint",
            "The audie you use today stays free. Want an email when Pro is out?",
          )}
        >
          <PageButton page="waitlist" />
        </SettingsRow>
      </SettingsSection>
      <SettingsSection
        title={t("desktop.about.openSource", "Open source")}
        description={t(
          "desktop.about.openSourceHint",
          "Built on Handy, Parrot and others, under the MIT License.",
        )}
      >
        <SettingsRow label={t("desktop.about.source", "Source code")}>
          <PageButton page="source" />
        </SettingsRow>
        <SettingsRow
          label={t("desktop.about.licenses", "Credits and licenses")}
        >
          <PageButton page="licenses" />
        </SettingsRow>
        <SettingsRow
          label={t("desktop.about.logs", "Records of what went wrong")}
          description={t(
            "desktop.about.logsHint",
            "To send along when you ask for help. They never have your texts.",
          )}
        >
          <PageButton page="logs" />
        </SettingsRow>
      </SettingsSection>
    </>
  );
}

function UpdateText() {
  const { t } = useTranslation();
  const update = useLive("update", commands.updateState);
  return (
    <span aria-live="polite">
      {(() => {
        switch (update?.kind) {
          case "checking":
            return t("desktop.about.checking", "Looking for a new version…");
          case "upToDate":
            return t("desktop.about.upToDate", "This is the newest version.");
          case "available":
            return t("desktop.about.available", "Version {{version}} is out.", {
              version: update.version,
            });
          case "installing":
            return update.percent === null
              ? t("desktop.about.installing", "Installing…")
              : t(
                  "desktop.about.installingPercent",
                  "Installing… {{percent}}%",
                  {
                    percent: update.percent,
                  },
                );
          case "failed":
            return errorText(update.error);
          default:
            return null;
        }
      })()}
    </span>
  );
}

function UpdateButton() {
  const { t } = useTranslation();
  const update = useLive("update", commands.updateState);
  const { run } = useAction();
  if (update?.kind !== "available") {
    return (
      <Button
        variant="secondary"
        disabled={update?.kind === "checking" || update?.kind === "installing"}
        onClick={() => void run(commands.updateCheck)}
      >
        {t("desktop.about.check", "Check now")}
      </Button>
    );
  }
  if (update.byHand) return <PageButton page="download" />;
  return (
    <Button onClick={() => void run(commands.updateInstall)}>
      {t("desktop.about.install", "Install and reopen")}
    </Button>
  );
}

function PageButton({ page }: { page: Page }) {
  const { t } = useTranslation();
  const { run } = useAction();
  return (
    <Button
      variant="secondary"
      onClick={() => void run(() => commands.pageOpen(page))}
    >
      {page === "download"
        ? t("desktop.about.download", "Download")
        : t("desktop.about.open", "Open")}
    </Button>
  );
}
