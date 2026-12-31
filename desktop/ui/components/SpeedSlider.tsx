import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/client/lib/utils";
import { Range } from "./Range";

const MIN = 50;
const MAX = 300;
const STEP = 5;
const MARKS = [50, 100, 150, 200, 250, 300];
// The thumb's center never reaches the ends of the track.
const THUMB_PX = 16;

// The voices are sped up to it: `VOICE_AT_NORMAL_SPEED` in desktop/crates/contract/src/settings.rs.
export const WPM_AT_NORMAL_SPEED = 250;

const wpm = (percent: number) =>
  Math.round((percent * WPM_AT_NORMAL_SPEED) / 100);
const position = (percent: number) => (percent - MIN) / (MAX - MIN);

// The value is a percentage, shown as times the normal speed and as words per minute. It is saved when
// the pointer or the key is released, not at each step.
export function SpeedSlider({
  value,
  onChange,
  ...aria
}: {
  value: number;
  onChange: (value: number) => void;
  "aria-labelledby": string;
}) {
  const { t, i18n } = useTranslation();
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    if (draft !== value) onChange(draft);
  };
  const times = (percent: number) =>
    t("desktop.reading.speedValue", "{{speed}}x", {
      speed: (percent / 100).toLocaleString(i18n.language),
    });
  const both = (percent: number) => `${times(percent)} · ${wpm(percent)} WPM`;
  return (
    // In a narrow section the value goes above the control, and the marks get the whole width.
    <div className="flex flex-col-reverse gap-x-5 @lg:flex-row">
      <div className="min-w-0 flex-1">
        <div className="my-1.5">
          <Range
            min={MIN}
            max={MAX}
            step={STEP}
            value={draft}
            aria-valuetext={both(draft)}
            onChange={(event) => setDraft(Number(event.target.value))}
            onPointerUp={commit}
            onKeyUp={commit}
            onBlur={commit}
            {...aria}
          />
        </div>
        <div className="relative h-9">
          {MARKS.map((mark) => (
            <button
              key={mark}
              type="button"
              aria-label={both(mark)}
              onClick={() => {
                setDraft(mark);
                onChange(mark);
              }}
              style={{
                left: `calc(${THUMB_PX / 2}px + (100% - ${THUMB_PX}px) * ${position(mark)})`,
              }}
              className={cn(
                "text-text-muted hover:text-text-primary absolute top-0 flex -translate-x-1/2 flex-col items-center text-xs tabular-nums",
                { "text-text-primary font-medium": mark === draft },
              )}
            >
              <span>{times(mark)}</span>
              <span>{wpm(mark)}</span>
            </button>
          ))}
        </div>
      </div>
      <output className="text-text-primary shrink-0 text-right text-sm font-medium tabular-nums @lg:w-28">
        {both(draft)}
      </output>
    </div>
  );
}
