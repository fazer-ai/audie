import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import { HighlightedText } from "@/components/reading/HighlightedText";
import { radioStep, wordRanges } from "@/components/settings/WordHighlightLook";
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
      const { background } = SURFACES[surface];

      test(`${color} on ${surface}: text on the marker keeps 4.5:1`, () => {
        expect(contrast(colors.markerText, colors.marker)).toBeGreaterThan(4.5);
      });

      test(`${color} on ${surface}: the underline shows on the surface (3:1)`, () => {
        expect(contrast(colors.underline, background)).toBeGreaterThan(3);
      });

      test(`${color} on ${surface}: the marker stands out of the surface`, () => {
        expect(
          Math.abs(luminance(colors.marker) - luminance(background)),
        ).toBeGreaterThan(0.1);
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
        const text = mix(colors.fill, app.text, colors.fillAlpha);
        const background = mix(colors.fill, app.background, colors.fillAlpha);
        expect(contrast(text, background)).toBeGreaterThan(4.5);
      });

      test(`${color} in a ${surface} app: the fill and the underline show`, () => {
        const filled = mix(colors.fill, app.background, colors.fillAlpha);
        expect(contrast(filled, app.background)).toBeGreaterThan(1.1);
        expect(colors.fillAlpha).toBeGreaterThan(0);
        expect(colors.fillAlpha).toBeLessThan(0.5);
        expect(contrast(colors.underline, app.background)).toBeGreaterThan(3);
        expect(colors.underlineThickness).toBeGreaterThanOrEqual(2);
      });

      test(`${color} in a ${surface} app: one tone of the outline stands out of any selection`, () => {
        // Over a selection of a close hue the fill gets a dark and a light
        // ring, 2 points in all: whatever the selection under it, one of
        // the two keeps 3:1 against it.
        expect(
          contrast(colors.outlineInner, colors.outlineOuter),
        ).toBeGreaterThan(15);
        for (const selection of ["#b3d7ff", "#3f638b", "#ffe566", "#4a4a4a"]) {
          expect(
            Math.max(
              contrast(colors.outlineInner, selection),
              contrast(colors.outlineOuter, selection),
            ),
          ).toBeGreaterThan(3);
        }
        expect(colors.outlineWidth * 2).toBeGreaterThanOrEqual(1.5);
        expect(colors.outlineWidth * 2).toBeLessThanOrEqual(2);
      });

      test(`${color} in a ${surface} app: the word redrawn on the solid marker keeps 7:1`, () => {
        // The strong marker covers the word and the selection under it, and
        // the panel draws the word again on it in `ink`.
        expect(contrast(colors.ink, colors.solid)).toBeGreaterThan(7);
        expect(colors.solid).toBe(PALETTE[color].dark.marker);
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
    expect(highlightStyleOf("underline")).toBe("underline");
    expect(highlightStyleOf("glow")).toBe("marker");
    expect(highlightStyleOf(undefined)).toBe("marker");
    expect(highlightColorOf("pink")).toBe("pink");
    expect(highlightColorOf("blue")).toBe("blue");
    expect(highlightColorOf("#ff00ff")).toBe("yellow");
    expect(highlightColorOf(null)).toBe("yellow");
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
      "--hl-marker": PALETTE.yellow.dark.marker,
      "--hl-marker-text": PALETTE.yellow.dark.markerText,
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

  test("without style props, HighlightedText is a yellow marker on dark", () => {
    const html = renderToStaticMarkup(
      createElement(HighlightedText, {
        text: "Uma frase.",
        sentence: null,
        word: null,
        wordHighlight: true,
      }),
    );
    expect(html).toContain('class="hl-root hl-style-marker"');
    expect(html).toContain(`--hl-marker:${PALETTE.yellow.dark.marker}`);
  });

  test("the lit text CSS does not depend on color-mix()", () => {
    const css = readFileSync(
      join(import.meta.dir, "../../src/components/reading/HighlightedText.css"),
      "utf8",
    );
    expect(css).not.toMatch(/color-mix\(\s*in/);
    expect(css).toContain(".hl-style-marker .hl-word");
    // Text and fill colors change at once in every style, never through
    // a fade where both have the same brightness.
    const base = css.match(/\.hl-text\s*\{([^}]*)\}/);
    expect(base?.[1]).toContain("opacity");
    expect(base?.[1]).not.toMatch(/(^|[\s,])(color|background-color)\s/);
    // One look for every word: nothing tells an estimated word apart, and
    // the sentence has no background.
    expect(css).not.toMatch(/estimated|engine/);
    expect(css).not.toMatch(/\.hl-sentence/);
  });
});

describe("the in-place palette the native panel reads", () => {
  test("src-tauri/src/in_place/palette.json is IN_PLACE_PALETTE", () => {
    const json = JSON.parse(
      readFileSync(
        join(import.meta.dir, "../../src-tauri/src/in_place/palette.json"),
        "utf8",
      ),
    );
    const expected = Object.fromEntries(
      HIGHLIGHT_COLORS.map((color) => [
        color,
        Object.fromEntries(
          surfaces.map((surface) => {
            const { fillRgba: _css, ...rest } =
              IN_PLACE_PALETTE[color][surface];
            return [surface, rest];
          }),
        ),
      ]),
    );
    expect(json).toEqual(expected);
  });
});

describe("highlight preview words", () => {
  const read = (lang: string) =>
    JSON.parse(
      readFileSync(
        join(
          import.meta.dir,
          `../../src/i18n/locales/${lang}/translation.json`,
        ),
        "utf8",
      ),
    ).settings.reading.highlightPreview.sample as string;

  test("a sample with spaces moves from one run of text to the next", () => {
    expect(wordRanges("The highlight follows.")).toEqual([
      { start: 0, end: 3 },
      { start: 4, end: 13 },
      { start: 14, end: 22 },
    ]);
  });

  // Japanese and Chinese are written without spaces: split by spaces, the
  // whole sample would be one word and the preview would never move.
  for (const lang of ["ja", "zh", "zh-TW"]) {
    test(`the ${lang} sample moves word by word`, () => {
      const sample = read(lang);
      const words = wordRanges(sample, lang);
      expect(words.length).toBeGreaterThan(3);
      for (const w of words) {
        expect(w.end).toBeGreaterThan(w.start);
        expect(sample.slice(w.start, w.end).trim()).not.toBe("");
      }
    });
  }
});
