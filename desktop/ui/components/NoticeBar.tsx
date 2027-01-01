import { X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import {
  commands,
  type Notice_Serialize as Notice,
} from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { errorText } from "@/desktop/lib/errors";
import i18n from "@/desktop/lib/i18n";
import { noticeText } from "@/desktop/lib/notices";
import { isWorthReporting, useReport } from "@/desktop/lib/report";
import { useAction } from "@/desktop/lib/useAction";

// The last thing that went wrong or needs to be known, until it is closed or something else starts.
export function NoticeBar() {
  const { t } = useTranslation();
  const { notice } = useBackend().status;
  const report = useReport();
  const { run, isRunning } = useAction();
  if (!notice) return null;
  const { title, detail, isRefusal } = textsOf(notice);
  return (
    <div
      role="status"
      className="border-border bg-bg-tertiary flex items-center gap-2 rounded-lg border px-4 py-3"
    >
      <div className="mr-1 min-w-0 flex-1 text-sm">
        <p className="text-text-primary font-medium">{title}</p>
        {detail && <p className="text-text-secondary mt-0.5">{detail}</p>}
      </div>
      {isRefusal && (
        <Button
          variant="secondary"
          size="sm"
          loading={isRunning}
          onClick={() => void run(commands.askAboutScreenAgain)}
        >
          {t("desktop.notices.askAgain", "Ask again")}
        </Button>
      )}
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

// A refusal the system keeps says what the button does, instead of to try again.
function textsOf(notice: Notice) {
  const { t } = i18n;
  const { error } = notice;
  if (error?.code === "screen_refused") {
    return {
      title: errorText(error),
      detail: t(
        "desktop.notices.screenRefused",
        "The system keeps your refusal and won't ask again by itself.",
      ),
      isRefusal: true,
    };
  }
  if (error?.code === "screen_refused_shared") {
    return {
      title: errorText(error),
      detail: t(
        "desktop.notices.screenRefusedShared",
        "The system keeps your refusal and won't ask again by itself. If you click the button, other apps you refused may ask again too.",
      ),
      isRefusal: true,
    };
  }
  return { title: noticeText(notice), detail: error && errorText(error) };
}
