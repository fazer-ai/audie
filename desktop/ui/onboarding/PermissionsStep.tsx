import { useTranslation } from "react-i18next";
import { SettingsSection } from "@/client/components/SettingsSection";
import { PermissionRow } from "@/desktop/components/PermissionRow";
import { useBackend } from "@/desktop/lib/backend";
import { needsOf } from "@/desktop/lib/needs";
import { Page, type Steps } from "./Page";

export function PermissionsStep({ steps }: { steps: Steps }) {
  const { t } = useTranslation();
  const { info, settings, status } = useBackend();
  const { permissions } = status;
  const needs = needsOf(info.platform, permissions, settings.onboarding);
  // Allowed in some apps is enough to go on.
  const isWaiting = needs.some((kind) =>
    ["notAsked", "denied"].includes(permissions[kind]),
  );
  return (
    <Page
      steps={steps}
      title={t(
        "desktop.onboarding.permissions",
        "Let audie work in the other apps",
      )}
      description={t(
        "desktop.onboarding.permissionsHint",
        "The system asks for your permission. Press each button and follow what appears. This page updates by itself.",
      )}
      isNextDisabled={isWaiting}
      hint={
        isWaiting
          ? t("desktop.onboarding.allowAll", "Allow all of them to continue")
          : undefined
      }
    >
      <SettingsSection
        title={t("desktop.onboarding.permissionsList", "Permissions")}
      >
        {needs.map((kind) => (
          <PermissionRow key={kind} kind={kind} />
        ))}
      </SettingsSection>
    </Page>
  );
}
