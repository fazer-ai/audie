import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

// WCAG 2 contrast of the accent text that sits on a translucent accent
// background, read from the tokens in App.css so a token change that drops a
// pair below 4.5:1 fails here.

const css = readFileSync(join(import.meta.dir, "../../src/App.css"), "utf8");
const darkBlock = css.slice(css.indexOf("@media (prefers-color-scheme: dark)"));

function token(block: string, name: string): string {
  const match = block.match(
    new RegExp(`--color-${name}:\\s*(#[0-9a-fA-F]{6})`),
  );
  if (!match) throw new Error(`token --color-${name} not found`);
  return match[1];
}

type Rgb = [number, number, number];

const rgb = (hex: string): Rgb => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];

const over = (fg: Rgb, alpha: number, bg: Rgb): Rgb =>
  fg.map((c, i) => c * alpha + bg[i] * (1 - alpha)) as Rgb;

function luminance([r, g, b]: Rgb): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const themes = {
  light: css,
  dark: darkBlock,
};

describe("accent text on a translucent accent background", () => {
  for (const [theme, block] of Object.entries(themes)) {
    test(`${theme} theme keeps 4.5:1 on every tint the app uses`, () => {
      const background = rgb(token(block, "background"));
      const accent = rgb(token(block, "logo-primary"));
      const text = rgb(token(block, "accent-on-tint"));
      const tints: Record<string, Rgb> = {
        "accent/5": over(accent, 0.05, background),
        "accent/10": over(accent, 0.1, background),
        "accent/20": over(accent, 0.2, background),
        "accent/10 over accent/10 (hovered or focused delete on an active card)":
          over(accent, 0.1, over(accent, 0.1, background)),
        "accent/10 over accent/5": over(
          accent,
          0.1,
          over(accent, 0.05, background),
        ),
      };
      for (const [name, tint] of Object.entries(tints)) {
        expect({ name, ratio: contrast(text, tint) >= 4.5 }).toEqual({
          name,
          ratio: true,
        });
      }
    });
  }
});
