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

/**
 * The marker: a yellow highlighter, the one strong highlight (Gabriel's
 * decision, 20/12/2026). A saved style stays as it is.
 */
export const DEFAULT_HIGHLIGHT_STYLE: WordHighlightStyle = "marker";
/**
 * Yellow, the classic highlighter: the source text stays selected while
 * it is read in place, and the system selection is blue by default, so a
 * blue marker would vanish into it.
 */
export const DEFAULT_HIGHLIGHT_COLOR: WordHighlightColor = "yellow";

/**
 * The surface the text sits on: the overlay is always dark, the reading
 * window follows the app theme.
 */
export type ReadingSurface = "dark" | "light";

/**
 * The colors of one palette entry on one surface, all opaque. Every word
 * gets the same look, timed by the engine or estimated: one strong
 * highlight reads clearer than two strengths of it (Gabriel's decision,
 * 19/12/2026). The timing source stays in the data only.
 */
export interface SurfaceColors {
  /** Under the word. */
  underline: string;
  /** Marker fill behind the word. */
  marker: string;
  /** Text on `marker`. */
  markerText: string;
}

/**
 * The background each surface puts behind the word, and its ordinary text
 * color. The palette's contrast is checked against these
 * (tests/unit/highlightStyle.test.ts). The sentence being read has no
 * background of its own.
 */
export const SURFACES: Record<
  ReadingSurface,
  { background: string; text: string }
> = {
  // The lightest dark surface: App.css dark theme --color-background (the
  // overlay is darker still).
  dark: { background: "#2c2c2e", text: "#ffffff" },
  // App.css light theme --color-background.
  light: { background: "#fbfbfb", text: "#0f0f0f" },
};

const DARK_MARKER_TEXT = "#111114";
const LIGHT_MARKER_TEXT = "#0f0f0f";

/** Underline and marker per color. */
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
 * bar under the rectangle. `surface` is the app's appearance. Only the
 * word is drawn, with no sentence shading. With no word to place (word
 * highlight off, or a chunk rewritten by the LLM), the sentence's lines
 * take the fill instead, as the one highlight.
 */
export interface InPlaceColors {
  /** Fill color of the marker, opaque, drawn at `fillAlpha`. */
  fill: string;
  fillAlpha: number;
  /** `fill` at `fillAlpha`, ready for CSS or a canvas. */
  fillRgba: string;
  underline: string;
  /** Thickness of the underline bar, in CSS pixels. */
  underlineThickness: number;
  /**
   * The source text stays selected while it is read. When the system
   * selection color is close in hue to `fill`, or the fill laid over it
   * barely changes its brightness (every fill over a light selection), the
   * fill gets a two tone outline so it does not vanish into the selection
   * (`needs_outline` in src-tauri/src/in_place/geometry.rs): `outlineInner` on
   * its edge and `outlineOuter` around that. One of the two stands out
   * whatever the app draws under it, a light page in a dark system
   * included, which the panel cannot see.
   */
  outlineInner: string;
  outlineOuter: string;
  /** Width of each tone of the outline, in points. */
  outlineWidth: number;
  /**
   * The strong marker: `solid` drawn opaque over the word, and the word
   * drawn again on it in `ink`, in the app's own font and size (Gabriel's
   * decision, 20/12/2026). The text being read stays selected, and a
   * translucent fill over the selection mixes with it into a muddy tone,
   * so the marker covers the selection and carries the text itself. When
   * the app gives no font, or the word redrawn in it would not land on
   * the original, the panel falls back to the translucent `fill`.
   */
  solid: string;
  ink: string;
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
const IN_PLACE_OUTLINE_WIDTH = 1;
const IN_PLACE_OUTLINE = { inner: "#1d1d1f", outer: "#ffffff" } as const;
/** Near black: dark text on a vivid marker, as on paper. */
const IN_PLACE_INK = "#111114";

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
    underline: BASE[color][surface].underline,
    underlineThickness: IN_PLACE_UNDERLINE_THICKNESS,
    outlineInner: IN_PLACE_OUTLINE.inner,
    outlineOuter: IN_PLACE_OUTLINE.outer,
    outlineWidth: IN_PLACE_OUTLINE_WIDTH,
    // The vivid marker of the dark surface in any app: opaque, it shows on
    // white, on black and over the selection alike.
    solid: BASE[color].dark.marker,
    ink: IN_PLACE_INK,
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
 */
export function highlightVariables(
  color: WordHighlightColor,
  surface: ReadingSurface,
): Record<string, string> {
  const colors = PALETTE[highlightColorOf(color)][surface];
  return {
    "--hl-underline": colors.underline,
    "--hl-marker": colors.marker,
    "--hl-marker-text": colors.markerText,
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
