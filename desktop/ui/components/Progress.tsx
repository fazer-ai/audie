import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";

// `percent` is null while there is nothing to measure, and `waiting` says what goes on then.
export function Progress({
  label,
  percent,
  waiting,
}: {
  label: string;
  percent: number | null;
  waiting: string;
}) {
  const { i18n } = useTranslation();
  return (
    <div className="flex w-32 flex-col gap-1">
      <progress
        aria-label={label}
        // The bar of the system loses its colours as soon as it gets a height.
        className={cn(
          "[&::-webkit-progress-bar]:bg-border [&::-webkit-progress-value]:bg-accent-solid h-1.5 w-full appearance-none overflow-hidden rounded-full [&::-webkit-progress-value]:rounded-full",
          percent === null &&
            "[&::-webkit-progress-bar]:bg-accent-solid/40 motion-safe:animate-pulse",
        )}
        max={100}
        value={percent ?? undefined}
      />
      <span className="text-text-muted text-right text-xs tabular-nums">
        {percent === null
          ? waiting
          : (percent / 100).toLocaleString(i18n.language, {
              style: "percent",
            })}
      </span>
    </div>
  );
}
