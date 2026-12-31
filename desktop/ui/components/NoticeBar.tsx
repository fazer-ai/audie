import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { commands } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import { noticeText } from "@/desktop/lib/notices";
import { isWorthReporting, useReport } from "@/desktop/lib/report";

// The last thing that went wrong or needs to be known, until it is closed or something else starts.
export function NoticeBar() {
  const { t } = useTranslation();
  const { notice } = useBackend().status;
  const report = useReport();
  if (!notice) return null;
  return (
    <div
      role="status"
      className="border-border bg-bg-tertiary flex items-center gap-2 rounded-lg border px-4 py-3"
    >
      <div className="mr-1 min-w-0 flex-1 text-sm">
        <p className="text-text-primary font-medium">{noticeText(notice)}</p>
        {notice.error && (
          <p className="text-text-secondary mt-0.5">
            {errorText(notice.error)}
          </p>
        )}
      </div>
      {report && notice.error && isWorthReporting(notice.error) && (
        <Button variant="secondary" size="sm" onClick={report}>
          {t("desktop.feedback.report", "Report error")}
        </Button>
      )}
      <Button
        variant="ghost"
        size="sm"
        className="-mr-1.5 w-7 px-0"
        aria-label={t("desktop.notices.close", "Close")}
        onClick={() => void commands.dismissNotice()}
      >
        <X aria-hidden="true" />
      </Button>
    </div>
  );
}
