import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { cn } from "@/client/lib/utils";
import { Brand } from "@/desktop/components/Brand";
import { LanguageMenu } from "@/desktop/components/LanguageMenu";
import { NoticeBar } from "@/desktop/components/NoticeBar";

export interface Steps {
  at: number;
  count: number;
  // Missing on the first one.
  onBack?: () => void;
  onNext: () => void;
  onLeave: () => void;
}

// One step alone in the window: what it is about, and the way on in the same place every time.
export function Page({
  steps,
  title,
  description,
  next,
  isNextDisabled = false,
  hint,
  children,
}: {
  steps: Steps;
  title: string;
  description?: string;
  // The label of the main button. It is "Continue" when missing.
  next?: string;
  isNextDisabled?: boolean;
  // Why the main button cannot be pressed yet, or what happens if it is.
  hint?: string;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const { at, count, onBack, onNext, onLeave } = steps;
  const isLast = at === count - 1;
  return (
    <div className="bg-bg-secondary flex h-dvh flex-col">
      <header className="flex items-center justify-between px-6 pt-5">
        <Brand />
        <div className="flex items-center gap-2">
          {!isLast && (
            <Button variant="ghost" onClick={onLeave}>
              {t("desktop.onboarding.leave", "Resume later")}
            </Button>
          )}
          <LanguageMenu />
        </div>
      </header>
      <main className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex min-h-full max-w-xl flex-col justify-center gap-4 px-6 py-4">
          <div className="flex flex-col gap-1.5">
            <h1 className="text-text-primary text-2xl font-semibold text-balance">
              {title}
            </h1>
            {description && (
              <p className="text-text-secondary text-sm">{description}</p>
            )}
          </div>
          <NoticeBar />
          {children}
        </div>
      </main>
      <footer className="border-border flex min-h-16 items-center gap-4 border-t px-6 py-3">
        <div
          role="img"
          aria-label={t(
            "desktop.onboarding.progress",
            "Step {{at}} of {{all}}",
            {
              at: at + 1,
              all: count,
            },
          )}
          className="flex gap-1.5"
        >
          {Array.from({ length: count }, (_, index) => (
            <span
              // biome-ignore lint/suspicious/noArrayIndexKey: the dots are their positions
              key={index}
              className={cn("bg-border h-1.5 w-1.5 rounded-full", {
                "bg-accent-solid": index <= at,
                "w-4": index === at,
              })}
            />
          ))}
        </div>
        <p className="text-text-muted min-w-0 flex-1 text-right text-sm">
          {hint}
        </p>
        <div className="flex shrink-0 gap-2">
          {onBack && (
            <Button variant="ghost" size="lg" onClick={onBack}>
              {t("desktop.onboarding.back", "Back")}
            </Button>
          )}
          <Button size="lg" disabled={isNextDisabled} onClick={onNext}>
            {next ?? t("desktop.onboarding.next", "Continue")}
          </Button>
        </div>
      </footer>
    </div>
  );
}
