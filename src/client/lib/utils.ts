import type { TFunction } from "i18next";
import { extendTailwindMerge } from "tailwind-merge";

type ClassValue = string | undefined | null | false | Record<string, boolean>;

// NOTE: in Tailwind v4 `text-sm` sets `line-height: var(--tw-leading, …)` and
// `leading-none` sets `--tw-leading`, so a `leading-*` wins over a font size
// whatever their order. tailwind-merge's default treats a later font size as
// replacing an earlier `leading-*`, which would drop `leading-none` from
// `"leading-none text-xs"` (the Avatar initials) and change the line height.
const twMerge = extendTailwindMerge({
  override: { conflictingClassGroups: { "font-size": [] } },
});

/**
 * Merges class names, filtering out falsy values, and resolves Tailwind
 * conflicts so a later class wins: `cn("p-5", className)` with `className="p-0"`
 * gives `p-0`, whatever order the stylesheet emits the two in.
 * Supports strings and objects with boolean values.
 * @example cn("base", { "active": isActive, "disabled": isDisabled })
 */
export function cn(...classes: ClassValue[]): string {
  // NOTE: tailwind-merge's default config already reads every theme token in
  // public/index.css correctly (`text-text-primary` is a color, `text-sm` a
  // size), because the theme only renames colors and keeps Tailwind's own
  // names for sizes and radii. A custom `--text-*` or `--radius-*` name would
  // need `extendTailwindMerge`; the cn tests in tests/client/lib/utils.test.ts
  // pin the current behavior.
  return twMerge(
    classes
      .flatMap((c) => {
        if (!c) return [];
        if (typeof c === "string") return c;
        return Object.entries(c)
          .filter(([, v]) => v)
          .map(([k]) => k);
      })
      .join(" "),
  );
}

// NOTE: every formatter below takes the active locale explicitly (pass
// `i18n.language` from `useTranslation()`), so a date never renders in a
// different language than the surrounding copy. Callers get "-" for a missing or
// unparseable value instead of "Invalid Date".
function toDate(value: string | Date | null | undefined): Date | null {
  if (!value) return null;
  const date = value instanceof Date ? value : new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

export function formatDate(
  value: string | Date | null | undefined,
  locale: string,
): string {
  const date = toDate(value);
  return date ? date.toLocaleDateString(locale, { dateStyle: "medium" }) : "-";
}

// Absolute date + time, for the tooltip that accompanies a relative label.
export function formatDateTime(
  value: string | Date | null | undefined,
  locale: string,
): string {
  const date = toDate(value);
  return date
    ? date.toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" })
    : "-";
}

// Largest unit whose amount the duration does not fill, walked from seconds up.
const RELATIVE_DIVISIONS: {
  amount: number;
  unit: Intl.RelativeTimeFormatUnit;
}[] = [
  { amount: 60, unit: "second" },
  { amount: 60, unit: "minute" },
  { amount: 24, unit: "hour" },
  { amount: 7, unit: "day" },
  { amount: 4.34524, unit: "week" },
  { amount: 12, unit: "month" },
  { amount: Number.POSITIVE_INFINITY, unit: "year" },
];

// "2 days ago" / "in 3 hours", in the active language. Pair it with
// formatDateTime in a <Tooltip> so the exact timestamp stays reachable.
export function formatRelativeTime(
  value: string | Date | null | undefined,
  locale: string,
): string {
  const date = toDate(value);
  if (!date) return "-";
  const formatter = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  let duration = (date.getTime() - Date.now()) / 1000;
  for (const { amount, unit } of RELATIVE_DIVISIONS) {
    if (Math.abs(duration) < amount) {
      return formatter.format(Math.round(duration), unit);
    }
    duration /= amount;
  }
  return formatter.format(Math.round(duration), "year");
}

// NOTE: #1073. The same date after a verb ("Criado …"). Intl gives Portuguese "semana passada",
// "mês passado" and "ano passado" without the preposition a sentence needs there. "ontem" and
// "há 3 horas" already fit, and so does every English form.
export function formatRelativeTimeInSentence(
  value: string | Date | null | undefined,
  locale: string,
): string {
  const text = formatRelativeTime(value, locale);
  if (!locale.startsWith("pt")) return text;
  return text
    .replace(/^semana /, "na semana ")
    .replace(/^(mês|ano) /, "no $1 ");
}

// True only for an absolute http(s) URL. Guard any value that did not come from
// the source file itself (an env var, an API response, user input) with this
// before putting it in an `href`, so a `javascript:` or `data:` scheme cannot
// ride in. Also the honest way to answer "is this link external?".
export function isSafeHttpUrl(value: string | null | undefined): boolean {
  if (!value) return false;
  try {
    const { protocol } = new URL(value);
    return protocol === "http:" || protocol === "https:";
  } catch {
    return false;
  }
}

// Maps the HTTP status of a failed fetch to the copy a load error shows. 429 gets
// its own line because "try again" is actionable advice there and misleading
// everywhere else. `fallback` lets a caller phrase the generic case for its own
// screen ("Could not load users").
export function loadErrorMessage(
  t: TFunction,
  status?: number | null,
  fallback?: string,
): string {
  if (status === 429) {
    return t(
      "common.rateLimited",
      "Too many requests. Wait a moment and try again.",
    );
  }
  return fallback ?? t("common.loadError", "Could not load data.");
}

export function getAssetUrl(path: string): string {
  if (/^https?:\/\//i.test(path)) {
    throw new Error(
      `getAssetUrl received an absolute URL (${path}). Pass a bare asset path.`,
    );
  }
  return path;
}
