import type { WordHighlightColor, WordHighlightStyle } from "@/bindings";

/**
 * The look of the word being read: a style (underline or marker) and a
 * color from a fixed palette. A free color is not offered because the text
 * on a marker fill needs a color paired with it, and a color picked freely
 * could vanish on the dark overlay or on a light reading window.
 */

export const HIGHLIGHT_STYLES: readonly WordHighlightStyle[] = [
  "underline",
  "marker",
];

export const HIGHLIGHT_COLORS: readonly WordHighlightColor[] = [
  "blue",
  "yellow",
  "green",
  "pink",
  "orange",
  "purple",
];

export const DEFAULT_HIGHLIGHT_STYLE: WordHighlightStyle = "underline";
export const DEFAULT_HIGHLIGHT_COLOR: WordHighlightColor = "blue";

/**
 * The surface the text sits on: the overlay is always dark, the reading
 * window follows the app theme.
 */
export type ReadingSurface = "dark" | "light";

/** The colors of one palette entry on one surface, all opaque. */
export interface SurfaceColors {
  /** Under a word timed by the engine. Half of it under an estimated one. */
  underline: string;
  /** Marker fill behind a word timed by the engine. */
  marker: string;
  /** Text on `marker`. */
  markerText: string;
  /** Lighter marker fill behind an estimated word. */
  markerEstimated: string;
  /** Text on `markerEstimated`. */
  markerEstimatedText: string;
}

/**
 * What each surface looks like under the lit sentence, where the word is,
 * and its ordinary text color. The palette's contrast is checked against
 * these (tests/unit/highlightStyle.test.ts).
 */
export const SURFACES: Record<
  ReadingSurface,
  { sentence: string; text: string }
> = {
  // The overlay: rgba(15, 15, 20, 0.92) with rgba(255, 255, 255, 0.12) on
  // top for the sentence, over a black desktop (the darkest case).
  dark: { sentence: "#2b2b2f", text: "#ffffff" },
  // App.css light theme: --color-background with a faint gray sentence.
  light: { sentence: "#ececec", text: "#0f0f0f" },
};

/** How much of the marker color the estimated fill keeps. */
const ESTIMATED_MARKER_SHARE = { dark: 0.4, light: 0.6 } as const;

const DARK_MARKER_TEXT = "#111114";
const LIGHT_MARKER_TEXT = "#0f0f0f";

/** Underline and marker per color, before the estimated fill is derived. */
const BASE: Record<
  WordHighlightColor,
  Record<ReadingSurface, { underline: string; marker: string }>
> = {
  // The brand blue of App.css (#409cff dark, #0071e3 light).
  blue: {
    dark: { underline: "#409cff", marker: "#5aa9ff" },
    light: { underline: "#0071e3", marker: "#b3d7ff" },
  },
  yellow: {
    dark: { underline: "#ffd60a", marker: "#ffd60a" },
    light: { underline: "#a67c00", marker: "#ffe566" },
  },
  green: {
    dark: { underline: "#30d158", marker: "#4cd964" },
    light: { underline: "#1d8a3a", marker: "#b4ecbe" },
  },
  pink: {
    dark: { underline: "#ff6eb4", marker: "#ff85c0" },
    light: { underline: "#c8246b", marker: "#ffc2dc" },
  },
  orange: {
    dark: { underline: "#ff9f0a", marker: "#ffa733" },
    light: { underline: "#c25700", marker: "#ffcf99" },
  },
  purple: {
    dark: { underline: "#bf5af2", marker: "#c98bff" },
    light: { underline: "#8a3fb8", marker: "#dcc6f7" },
  },
};

type Rgb = [number, number, number];

export function hexToRgb(hex: string): Rgb {
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

function rgbToHex(rgb: Rgb): string {
  return `#${rgb.map((c) => Math.round(c).toString(16).padStart(2, "0")).join("")}`;
}

/** `share` of `fg` laid over `bg`, as an opaque color. */
export function mix(fg: string, bg: string, share: number): string {
  const a = hexToRgb(fg);
  const b = hexToRgb(bg);
  return rgbToHex(a.map((c, i) => c * share + b[i] * (1 - share)) as Rgb);
}

function surfaceColors(
  color: WordHighlightColor,
  surface: ReadingSurface,
): SurfaceColors {
  const base = BASE[color][surface];
  return {
    underline: base.underline,
    marker: base.marker,
    markerText: surface === "dark" ? DARK_MARKER_TEXT : LIGHT_MARKER_TEXT,
    markerEstimated: mix(
      base.marker,
      SURFACES[surface].sentence,
      ESTIMATED_MARKER_SHARE[surface],
    ),
    markerEstimatedText: SURFACES[surface].text,
  };
}

export const PALETTE: Record<
  WordHighlightColor,
  Record<ReadingSurface, SurfaceColors>
> = Object.fromEntries(
  HIGHLIGHT_COLORS.map((color) => [
    color,
    {
      dark: surfaceColors(color, "dark"),
      light: surfaceColors(color, "light"),
    },
  ]),
) as Record<WordHighlightColor, Record<ReadingSurface, SurfaceColors>>;

/**
 * Drawing over another app's text, from a word's rectangle only (AX word
 * bounds in a click-through window). That text cannot be recolored, so
 * the marker is a translucent fill laid over it, and the underline is a
 * bar under the rectangle. `surface` is the app's appearance.
 */
export interface InPlaceColors {
  /** Fill color of the marker, opaque, drawn at `fillAlpha`. */
  fill: string;
  fillAlpha: number;
  /** `fill` at `fillAlpha`, ready for CSS or a canvas. */
  fillRgba: string;
  /** Alpha of the fill for an estimated word: lighter. */
  fillAlphaEstimated: number;
  underline: string;
  /** Thickness of the underline bar, in CSS pixels. */
  underlineThickness: number;
  /** Alpha of the underline bar for an estimated word. */
  underlineAlphaEstimated: number;
}

/**
 * The text and background of a typical app in each appearance, which the
 * in-place values are checked against: the text under the fill must keep
 * 4.5:1 (tests/unit/highlightStyle.test.ts).
 */
export const APP_SURFACES: Record<
  ReadingSurface,
  { background: string; text: string }
> = {
  dark: { background: "#1e1e1e", text: "#e5e5e5" },
  light: { background: "#ffffff", text: "#1d1d1f" },
};

const IN_PLACE_FILL_ALPHA = { dark: 0.35, light: 0.4 } as const;
const IN_PLACE_UNDERLINE_THICKNESS = 3;

function inPlaceColors(
  color: WordHighlightColor,
  surface: ReadingSurface,
): InPlaceColors {
  // A dark app takes the vivid marker, a light app the vivid underline
  // color: a pastel at 40% would barely show on white.
  const fill =
    surface === "dark" ? BASE[color].dark.marker : BASE[color].dark.underline;
  const fillAlpha = IN_PLACE_FILL_ALPHA[surface];
  const [r, g, b] = hexToRgb(fill);
  return {
    fill,
    fillAlpha,
    fillRgba: `rgba(${r}, ${g}, ${b}, ${fillAlpha})`,
    fillAlphaEstimated: fillAlpha / 2,
    underline: BASE[color][surface].underline,
    underlineThickness: IN_PLACE_UNDERLINE_THICKNESS,
    underlineAlphaEstimated: 0.5,
  };
}

export const IN_PLACE_PALETTE: Record<
  WordHighlightColor,
  Record<ReadingSurface, InPlaceColors>
> = Object.fromEntries(
  HIGHLIGHT_COLORS.map((color) => [
    color,
    {
      dark: inPlaceColors(color, "dark"),
      light: inPlaceColors(color, "light"),
    },
  ]),
) as Record<WordHighlightColor, Record<ReadingSurface, InPlaceColors>>;

/** A stored style, or the default for anything unknown. */
export function highlightStyleOf(value: unknown): WordHighlightStyle {
  return HIGHLIGHT_STYLES.includes(value as WordHighlightStyle)
    ? (value as WordHighlightStyle)
    : DEFAULT_HIGHLIGHT_STYLE;
}

/** A stored color, or the default for anything outside the palette. */
export function highlightColorOf(value: unknown): WordHighlightColor {
  return HIGHLIGHT_COLORS.includes(value as WordHighlightColor)
    ? (value as WordHighlightColor)
    : DEFAULT_HIGHLIGHT_COLOR;
}

/** The class on the root of the lit text that picks the style. */
export function highlightStyleClass(style: WordHighlightStyle): string {
  return `hl-style-${highlightStyleOf(style)}`;
}

/**
 * The CSS variables the lit text reads, for a color on a surface.
 * Translucent values are written as rgba() so no view needs color-mix(),
 * which the WebKit of macOS 13.0 lacks.
 */
export function highlightVariables(
  color: WordHighlightColor,
  surface: ReadingSurface,
): Record<string, string> {
  const colors = PALETTE[highlightColorOf(color)][surface];
  const [r, g, b] = hexToRgb(colors.underline);
  return {
    "--hl-underline": colors.underline,
    "--hl-underline-estimated": `rgba(${r}, ${g}, ${b}, 0.5)`,
    "--hl-marker": colors.marker,
    "--hl-marker-text": colors.markerText,
    "--hl-marker-estimated": colors.markerEstimated,
    "--hl-marker-estimated-text": colors.markerEstimatedText,
  };
}

/** WCAG 2 relative luminance. */
export function luminance(hex: string): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = hexToRgb(hex);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** WCAG 2 contrast ratio of two opaque colors. */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
