import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import {
  HighlightedText,
  pieceClassName,
  textPieces,
} from "@/components/reading/HighlightedText";

const TEXT = "Uma frase. Outra frase longa.";
const SECOND = { start: 11, end: 29 };
const WORD = { start: 17, end: 22 };

const render = (source: "engine" | "estimated" | null, wordHighlight = true) =>
  renderToStaticMarkup(
    <HighlightedText
      text={TEXT}
      sentence={SECOND}
      word={source ? { ...WORD, source } : null}
      wordHighlight={wordHighlight}
    />,
  );

describe("highlighted text", () => {
  test("cuts the text at the sentence and the word, keeping all of it", () => {
    const pieces = textPieces(
      TEXT.length,
      SECOND,
      { ...WORD, source: "engine" },
      true,
    );
    expect(pieces.map((p) => TEXT.slice(p.start, p.end))).toEqual([
      "Uma frase. ",
      "Outra ",
      "frase",
      " longa.",
    ]);
    expect(pieces.map((p) => p.before)).toEqual([true, false, false, false]);
    expect(pieces.map((p) => p.sentence)).toEqual([false, true, true, true]);
    expect(pieces.map((p) => p.word)).toEqual([null, null, "engine", null]);
  });

  test("renders the whole text, in order", () => {
    const html = render("engine");
    const text = html.replace(/<[^>]+>/g, "");
    expect(text).toBe(TEXT);
  });

  test("an estimated word is styled apart from an engine word", () => {
    const engine = render("engine");
    const estimated = render("estimated");
    expect(engine).toContain(
      'class="hl-text hl-sentence hl-word hl-word-engine"',
    );
    expect(estimated).toContain(
      'class="hl-text hl-sentence hl-word hl-word-estimated"',
    );
    expect(engine).not.toContain("hl-word-estimated");
    expect(estimated).not.toContain("hl-word-engine");

    // And the two classes do not look the same.
    const css = readFileSync(
      new URL(
        "../../src/components/reading/HighlightedText.css",
        import.meta.url,
      ),
      "utf8",
    );
    const rule = (name: string) =>
      css.match(new RegExp(`\\.${name}\\s*\\{([^}]*)\\}`))?.[1].trim();
    expect(rule("hl-word-engine")).toBeTruthy();
    expect(rule("hl-word-estimated")).toBeTruthy();
    expect(rule("hl-word-engine")).not.toBe(rule("hl-word-estimated"));
    expect(rule("hl-word-engine")).toContain("var(--color-logo-primary)");
    expect(rule("hl-word-estimated")).toContain(
      "var(--color-logo-primary-rgb) / 0.5",
    );
    // color-mix() only where it is supported: with var() inside, an older
    // WebKit would keep it and drop the channel fallback.
    expect(css).toMatch(
      /@supports \(color: color-mix\([^)]*\)\) \{\s*\.hl-word-estimated \{[^}]*var\(--color-logo-primary\) 50%/,
    );
    expect(rule("hl-word-estimated")).not.toMatch(/(^|[;\s])color:/);
  });

  test("with word highlighting off, no word is lit", () => {
    for (const source of ["engine", "estimated"] as const) {
      const html = render(source, false);
      expect(html).not.toContain("hl-word");
      expect(html).toContain("hl-sentence");
    }
    const pieces = textPieces(
      TEXT.length,
      SECOND,
      { ...WORD, source: "engine" },
      false,
    );
    expect(pieces.every((p) => p.word === null)).toBe(true);
  });

  test("nothing is dimmed before a sentence is lit", () => {
    const pieces = textPieces(TEXT.length, null, null, true);
    expect(pieces).toHaveLength(1);
    expect(pieceClassName(pieces[0])).toBe("hl-text");
  });

  test("a range past the end of the text is cut to it", () => {
    const pieces = textPieces(5, { start: 2, end: 50 }, null, true);
    expect(pieces.map((p) => [p.start, p.end])).toEqual([
      [0, 2],
      [2, 5],
    ]);
  });
});
