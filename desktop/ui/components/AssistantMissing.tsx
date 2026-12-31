import { useTranslation } from "react-i18next";
import { useBackend } from "@/desktop/lib/backend";
import { isSetUp } from "@/desktop/lib/services";

// Under something that uses the AI, while no service is connected.
export function AssistantMissing() {
  const { t } = useTranslation();
  const { assistant } = useBackend().settings;
  if (isSetUp(assistant)) return null;
  return (
    <p
      role="note"
      className="bg-bg-tertiary text-text-primary px-4 py-3 text-sm"
    >
      {t(
        "desktop.assistant.missing",
        "Connect a service and choose a model at the top of this page.",
      )}
    </p>
  );
}
