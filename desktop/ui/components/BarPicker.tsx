import { useId } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";
import type { BarPlace } from "@/desktop/bindings.gen";

type Shown = Exclude<BarPlace, "nowhere">;

// A small screen, and the nine places the bar can be in it.
export function BarPicker({
  value,
  onChange,
  ...aria
}: {
  value: Shown;
  onChange: (place: Shown) => void;
  "aria-labelledby": string;
}) {
  const { t } = useTranslation();
  const name = useId();
  const places: { place: Shown; label: string; at: string }[] = [
    {
      place: "topLeft",
      label: t("desktop.bar.topLeft", "Top left"),
      at: "items-start justify-start",
    },
    {
      place: "top",
      label: t("desktop.bar.top", "Top"),
      at: "items-start justify-center",
    },
    {
      place: "topRight",
      label: t("desktop.bar.topRight", "Top right"),
      at: "items-start justify-end",
    },
    {
      place: "left",
      label: t("desktop.bar.left", "Left"),
      at: "items-center justify-start",
    },
    {
      place: "center",
      label: t("desktop.bar.center", "Center"),
      at: "items-center justify-center",
    },
    {
      place: "right",
      label: t("desktop.bar.right", "Right"),
      at: "items-center justify-end",
    },
    {
      place: "bottomLeft",
      label: t("desktop.bar.bottomLeft", "Bottom left"),
      at: "items-end justify-start",
    },
    {
      place: "bottom",
      label: t("desktop.bar.bottom", "Bottom"),
      at: "items-end justify-center",
    },
    {
      place: "bottomRight",
      label: t("desktop.bar.bottomRight", "Bottom right"),
      at: "items-end justify-end",
    },
  ];
  return (
    <div className="flex w-56 flex-col items-center gap-1.5">
      <div
        role="radiogroup"
        className="border-border-hover bg-bg-tertiary grid aspect-16/10 w-full grid-cols-3 grid-rows-3 rounded-lg border-2 p-1"
        {...aria}
      >
        {places.map(({ place, label, at }) => (
          <label
            key={place}
            title={label}
            className={cn(
              "group hover:bg-bg-hover has-focus-visible:ring-accent-solid flex cursor-pointer rounded p-1 has-focus-visible:ring-2",
              at,
            )}
          >
            <input
              type="radio"
              className="sr-only"
              name={name}
              value={place}
              checked={place === value}
              onChange={() => onChange(place)}
              aria-label={label}
            />
            <span
              aria-hidden="true"
              className={cn("h-2 rounded-full transition-all", {
                "bg-accent-solid w-10": place === value,
                "bg-border-hover group-hover:bg-text-muted w-4":
                  place !== value,
              })}
            />
          </label>
        ))}
      </div>
      <span className="text-text-secondary text-xs" aria-hidden="true">
        {places.find(({ place }) => place === value)?.label}
      </span>
    </div>
  );
}
