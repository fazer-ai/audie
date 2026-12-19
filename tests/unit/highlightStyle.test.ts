import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import { HighlightedText } from "@/components/reading/HighlightedText";
import { radioStep } from "@/components/settings/WordHighlightLook";
import {
  APP_SURFACES,
  HIGHLIGHT_COLORS,
  HIGHLIGHT_STYLES,
  IN_PLACE_PALETTE,
  PALETTE,
  SURFACES,
  contrast,
  highlightColorOf,
  highlightStyleClass,
  highlightStyleOf,
  highlightVariables,
  luminance,
  mix,
  type ReadingSurface,
} from "@/lib/reading/highlightStyle";

const surfaces: ReadingSurface[] = ["dark", "light"];

describe("highlight palette contrast (WCAG 2)", () => {
  for (const color of HIGHLIGHT_COLORS) {
    for (const surface of surfaces) {
      const colors = PALETTE[color][surface];
      const { sentence } = SURFACES[surface];

      test(`${color} on ${surface}: text on the marker keeps 4.5:1`, () => {
        expect(contrast(colors.markerText, colors.marker)).toBeGreaterThan(4.5);
        expect(
          contrast(colors.markerEstimatedText, colors.markerEstimated),
        ).toBeGreaterThan(4.5);
      });

      test(`${color} on ${surface}: the underline shows on the sentence (3:1)`, () => {
        expect(contrast(colors.underline, sentence)).toBeGreaterThan(3);
      });

      test(`${color} on ${surface}: the estimated fill sits between the sentence and the marker`, () => {
        const [lo, hi] = [luminance(sentence), luminance(colors.marker)].sort(
          (a, b) => a - b,
        );
        const estimated = luminance(colors.markerEstimated);
        expect(estimated).toBeGreaterThan(lo);
        expect(estimated).toBeLessThan(hi);
        expect(colors.markerEstimated).not.toBe(colors.marker);
        expect(colors.markerEstimated).not.toBe(sentence);
      });
    }
  }

  test("the colors are distinct from each other on each surface", () => {
    for (const surface of surfaces) {
      const markers = HIGHLIGHT_COLORS.map((c) => PALETTE[c][surface].marker);
      const underlines = HIGHLIGHT_COLORS.map(
        (c) => PALETTE[c][surface].underline,
      );
      expect(new Set(markers).size).toBe(HIGHLIGHT_COLORS.length);
      expect(new Set(underlines).size).toBe(HIGHLIGHT_COLORS.length);
    }
  });

  test("blue is the brand blue of App.css", () => {
    expect(PALETTE.blue.dark.underline).toBe("#409cff");
    expect(PALETTE.blue.light.underline).toBe("#0071e3");
  });
});

describe("highlight drawn in place over another app's text", () => {
  for (const color of HIGHLIGHT_COLORS) {
    for (const surface of surfaces) {
      const colors = IN_PLACE_PALETTE[color][surface];
      const app = APP_SURFACES[surface];

      test(`${color} in a ${surface} app: the text under the fill keeps 4.5:1`, () => {
        // The fill lies over the text and its background alike.
        for (const alpha of [colors.fillAlpha, colors.fillAlphaEstimated]) {
          const text = mix(colors.fill, app.text, alpha);
          const background = mix(colors.fill, app.background, alpha);
          expect(contrast(text, background)).toBeGreaterThan(4.5);
        }
      });

      test(`${color} in a ${surface} app: the fill and the underline show`, () => {
        const filled = mix(colors.fill, app.background, colors.fillAlpha);
        expect(contrast(filled, app.background)).toBeGreaterThan(1.1);
        expect(colors.fillAlpha).toBeGreaterThan(0);
        expect(colors.fillAlpha).toBeLessThan(0.5);
        expect(colors.fillAlphaEstimated).toBeLessThan(colors.fillAlpha);
        expect(contrast(colors.underline, app.background)).toBeGreaterThan(3);
        expect(colors.underlineThickness).toBeGreaterThanOrEqual(2);
        expect(colors.underlineAlphaEstimated).toBeLessThan(1);
      });

      test(`${color} in a ${surface} app: fillRgba is the fill at its alpha`, () => {
        const match = colors.fillRgba.match(
          /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/,
        );
        expect(match).not.toBeNull();
        const [, r, g, b, a] = match!;
        const hex = `#${[r, g, b].map((c) => Number(c).toString(16).padStart(2, "0")).join("")}`;
        expect(hex).toBe(colors.fill);
        expect(Number(a)).toBe(colors.fillAlpha);
      });
    }
  }
});

describe("highlight style mapping", () => {
  test("the palette and styles match the Rust settings enums", () => {
    const rust = readFileSync(
      join(import.meta.dir, "../../src-tauri/src/settings.rs"),
      "utf8",
    );
    const variants = (name: string) => {
      const body = rust.match(new RegExp(`pub enum ${name} \\{([^}]*)\\}`))![1];
      return [...body.matchAll(/^\s*([A-Z]\w*),/gm)].map((m) =>
        m[1].toLowerCase(),
      );
    };
    expect(variants("WordHighlightStyle")).toEqual([...HIGHLIGHT_STYLES]);
    expect(variants("WordHighlightColor")).toEqual([...HIGHLIGHT_COLORS]);
  });

  test("an unknown stored value falls back to the default", () => {
    expect(highlightStyleOf("marker")).toBe("marker");
    expect(highlightStyleOf("glow")).toBe("underline");
    expect(highlightStyleOf(undefined)).toBe("underline");
    expect(highlightColorOf("pink")).toBe("pink");
    expect(highlightColorOf("#ff00ff")).toBe("blue");
    expect(highlightColorOf(null)).toBe("blue");
  });

  test("the horizontal arrows flip in a right to left layout", () => {
    expect(radioStep("ArrowRight")).toBe(1);
    expect(radioStep("ArrowLeft")).toBe(-1);
    expect(radioStep("ArrowRight", true)).toBe(-1);
    expect(radioStep("ArrowLeft", true)).toBe(1);
    expect(radioStep("ArrowDown", true)).toBe(1);
    expect(radioStep("ArrowUp", true)).toBe(-1);
    expect(radioStep("Enter")).toBe(0);
  });

  test("each style has its class", () => {
    expect(highlightStyleClass("underline")).toBe("hl-style-underline");
    expect(highlightStyleClass("marker")).toBe("hl-style-marker");
  });

  test("the variables carry the palette entry of the surface", () => {
    const dark = highlightVariables("yellow", "dark");
    expect(dark).toEqual({
      "--hl-underline": PALETTE.yellow.dark.underline,
      "--hl-underline-estimated": "rgba(255, 214, 10, 0.5)",
      "--hl-marker": PALETTE.yellow.dark.marker,
      "--hl-marker-text": PALETTE.yellow.dark.markerText,
      "--hl-marker-estimated": PALETTE.yellow.dark.markerEstimated,
      "--hl-marker-estimated-text": PALETTE.yellow.dark.markerEstimatedText,
    });
    const light = highlightVariables("yellow", "light");
    expect(light["--hl-marker"]).toBe(PALETTE.yellow.light.marker);
    expect(light["--hl-underline"]).not.toBe(dark["--hl-underline"]);
  });

  test("HighlightedText puts the style class and the variables on its root", () => {
    const html = renderToStaticMarkup(
      createElement(HighlightedText, {
        text: "Uma frase.",
        sentence: { start: 0, end: 10 },
        word: { start: 0, end: 3, source: "engine" },
        wordHighlight: true,
        highlightStyle: "marker",
        highlightColor: "green",
        surface: "light",
        className: "outer",
      }),
    );
    expect(html).toContain('class="outer hl-root hl-style-marker"');
    expect(html).toContain(`--hl-marker:${PALETTE.green.light.marker}`);
    expect(html).toContain(
      `--hl-marker-text:${PALETTE.green.light.markerText}`,
    );
  });

  test("without style props, HighlightedText is today's blue underline on dark", () => {
    const html = renderToStaticMarkup(
      createElement(HighlightedText, {
        text: "Uma frase.",
        sentence: null,
        word: null,
        wordHighlight: true,
      }),
    );
    expect(html).toContain('class="hl-root hl-style-underline"');
    expect(html).toContain("--hl-underline:#409cff");
  });

  test("the lit text CSS does not depend on color-mix()", () => {
    const css = readFileSync(
      join(import.meta.dir, "../../src/components/reading/HighlightedText.css"),
      "utf8",
    );
    expect(css).not.toMatch(/color-mix\(\s*in/);
    expect(css).toContain(".hl-style-marker .hl-word-engine");
    // Text and fill colors change at once in every style, never through
    // a fade where both have the same brightness.
    const base = css.match(/\.hl-text\s*\{([^}]*)\}/);
    expect(base?.[1]).toContain("opacity");
    expect(base?.[1]).not.toMatch(/(^|[\s,])(color|background-color)\s/);
    expect(css).toContain(".hl-style-marker .hl-word-estimated");
  });
});
