import type { CSSProperties, InputHTMLAttributes } from "react";

// A slider with the part before the thumb filled.
export function Range({
  min,
  max,
  value,
  ...props
}: Omit<
  InputHTMLAttributes<HTMLInputElement>,
  "type" | "style" | "className"
> & {
  min: number;
  max: number;
  value: number;
}) {
  const at = max > min ? (value - min) / (max - min) : 0;
  return (
    <input
      type="range"
      min={min}
      max={max}
      value={value}
      style={{ "--at": `${at * 100}%` } as CSSProperties}
      // The browser's own track turns white in the dark theme.
      // Not through cn: it takes the two "from-" for the same thing and drops one.
      className="from-accent-solid to-border [&::-webkit-slider-thumb]:bg-accent-solid block h-1.5 w-full appearance-none rounded-full bg-linear-to-r from-(percentage:--at) to-(percentage:--at) [&::-webkit-slider-thumb]:size-4 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full"
      {...props}
    />
  );
}
