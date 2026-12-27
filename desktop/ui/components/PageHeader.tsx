import { ChevronLeft, ChevronRight, type LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/client/components/Button";
import { Tooltip } from "@/client/components/Tooltip";

// Always on the screen: where the person is, and the way back.
export function PageHeader({
  title,
  isMac,
  canGoBack,
  canGoForward,
  onMove,
}: {
  title: string;
  isMac: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
  onMove: (by: number) => void;
}) {
  const { t } = useTranslation();
  return (
    <header className="border-border flex h-12 shrink-0 items-center gap-2 border-b px-3">
      <div className="flex">
        <Move
          icon={ChevronLeft}
          label={t("desktop.nav.back", "Back")}
          keys={isMac ? "⌘[" : "Alt+←"}
          isDisabled={!canGoBack}
          onClick={() => onMove(-1)}
        />
        <Move
          icon={ChevronRight}
          label={t("desktop.nav.forward", "Forward")}
          keys={isMac ? "⌘]" : "Alt+→"}
          isDisabled={!canGoForward}
          onClick={() => onMove(1)}
        />
      </div>
      <h1 className="text-text-primary truncate text-base font-semibold">
        {title}
      </h1>
    </header>
  );
}

function Move({
  icon: Icon,
  label,
  keys,
  isDisabled,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  keys: string;
  isDisabled: boolean;
  onClick: () => void;
}) {
  return (
    <Tooltip content={`${label} (${keys})`}>
      <Button
        variant="ghost"
        size="sm"
        aria-label={label}
        disabled={isDisabled}
        onClick={onClick}
      >
        <Icon aria-hidden="true" />
      </Button>
    </Tooltip>
  );
}
