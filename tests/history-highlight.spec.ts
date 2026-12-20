import { test, expect, type Page } from "@playwright/test";
import { mockTauri, invokeCalls, defaultSettings } from "./tauri-mock";
import { PALETTE, hexToRgb } from "../src/lib/reading/highlightStyle";

const RATE = 24000;
const AUDIO_PATH = "/history-highlight-test.wav";

/** A 16-bit mono WAV of `seconds` of a quiet tone, as the history saves. */
function wav(seconds: number): Buffer {
  const samples = Math.round(seconds * RATE);
  const buffer = Buffer.alloc(44 + samples * 2);
  buffer.write("RIFF", 0);
  buffer.writeUInt32LE(36 + samples * 2, 4);
  buffer.write("WAVE", 8);
  buffer.write("fmt ", 12);
  buffer.writeUInt32LE(16, 16);
  buffer.writeUInt16LE(1, 20);
  buffer.writeUInt16LE(1, 22);
  buffer.writeUInt32LE(RATE, 24);
  buffer.writeUInt32LE(RATE * 2, 28);
  buffer.writeUInt16LE(2, 32);
  buffer.writeUInt16LE(16, 34);
  buffer.write("data", 36);
  buffer.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++) {
    const value = Math.round(800 * Math.sin((2 * Math.PI * 220 * i) / RATE));
    buffer.writeInt16LE(value, 44 + i * 2);
  }
  return buffer;
}

const span = (
  text_start: number,
  text_end: number,
  start: number,
  end: number,
  granularity: "sentence" | "word" = "word",
  source: "engine" | "estimated" = "engine",
) => ({ text_start, text_end, start, end, source, granularity });

// The display text differs from the saved raw text (Markdown rendered), and
// the view shows the display text. The second chunk was estimated.
const DISPLAY = "Uma frase. Outra frase.";
const TIMELINE = {
  version: 1,
  display_text: DISPLAY,
  sample_rate: RATE,
  chunks: [
    {
      read_id: 3,
      document_id: 3,
      segment: 0,
      chunk: 0,
      revision: 2,
      sample_rate: RATE,
      start: 0,
      end: RATE,
      text_start: 0,
      text_end: 10,
      sentences: [span(0, 10, 0, RATE, "sentence")],
      words: [span(0, 3, 2400, 9600), span(4, 10, 9600, 20000)],
      fallback: null,
    },
    {
      read_id: 3,
      document_id: 3,
      segment: 0,
      chunk: 1,
      revision: 2,
      sample_rate: RATE,
      start: RATE,
      end: 2 * RATE,
      text_start: 11,
      text_end: 23,
      sentences: [span(11, 23, 0, RATE, "sentence")],
      words: [
        span(11, 16, 1200, 12000, "word", "estimated"),
        span(17, 23, 12000, 22000, "word", "estimated"),
      ],
      fallback: null,
    },
  ],
};

const ENTRY = {
  id: 1,
  file_name: "fazer-ai-reader-1-2-3.wav",
  timestamp: 1766150000,
  saved: false,
  title: "Entry",
  transcription_text: "**Uma** frase. Outra frase.",
};

async function openHistory(
  page: Page,
  overrides: Record<string, unknown> = {},
) {
  // On Linux the player reads the WAV through the fs plugin and plays it
  // from a blob, so the mock answers the read with the file's bytes.
  await mockTauri(page, {
    get_history_entries: [ENTRY],
    get_history_timeline: TIMELINE,
    get_audio_file_path: AUDIO_PATH,
    "plugin:fs|read_file": [...wav(2.5)],
    ...overrides,
  });
  await page.goto("/");
  await page.getByText("History", { exact: true }).first().click();
  await expect(page.getByTestId("history-highlighted-text")).toHaveText(
    DISPLAY,
  );
}

const text = (page: Page) => page.getByTestId("history-highlighted-text");
const litSentence = (page: Page) => text(page).locator(".hl-sentence");
const litWord = (page: Page) => text(page).locator(".hl-word");

/** Pauses the entry's audio and moves it to `seconds`. */
async function moveAudio(page: Page, seconds: number) {
  await page.evaluate(async (at) => {
    const audio = document.querySelector("audio")!;
    audio.pause();
    await new Promise<void>((resolve) => {
      audio.addEventListener("seeked", () => resolve(), { once: true });
      audio.currentTime = at;
    });
  }, seconds);
}

async function audioTime(page: Page): Promise<number> {
  return page.evaluate(() => document.querySelector("audio")!.currentTime);
}

/** Clicks the first character of `word` in the display text. */
async function clickWord(page: Page, word: string, from = 0) {
  const offset = DISPLAY.indexOf(word, from);
  const point = await text(page).evaluate((root, at) => {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let seen = 0;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const length = node.textContent!.length;
      if (at < seen + length) {
        const range = document.createRange();
        range.setStart(node, at - seen);
        range.setEnd(node, at - seen + 1);
        const box = range.getBoundingClientRect();
        return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
      }
      seen += length;
    }
    throw new Error("offset outside the text");
  }, offset);
  await page.mouse.click(point.x, point.y);
}

test.describe("History highlight (mocked Tauri backend)", () => {
  test("an entry with a timeline shows its display text, lit by the audio's currentTime", async ({
    page,
  }) => {
    await openHistory(page);
    await expect(
      page.getByText("Click a word to listen from there."),
    ).toBeVisible();
    await expect(
      page.getByText(ENTRY.transcription_text, { exact: true }),
    ).toHaveCount(0);
    // Asked by the entry's file name (twice in dev, under StrictMode).
    const asked = (await invokeCalls(page)).filter(
      (c) => c.cmd === "get_history_timeline",
    );
    expect(asked.length).toBeGreaterThan(0);
    for (const call of asked) {
      expect(call.args).toEqual({ fileName: ENTRY.file_name });
    }
    // Nothing is lit before the audio plays.
    await expect(litSentence(page)).toHaveCount(0);

    // Load the audio by playing it, then drive currentTime by hand.
    await page.getByRole("button", { name: "Play" }).click();
    await expect.poll(() => audioTime(page)).toBeGreaterThan(0);

    await moveAudio(page, 0.2);
    await expect(litSentence(page)).toHaveText(["Uma", " frase."]);
    await expect(litWord(page)).toHaveText("Uma");
    await expect(litWord(page)).toHaveAttribute("data-source", "engine");

    await moveAudio(page, 0.6);
    await expect(litWord(page)).toHaveText("frase.");

    // Between the last word and the end of the chunk: the sentence only.
    await moveAudio(page, 0.9);
    await expect(litWord(page)).toHaveCount(0);
    await expect(litSentence(page)).toHaveText("Uma frase.");

    await moveAudio(page, 1.6);
    await expect(litWord(page)).toHaveText("frase.");
    await expect(litWord(page)).toHaveAttribute("data-source", "estimated");
    // An estimated word looks like any other: the chosen color (a yellow
    // marker by default) on the light theme.
    await expect(litWord(page)).toHaveCSS(
      "background-color",
      `rgb(${hexToRgb(PALETTE.yellow.light.marker).join(", ")})`,
    );
    await expect(litSentence(page).first()).toHaveCSS(
      "background-color",
      "rgba(0, 0, 0, 0)",
    );
    await expect(text(page).locator(".hl-before")).toHaveText("Uma frase. ");
  });

  test("the highlight follows the audio as it plays", async ({ page }) => {
    await openHistory(page);
    // Every word lit while it plays, sampled more often than a word lasts.
    await page.evaluate(() => {
      const seen: string[] = [];
      (window as any).__litWords = seen;
      setInterval(() => {
        const lit = document.querySelector(
          "[data-testid=history-highlighted-text] .hl-word",
        );
        const word = lit
          ? `${lit.textContent}@${lit.getAttribute("data-start")}`
          : null;
        if (word && seen[seen.length - 1] !== word) seen.push(word);
      }, 20);
    });
    await page.getByRole("button", { name: "Play" }).click();
    await expect
      .poll(() => page.evaluate(() => (window as any).__litWords), {
        timeout: 10000,
      })
      .toEqual(["Uma@0", "frase.@4", "Outra@11", "frase.@17"]);
  });

  test("a click on a word moves the audio there and plays", async ({
    page,
  }) => {
    await openHistory(page);

    // Before the audio is loaded: it loads, seeks and plays.
    await clickWord(page, "Outra");
    await expect
      .poll(() => audioTime(page))
      .toBeGreaterThanOrEqual((RATE + 1200) / RATE);
    await expect(page.getByRole("button", { name: "Pause" })).toBeVisible();

    // Once loaded, a click while paused moves it and plays again.
    await moveAudio(page, 1.9);
    await clickWord(page, "frase");
    const after = await audioTime(page);
    expect(after).toBeGreaterThanOrEqual(9600 / RATE);
    expect(after).toBeLessThan(1);
    await expect(page.getByRole("button", { name: "Pause" })).toBeVisible();
    await page.getByRole("button", { name: "Pause" }).click();
    await expect(litWord(page)).toHaveText("frase.");
    await expect(litSentence(page)).toHaveText(["Uma ", "frase."]);
  });

  test("the word takes the chosen style and color, on the theme's surface", async ({
    page,
  }) => {
    const rgb = (hex: string) => `rgb(${hexToRgb(hex).join(", ")})`;
    await page.emulateMedia({ colorScheme: "dark" });
    await openHistory(page, {
      get_app_settings: {
        ...defaultSettings,
        word_highlight_style: "marker",
        word_highlight_color: "green",
      },
    });
    await page.getByRole("button", { name: "Play" }).click();
    await expect.poll(() => audioTime(page)).toBeGreaterThan(0);
    await moveAudio(page, 0.2);
    await expect(litWord(page)).toHaveText("Uma");
    // A green marker with its text color, as on the dark surface.
    const dark = PALETTE.green.dark;
    await expect(litWord(page)).toHaveCSS("background-color", rgb(dark.marker));
    await expect(litWord(page)).toHaveCSS("color", rgb(dark.markerText));
    await expect(litWord(page)).toHaveCSS("text-decoration-line", "none");

    // The system theme turns light: the same choice on the light surface.
    await page.emulateMedia({ colorScheme: "light" });
    const light = PALETTE.green.light;
    await expect(litWord(page)).toHaveCSS(
      "background-color",
      rgb(light.marker),
    );
    await expect(litWord(page)).toHaveCSS("color", rgb(light.markerText));
  });

  test("an underline takes the chosen color", async ({ page }) => {
    const rgb = (hex: string) => `rgb(${hexToRgb(hex).join(", ")})`;
    await page.emulateMedia({ colorScheme: "light" });
    await openHistory(page, {
      get_app_settings: {
        ...defaultSettings,
        word_highlight_style: "underline",
        word_highlight_color: "purple",
      },
    });
    await page.getByRole("button", { name: "Play" }).click();
    await expect.poll(() => audioTime(page)).toBeGreaterThan(0);
    await moveAudio(page, 0.6);
    await expect(litWord(page)).toHaveText("frase.");
    await expect(litWord(page)).toHaveCSS("text-decoration-line", "underline");
    await expect(litWord(page)).toHaveCSS(
      "text-decoration-color",
      rgb(PALETTE.purple.light.underline),
    );
    await expect(litWord(page)).toHaveCSS(
      "background-color",
      "rgba(0, 0, 0, 0)",
    );
  });

  test("with word highlighting off, only the sentence is lit", async ({
    page,
  }) => {
    await openHistory(page, {
      get_app_settings: { ...defaultSettings, word_highlight: false },
    });
    await page.getByRole("button", { name: "Play" }).click();
    await expect.poll(() => audioTime(page)).toBeGreaterThan(0);
    await moveAudio(page, 0.2);
    await expect(litSentence(page)).toHaveText("Uma frase.");
    await expect(litWord(page)).toHaveCount(0);
  });

  test("a timeline without word timings shows the text but no word hint", async ({
    page,
  }) => {
    await openHistory(page, {
      get_history_timeline: {
        ...TIMELINE,
        chunks: TIMELINE.chunks.map((c) => ({
          ...c,
          words: [],
          fallback: "llm_rewrite",
        })),
      },
    });
    await expect(
      page.getByText("Click a word to listen from there."),
    ).toHaveCount(0);
    await page.getByRole("button", { name: "Play" }).click();
    await expect.poll(() => audioTime(page)).toBeGreaterThan(0);
    await moveAudio(page, 1.5);
    await expect(litSentence(page)).toHaveText("Outra frase.");
    await expect(litWord(page)).toHaveCount(0);
  });

  test("an entry without a timeline keeps its saved text, unlit", async ({
    page,
  }) => {
    await mockTauri(page, {
      get_history_entries: [ENTRY],
      get_audio_file_path: AUDIO_PATH,
    });
    await page.goto("/");
    await page.getByText("History", { exact: true }).first().click();
    await expect(
      page.getByText(ENTRY.transcription_text, { exact: true }),
    ).toBeVisible();
    await expect(page.getByTestId("history-highlighted-text")).toHaveCount(0);
    await expect(
      page.getByText("Click a word to listen from there."),
    ).toHaveCount(0);
  });
});
