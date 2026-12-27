import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { useBackend } from "@/desktop/lib/backend";
import { useNavigate } from "@/desktop/lib/navigation";
import { isSetUp } from "@/desktop/lib/services";

// The way to the AI section, under something that needs it and before it is set up.
export function AssistantMissing() {
  const { t } = useTranslation();
  const { assistant } = useBackend().settings;
  const goTo = useNavigate();
  if (isSetUp(assistant)) return null;
  return (
    <div
      role="note"
      className="bg-bg-tertiary flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm"
    >
      <span className="text-text-primary">
        {t(
          "desktop.assistant.missing",
          "To work, it needs an AI service, yours or on this computer.",
        )}
      </span>
      <Button variant="secondary" size="sm" onClick={() => goTo("assistant")}>
        {t("desktop.assistant.setUp", "Set up the AI")}
      </Button>
    </div>
  );
}
