import { X } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { type ProCard as Card, commands } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { useAction } from "@/desktop/lib/useAction";

const HOUR = 3_600_000;

// Whether this opening of the window shows the card: the second one after the first steps does, and
// the first one does after an hour. It lives above the steps, which can come back in the same window.
export function useProCard(): boolean {
  const { settings, change } = useBackend();
  const { proCard, onboarding } = settings;
  const [wasDue] = useState(proCard === "due");
  const [isHourOver, setIsHourOver] = useState(false);
  const isFirstUse = proCard === "new" && onboarding.step === "finished";
  useEffect(() => {
    const timer = setTimeout(() => setIsHourOver(true), HOUR);
    return () => clearTimeout(timer);
  }, []);
  useEffect(() => {
    if (isFirstUse) {
      void change((s) =>
        s.proCard === "new" ? { ...s, proCard: "due" satisfies Card } : s,
      );
    }
  }, [isFirstUse, change]);
  return proCard !== "closed" && (wasDue || isHourOver);
}

export function ProCard() {
  const { t } = useTranslation();
  const { change } = useBackend();
  const { run, isRunning } = useAction();
  const titleId = useId();
  const close = () => void change((s) => ({ ...s, proCard: "closed" }));
  return (
    <section
      aria-labelledby={titleId}
      className="border-border bg-bg-secondary mb-2 flex flex-col gap-2 rounded-lg border p-3"
    >
      <div className="flex items-start gap-1">
        <h2
          id={titleId}
          className="text-text-primary min-w-0 flex-1 text-sm font-medium"
        >
          {t("desktop.pro.title", "audie Pro is on its way")}
        </h2>
        <Button
          variant="ghost"
          size="sm"
          className="-mt-1 -mr-1.5 w-7 px-0"
          aria-label={t("desktop.pro.close", "Close")}
          onClick={close}
        >
          <X aria-hidden="true" />
        </Button>
      </div>
      <p className="text-text-secondary text-xs">
        {t("desktop.pro.hint", "Want to know when it’s out?")}
      </p>
      <Button
        variant="secondary"
        size="sm"
        disabled={isRunning}
        onClick={async () => {
          if (await run(() => commands.pageOpen("waitlist"))) close();
        }}
      >
        {t("desktop.pro.join", "Let me know")}
      </Button>
    </section>
  );
}
