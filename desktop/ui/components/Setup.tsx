import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { SettingsSection } from "@/client/components/SettingsSection";
import type { Model_Serialize as Model } from "@/desktop/bindings.gen";
import { ModelRow } from "@/desktop/components/ModelRow";
import { PermissionRow } from "@/desktop/components/PermissionRow";
import { useBackend } from "@/desktop/lib/backend";
import { isMissing, needsOf, type Uses } from "@/desktop/lib/needs";

// What is left before it works, for who skipped the first steps. It is gone once it is done. `model`
// is the one to get when nothing can speak or listen without it.
export function Setup({ uses, model }: { uses: Uses; model?: Model }) {
  const { t } = useTranslation();
  const { info, status, change } = useBackend();
  const missing = needsOf(info.platform, status.permissions, uses).filter(
    (kind) => isMissing(status.permissions[kind]),
  );
  if (missing.length === 0 && !model) return null;
  return (
    <SettingsSection
      title={t("desktop.setup.title", "What is missing")}
      description={t(
        "desktop.setup.hint",
        "audie needs this before it can work.",
      )}
      footer={
        <Button
          variant="ghost"
          size="sm"
          onClick={() =>
            void change((s) => ({
              ...s,
              onboarding: { step: "downloads", ...uses },
            }))
          }
        >
          {t("desktop.setup.steps", "Show me step by step")}
        </Button>
      }
    >
      {missing.map((kind) => (
        <PermissionRow key={kind} kind={kind} />
      ))}
      {model && <ModelRow model={model} />}
    </SettingsSection>
  );
}
