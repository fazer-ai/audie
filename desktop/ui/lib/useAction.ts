import { useCallback, useState } from "react";
import { useTranslation } from "react-i18next";
import { useToast } from "@/client/components/Toast";
import { commands } from "@/desktop/bindings.gen";
import { errorText, toAppError } from "./errors";
import { isWorthReporting, useReport } from "./report";

// Runs a command of Rust and says in a toast when it fails. `isRunning` is for its button.
export function useAction() {
  const { showToast } = useToast();
  const { t } = useTranslation();
  const report = useReport();
  const [isRunning, setIsRunning] = useState(false);
  const run = useCallback(
    async (command: () => Promise<unknown>) => {
      setIsRunning(true);
      try {
        await command();
        return true;
      } catch (thrown) {
        const error = toAppError(thrown);
        const isOurs = isWorthReporting(error);
        if (isOurs) void commands.feedbackNote(error.code);
        const text = errorText(error);
        if (isOurs && report) {
          const label = t("desktop.feedback.report", "Report error");
          showToast(text, "error", undefined, {
            action: { label, onClick: report },
            stack: true,
          });
        } else {
          showToast(text, "error");
        }
        return false;
      } finally {
        setIsRunning(false);
      }
    },
    [showToast, report, t],
  );
  return { run, isRunning };
}
