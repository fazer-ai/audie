import { cn } from "@/client/lib/utils";
import { Mark } from "./Brand";

// A button that sits on it.
export const ON_BANNER =
  "text-accent-foreground hover:bg-white/15 hover:text-accent-foreground";

// Half of a sound wave, from the symbol out. The other half mirrors it.
const WAVE = [44, 72, 100, 60, 84, 48, 68, 36, 52, 28, 40, 20, 28, 14, 18, 10];

// The voice of audie around its symbol, for what is about audie Pro.
export function ProBanner({
  bars = WAVE.length,
  isMoving = false,
  className,
}: {
  // How many on each side, for where the wave has to end sooner.
  bars?: number;
  isMoving?: boolean;
  className?: string;
}) {
  const half = (isMirrored: boolean) => (
    <div
      className={cn(
        "flex h-1/2 min-w-0 flex-1 items-center gap-1 overflow-hidden",
        isMirrored && "flex-row-reverse",
      )}
    >
      {WAVE.slice(0, bars).map((height, index) => (
        <span
          // biome-ignore lint/suspicious/noArrayIndexKey: the bars never change places
          key={index}
          className={cn("w-1 shrink-0 rounded-full bg-current", {
            "motion-safe:animate-pulse": isMoving,
          })}
          style={{
            height: `${height}%`,
            opacity: 0.65 * (1 - index / (bars + 1)),
            animationDelay: `${index * 120}ms`,
          }}
        />
      ))}
    </div>
  );
  return (
    <div
      aria-hidden="true"
      className={cn(
        "from-accent-solid to-accent-solid-hover text-accent-foreground flex items-center gap-3 overflow-hidden bg-linear-to-br",
        className,
      )}
    >
      {half(true)}
      <Mark className="h-1/2 shrink-0" />
      {half(false)}
    </div>
  );
}
