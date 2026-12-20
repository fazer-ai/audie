import React, { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { SettingContainer } from "../ui/SettingContainer";
import { useSettings } from "../../hooks/useSettings";
import type { WordHighlightColor, WordHighlightStyle } from "@/bindings";
import { HighlightedText } from "@/components/reading/HighlightedText";
import {
  HIGHLIGHT_COLORS,
  HIGHLIGHT_STYLES,
  PALETTE,
  highlightColorOf,
  highlightStyleOf,
} from "@/lib/reading/highlightStyle";

interface WordHighlightLookProps {
  grouped?: boolean;
}

/** How long the preview keeps each word lit. */
const PREVIEW_STEP_MS = 650;

/**
 * Keys that move through a radio group: arrows go to the next or previous
 * option, wrapping around, and pick it, as native radios do. In a right to
 * left layout the row runs the other way, so the horizontal arrows flip.
 */
export function radioStep(key: string, rtl = false): number {
  const forward = rtl ? "ArrowLeft" : "ArrowRight";
  const back = rtl ? "ArrowRight" : "ArrowLeft";
  if (key === forward || key === "ArrowDown") return 1;
  if (key === back || key === "ArrowUp") return -1;
  return 0;
}

interface RadioGroupProps<T extends string> {
  options: readonly T[];
  selected: T;
  onSelect: (value: T) => void;
  label: string;
  disabled: boolean;
  /** The accessible name of each option. */
  optionLabel: (value: T) => string;
  renderOption: (value: T, checked: boolean) => React.ReactNode;
  optionClassName: (checked: boolean) => string;
  className?: string;
}

/** A row of buttons that act as one radio group, with one tab stop. */
function RadioRow<T extends string>({
  options,
  selected,
  onSelect,
  label,
  disabled,
  optionLabel,
  renderOption,
  optionClassName,
  className,
}: RadioGroupProps<T>) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const tabStop = Math.max(0, options.indexOf(selected));

  const onKeyDown = (event: React.KeyboardEvent, index: number) => {
    const rtl = getComputedStyle(event.currentTarget).direction === "rtl";
    const step = radioStep(event.key, rtl);
    if (step === 0) return;
    event.preventDefault();
    const next = (index + step + options.length) % options.length;
    if (options[next] !== selected) onSelect(options[next]);
    buttons.current[next]?.focus();
  };

  return (
    <div
      role="radiogroup"
      aria-label={label}
      aria-disabled={disabled || undefined}
      className={className}
    >
      {options.map((value, index) => {
        const checked = value === selected;
        return (
          <button
            key={value}
            ref={(el) => {
              buttons.current[index] = el;
            }}
            type="button"
            role="radio"
            aria-checked={checked}
            aria-label={optionLabel(value)}
            title={optionLabel(value)}
            tabIndex={index === tabStop ? 0 : -1}
            disabled={disabled}
            data-value={value}
            className={optionClassName(checked)}
            onClick={() => {
              if (!checked) onSelect(value);
            }}
            onKeyDown={(event) => onKeyDown(event, index)}
          >
            {renderOption(value, checked)}
          </button>
        );
      })}
    </div>
  );
}

/** Word ranges of `text`, in UTF-16 units: the runs between spaces, or,
 *  in a text written without spaces (Japanese, Chinese), the words
 *  `Intl.Segmenter` finds, so the preview still moves word by word. */
export function wordRanges(
  text: string,
  locale?: string,
): { start: number; end: number }[] {
  const ranges = [];
  const re = /\S+/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text))) {
    ranges.push({ start: match.index, end: match.index + match[0].length });
  }
  // ES2022 Intl, which the TypeScript lib here does not declare.
  const Segmenter = (
    Intl as unknown as {
      Segmenter?: new (
        locale: string | undefined,
        options: { granularity: "word" },
      ) => {
        segment(text: string): Iterable<{
          segment: string;
          index: number;
          isWordLike?: boolean;
        }>;
      };
    }
  ).Segmenter;
  if (ranges.length > 1 || !Segmenter) return ranges;
  const words = [];
  for (const part of new Segmenter(locale, { granularity: "word" }).segment(
    text,
  )) {
    if (part.isWordLike)
      words.push({ start: part.index, end: part.index + part.segment.length });
  }
  return words.length > 1 ? words : ranges;
}

/**
 * The style and color of the lit word, with a live preview on the
 * overlay's dark surface. Disabled while word highlighting is off.
 */
export const WordHighlightLook: React.FC<WordHighlightLookProps> = React.memo(
  ({ grouped = false }) => {
    const { t, i18n } = useTranslation();
    // The buttons stay enabled while a choice is saved: disabling the one
    // that just took focus from an arrow key would drop the focus.
    const { getSetting, updateSetting } = useSettings();

    const wordHighlight = getSetting("word_highlight") ?? true;
    const style = highlightStyleOf(getSetting("word_highlight_style"));
    const color = highlightColorOf(getSetting("word_highlight_color"));
    const disabled = !wordHighlight;
    const needsWord = disabled
      ? ` ${t("settings.reading.highlightNeedsWord")}`
      : "";

    const sample = t("settings.reading.highlightPreview.sample");
    const words = useMemo(
      () => wordRanges(sample, i18n.language),
      [sample, i18n.language],
    );
    const [step, setStep] = useState(0);
    // The preview only moves while someone can see it: the settings window
    // stays mounted when it hides to the tray.
    const previewRef = useRef<HTMLDivElement>(null);
    const [onScreen, setOnScreen] = useState(true);
    const [pageVisible, setPageVisible] = useState(
      typeof document === "undefined" || document.visibilityState !== "hidden",
    );
    useEffect(() => {
      const onVisibility = () =>
        setPageVisible(document.visibilityState !== "hidden");
      document.addEventListener("visibilitychange", onVisibility);
      return () =>
        document.removeEventListener("visibilitychange", onVisibility);
    }, []);
    useEffect(() => {
      const el = previewRef.current;
      if (!el || typeof IntersectionObserver === "undefined") return;
      const observer = new IntersectionObserver((entries) => {
        setOnScreen(entries.some((entry) => entry.isIntersecting));
      });
      observer.observe(el);
      return () => observer.disconnect();
    }, []);
    const animate = !disabled && onScreen && pageVisible;
    useEffect(() => {
      if (!animate || words.length === 0) return;
      const timer = window.setInterval(
        () => setStep((current) => (current + 1) % words.length),
        PREVIEW_STEP_MS,
      );
      return () => window.clearInterval(timer);
    }, [animate, words.length]);
    const word = words[step % Math.max(words.length, 1)] ?? null;

    const chip = (checked: boolean) =>
      `px-3 py-1 text-sm rounded-lg border transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary ${
        checked
          ? "border-logo-primary bg-logo-primary/15 font-semibold"
          : "border-mid-gray/40 enabled:hover:border-logo-primary enabled:hover:bg-logo-primary/10"
      } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`;

    const swatch = (checked: boolean) =>
      `w-7 h-7 rounded-full flex items-center justify-center border-2 transition-transform focus:outline-none focus-visible:ring-2 focus-visible:ring-logo-primary focus-visible:ring-offset-2 focus-visible:ring-offset-background ${
        checked ? "border-text" : "border-transparent enabled:hover:scale-110"
      } ${disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer"}`;

    return (
      <>
        <SettingContainer
          title={t("settings.reading.highlightStyle.title")}
          description={`${t("settings.reading.highlightStyle.description")}${needsWord}`}
          descriptionMode="tooltip"
          grouped={grouped}
          disabled={disabled}
        >
          <RadioRow<WordHighlightStyle>
            options={HIGHLIGHT_STYLES}
            selected={style}
            onSelect={(value) => updateSetting("word_highlight_style", value)}
            label={t("settings.reading.highlightStyle.title")}
            disabled={disabled}
            optionLabel={(value) =>
              t(`settings.reading.highlightStyle.options.${value}`)
            }
            renderOption={(value) =>
              t(`settings.reading.highlightStyle.options.${value}`)
            }
            optionClassName={chip}
            className="flex gap-2"
          />
        </SettingContainer>
        <SettingContainer
          title={t("settings.reading.highlightColor.title")}
          description={`${t("settings.reading.highlightColor.description")}${needsWord}`}
          descriptionMode="tooltip"
          grouped={grouped}
          disabled={disabled}
        >
          <RadioRow<WordHighlightColor>
            options={HIGHLIGHT_COLORS}
            selected={color}
            onSelect={(value) => updateSetting("word_highlight_color", value)}
            label={t("settings.reading.highlightColor.title")}
            disabled={disabled}
            optionLabel={(value) =>
              t(`settings.reading.highlightColor.colors.${value}`)
            }
            renderOption={(value) => (
              <span
                aria-hidden="true"
                className="block w-5 h-5 rounded-full"
                style={{ background: PALETTE[value].dark.underline }}
              />
            )}
            optionClassName={swatch}
            className="flex gap-1.5"
          />
        </SettingContainer>
        <SettingContainer
          title={t("settings.reading.highlightPreview.title")}
          description={t("settings.reading.highlightPreview.description")}
          descriptionMode="tooltip"
          grouped={grouped}
          layout="stacked"
        >
          {/* The overlay's surface, so the preview shows what a read
              looks like there. */}
          <div
            ref={previewRef}
            className="word-highlight-preview rounded-xl px-3.5 py-3"
            role="img"
            aria-label={`${t("settings.reading.highlightPreview.title")}: ${sample}`}
            style={{
              background: "rgba(15, 15, 20, 0.92)",
              color: "rgba(255, 255, 255, 0.92)",
              fontSize: 13,
              lineHeight: "19px",
              fontFamily:
                '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif',
            }}
          >
            <span aria-hidden="true">
              <HighlightedText
                text={sample}
                sentence={{ start: 0, end: sample.length }}
                word={word ? { ...word, source: "engine" } : null}
                wordHighlight={wordHighlight}
                highlightStyle={style}
                highlightColor={color}
                surface="dark"
              />
            </span>
          </div>
        </SettingContainer>
      </>
    );
  },
);
