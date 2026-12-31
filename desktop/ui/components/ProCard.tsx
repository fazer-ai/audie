import { X } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { cn } from "@/client/lib/utils";
import type { ProCard as Card } from "@/desktop/bindings.gen";
import { useBackend } from "@/desktop/lib/backend";
import { ON_BANNER, ProBanner } from "./ProBanner";
import { Waitlist } from "./Waitlist";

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
  const titleId = useId();
  const close = () => void change((s) => ({ ...s, proCard: "closed" }));
  return (
    <section
      aria-labelledby={titleId}
      className="border-border bg-bg-secondary relative mb-2 overflow-hidden rounded-lg border"
    >
      <ProBanner bars={6} className="h-16" />
      <div className="flex flex-col gap-2 p-3">
        <h2 id={titleId} className="text-text-primary text-sm font-medium">
          {t("desktop.pro.title", "audie Pro coming soon")}
        </h2>
        <Waitlist onJoined={close} />
      </div>
      <Button
        variant="ghost"
        size="sm"
        className={cn("absolute top-1 right-1 w-7 px-0", ON_BANNER)}
        aria-label={t("desktop.pro.close", "Close")}
        onClick={close}
      >
        <X aria-hidden="true" />
      </Button>
    </section>
  );
}
