import { test, expect, type Page } from "@playwright/test";
import { mockTauri } from "./tauri-mock";

/**
 * The speaking overlay driven by simulated reading events. A fake event
 * layer over mockTauri keeps each `listen` handler, and `__emit` calls them
 * as the backend would.
 */

const RATE = 24000;
const READ = 3;

// Three sentences, long enough for more than three lines at 540px.
const S1 = "O destaque acompanha a leitura frase a frase.";
const S2 =
  "Cada palavra falada aparece sublinhada na cor da marca, e o texto que já passou fica mais apagado para não tirar a atenção do que está sendo lido agora.";
const S3 =
  "A janela rola sozinha e mantém a linha lida como a segunda das três linhas visíveis.";
// Text after the last chunk, so the window has lines below the one read.
const S4 =
  "Depois vem mais texto, para a janela ter o que mostrar abaixo da linha lida sem encostar no fim do texto.";
const TEXT = `${S1} ${S2} ${S3} ${S4}`;
const s2Start = S1.length + 1;
const s3Start = s2Start + S2.length + 1;

const shotsDir = process.env.READING_SHOTS_DIR;

async function mockEvents(page: Page) {
  await mockTauri(page);
  await page.addInitScript(() => {
    const w = window as any;
    const internals = w.__TAURI_INTERNALS__;
    const callbacks = new Map<number, (payload: unknown) => void>();
    const listeners = new Map<string, number[]>();
    const transform = internals.transformCallback;
    internals.transformCallback = (cb: (payload: unknown) => void) => {
      const id = transform(cb);
      callbacks.set(id, cb);
      return id;
    };
    const invoke = internals.invoke;
    internals.invoke = async (cmd: string, args: any) => {
      if (cmd === "plugin:event|listen") {
        const list = listeners.get(args.event) ?? [];
        list.push(args.handler);
        listeners.set(args.event, list);
      }
      return invoke(cmd, args);
    };
    w.__emit = (event: string, payload: unknown) => {
      for (const id of listeners.get(event) ?? []) {
        callbacks.get(id)?.({ event, id, payload });
      }
    };
    w.__listening = (event: string) => (listeners.get(event) ?? []).length > 0;
  });
}

async function emit(page: Page, event: string, payload: unknown) {
  await page.evaluate(
    ([e, p]) => (window as any).__emit(e, p),
    [event, payload],
  );
}

const span = (
  text_start: number,
  text_end: number,
  start: number,
  end: number | null,
  granularity: "sentence" | "word",
  source: "engine" | "estimated" = "engine",
) => ({ text_start, text_end, start, end, source, granularity });

/**
 * Words of `sentence` at `offset` in TEXT, one per second, each lasting
 * `length` seconds (a pause follows a word shorter than 1).
 */
function words(
  sentence: string,
  offset: number,
  source: "engine" | "estimated",
  length = 1,
) {
  const out = [];
  const re = /\S+/g;
  let match: RegExpExecArray | null;
  let i = 0;
  while ((match = re.exec(sentence))) {
    const start = offset + match.index;
    out.push(
      span(
        start,
        start + match[0].length,
        i * RATE,
        Math.round((i + length) * RATE),
        "word",
        source,
      ),
    );
    i++;
  }
  return out;
}

/** One chunk per sentence, each 40 s long, back to back. */
function chunks(source: "engine" | "estimated" | "none", wordLength = 1) {
  const sentences = [
    [S1, 0],
    [S2, s2Start],
    [S3, s3Start],
  ] as const;
  return sentences.map(([text, offset], chunk) => ({
    read_id: READ,
    document_id: READ,
    segment: 0,
    chunk,
    revision: 1,
    sample_rate: RATE,
    start: chunk * 40 * RATE,
    end: (chunk + 1) * 40 * RATE,
    text_start: offset,
    text_end: offset + text.length,
    sentences: [span(offset, offset + text.length, 0, null, "sentence")],
    words: source === "none" ? [] : words(text, offset, source, wordLength),
    fallback: source === "none" ? "llm_rewrite" : null,
  }));
}

async function startRead(
  page: Page,
  { wordHighlight = true }: { wordHighlight?: boolean } = {},
) {
  await page.goto("/src/overlay/index.html");
  await page.waitForFunction(() =>
    (window as any).__listening?.("reading-progress"),
  );
  await emit(page, "show-overlay", { state: "processing", animate: false });
  await emit(page, "reading-segment", {
    read_id: READ,
    document_id: READ,
    segment: 0,
    display_text: TEXT,
    spoken_from: 0,
    word_highlight: wordHighlight,
  });
  await emit(page, "show-overlay", { state: "speaking", animate: false });
}

/** Puts the clock at `seconds`, paused so it stands still. */
async function seek(page: Page, seconds: number, state = "paused") {
  await emit(page, "reading-progress", {
    read_id: READ,
    played: Math.round(seconds * RATE),
    sample_rate: RATE,
    state,
    latency_samples: 0,
  });
}

/** Visible line (0 to 2) of the lit word, or of `selector`'s first run. */
function wordLine(page: Page, selector = ".hl-word") {
  return page.evaluate((selector) => {
    const box = document
      .querySelector(".reading-lines")!
      .getBoundingClientRect();
    const el = document.querySelector(selector)!.getClientRects()[0];
    return Math.round((el.top - box.top) / 19);
  }, selector);
}

// One sentence long enough to wrap past the third line in any font. Its
// word 38 is "como" ("... a linha lida como a segunda ...").
const LONG = `${S2} ${S3} ${S4}`;

/** A read of LONG as a single sentence in one chunk, one word a second. */
async function startLong(
  page: Page,
  {
    wordHighlight = true,
    wordLength = 1,
  }: { wordHighlight?: boolean; wordLength?: number } = {},
) {
  await startRead(page, { wordHighlight });
  await emit(page, "reading-segment", {
    read_id: READ,
    document_id: READ,
    segment: 0,
    display_text: LONG,
    spoken_from: 0,
    word_highlight: wordHighlight,
  });
  await emit(page, "reading-chunk", {
    ...chunks("engine")[0],
    end: 200 * RATE,
    text_start: 0,
    text_end: LONG.length,
    sentences: [span(0, LONG.length, 0, null, "sentence")],
    words: words(LONG, 0, "engine", wordLength),
  });
}

function scrollTransform(page: Page) {
  return page.evaluate(
    () =>
      document.querySelector<HTMLElement>(".reading-scroll")!.style.transform,
  );
}

async function shot(page: Page, name: string) {
  if (!shotsDir) return;
  await page.waitForTimeout(450);
  await page
    .locator(".speaking-overlay")
    .screenshot({ path: `${shotsDir}/${name}.png` });
}

test.describe("Speaking overlay with reading events (mocked Tauri backend)", () => {
  test.beforeEach(async ({ page }) => {
    await mockEvents(page);
    await page.emulateMedia({ reducedMotion: "reduce" });
  });

  test("without reading events, the overlay shows overlay-text", async ({
    page,
  }) => {
    await page.goto("/src/overlay/index.html");
    await page.waitForFunction(() =>
      (window as any).__listening?.("overlay-text"),
    );
    await emit(page, "show-overlay", { state: "speaking", animate: false });
    await emit(page, "overlay-text", "Texto do backend antigo.");
    await expect(page.locator(".speaking-text")).toHaveText(
      "Texto do backend antigo.",
    );
    await expect(page.locator(".reading-lines")).toHaveCount(0);
  });

  test("the sentence being read has no shading, the text before it is dimmed", async ({
    page,
  }) => {
    await startRead(page);
    for (const c of chunks("none")) await emit(page, "reading-chunk", c);
    await seek(page, 41);
    await expect(page.locator(".hl-sentence")).toHaveText(S2);
    await expect(page.locator(".hl-sentence")).toHaveCSS(
      "background-color",
      "rgba(0, 0, 0, 0)",
    );
    await expect(page.locator(".hl-before")).toHaveText(`${S1} `);
    await expect(page.locator(".hl-word")).toHaveCount(0);
    // overlay-text no longer drives the text once a segment arrived.
    await emit(page, "overlay-text", "outro texto");
    await expect(page.locator(".speaking-text")).toHaveCount(0);
    await shot(page, "1-frase");
  });

  test("a word timed by the engine is lit in full", async ({ page }) => {
    await startRead(page);
    for (const c of chunks("engine")) await emit(page, "reading-chunk", c);
    await seek(page, 40 + 1.5);
    const word = page.locator(".hl-word");
    await expect(word).toHaveText("palavra");
    await expect(word).toHaveAttribute("data-source", "engine");
    // The default look: a yellow marker with dark text on it.
    await expect(word).toHaveCSS("color", "rgb(17, 17, 20)");
    await expect(word).toHaveCSS("background-color", "rgb(255, 214, 10)");
    await shot(page, "2-palavra-motor");
  });

  test("an estimated word looks the same as an engine word", async ({
    page,
  }) => {
    await startRead(page);
    for (const c of chunks("estimated")) await emit(page, "reading-chunk", c);
    await seek(page, 40 + 1.5);
    const word = page.locator(".hl-word");
    await expect(word).toHaveText("palavra");
    await expect(word).toHaveAttribute("data-source", "estimated");
    // The default look: a yellow marker with dark text on it.
    await expect(word).toHaveCSS("color", "rgb(17, 17, 20)");
    await expect(word).toHaveCSS("background-color", "rgb(255, 214, 10)");
    await shot(page, "3-palavra-estimada");
  });

  test("with word highlighting off, only the sentence is lit", async ({
    page,
  }) => {
    await startRead(page, { wordHighlight: false });
    for (const c of chunks("engine")) await emit(page, "reading-chunk", c);
    await seek(page, 40 + 1.5);
    await expect(page.locator(".hl-sentence")).toHaveText(S2);
    await expect(page.locator(".hl-word")).toHaveCount(0);
    await shot(page, "4-palavra-desligada");
  });

  test("the reading follows the clock and stops on pause", async ({ page }) => {
    await startRead(page);
    for (const c of chunks("engine")) await emit(page, "reading-chunk", c);
    await seek(page, 40.2, "playing");
    await expect(page.locator(".hl-word")).toHaveText("Cada");
    // Playing, the clock runs ahead of the tick by at most 0.25 s.
    await page.waitForTimeout(600);
    await expect(page.locator(".hl-word")).toHaveText("Cada");
    // The next tick moves it to the next word.
    await seek(page, 41.5, "playing");
    await expect(page.locator(".hl-word")).toHaveText("palavra");
    await seek(page, 41.5, "paused");
    await emit(page, "tts-pause-state", true);
    await page.waitForTimeout(1200);
    await expect(page.locator(".hl-word")).toHaveText("palavra");
    await expect(page.locator(".speaking-overlay")).toHaveClass(/paused/);
    await shot(page, "5-pausado");
  });

  test("a new revision replaces the one before it", async ({ page }) => {
    await startRead(page);
    const [first] = chunks("estimated");
    await emit(page, "reading-chunk", first);
    await seek(page, 1.5);
    await expect(page.locator(".hl-word")).toHaveAttribute(
      "data-source",
      "estimated",
    );
    const [engine] = chunks("engine");
    await emit(page, "reading-chunk", { ...engine, revision: 2 });
    await expect(page.locator(".hl-word")).toHaveAttribute(
      "data-source",
      "engine",
    );
  });

  test("the window keeps the line being read as the second of three", async ({
    page,
  }) => {
    await startRead(page);
    for (const c of chunks("engine")) await emit(page, "reading-chunk", c);
    const lines = page.locator(".reading-lines");

    await seek(page, 0.5);
    await expect(page.locator(".hl-word")).toHaveText("O");
    await expect(lines).toHaveCSS("max-height", "57px");
    // The first line is read: nothing to scroll.
    const top = () => wordLine(page);
    expect(await top()).toBe(0);

    // The last sentence, well past the third line.
    await seek(page, 80 + 11.5);
    await expect(page.locator(".hl-word")).toHaveText("segunda");
    await expect.poll(top).toBe(1);
    await shot(page, "6-rolagem");
  });

  test("a pause between words of a long sentence keeps the window still", async ({
    page,
  }) => {
    await startLong(page, { wordLength: 0.8 });
    await seek(page, 38.5);
    await expect(page.locator(".hl-word")).toHaveText("como");
    await expect.poll(() => wordLine(page)).toBe(1);
    const scrolled = await scrollTransform(page);
    expect(scrolled).not.toContain("(0 *");
    // The pause after it: no word is lit, the window stays where it was.
    await seek(page, 38.9);
    await expect(page.locator(".hl-word")).toHaveCount(0);
    await page.waitForTimeout(400);
    expect(await scrollTransform(page)).toBe(scrolled);
  });

  test("with word highlighting off, the window still follows the reading", async ({
    page,
  }) => {
    await startLong(page, { wordHighlight: false });
    await seek(page, 38.5);
    await expect(page.locator(".hl-word")).toHaveCount(0);
    await expect(page.locator(".hl-sentence")).toHaveCount(1);
    // The sentence starts on the first line, yet the window shows the line
    // of the word being read as the second one.
    await expect.poll(() => scrollTransform(page)).not.toContain("(0 *");
    const line = await page.evaluate((long) => {
      const box = document
        .querySelector(".reading-lines")!
        .getBoundingClientRect();
      const text = document.querySelector(".hl-sentence")!.firstChild!;
      const at = long.indexOf("como a segunda");
      const range = document.createRange();
      range.setStart(text, at);
      range.setEnd(text, at + 1);
      return Math.round((range.getClientRects()[0].top - box.top) / 19);
    }, LONG);
    expect(line).toBe(1);
  });

  test("the window is measured again once the overlay widens", async ({
    page,
  }) => {
    await page.goto("/src/overlay/index.html");
    await page.waitForFunction(() =>
      (window as any).__listening?.("reading-progress"),
    );
    await emit(page, "show-overlay", { state: "processing", animate: true });
    await emit(page, "reading-segment", {
      read_id: READ,
      document_id: READ,
      segment: 0,
      display_text: TEXT,
      spoken_from: 0,
      word_highlight: true,
    });
    for (const c of chunks("engine")) await emit(page, "reading-chunk", c);
    // Lit while the overlay is still narrow.
    await seek(page, 80 + 11.5);
    await expect(page.locator(".hl-word")).toHaveText("segunda");
    await emit(page, "show-overlay", { state: "speaking", animate: true });
    await expect(page.locator(".speaking-overlay")).toHaveCSS("width", "540px");
    await expect.poll(() => wordLine(page)).toBe(1);
  });

  test("a continuation opens at its own start", async ({ page }) => {
    // The first segment is one long sentence, read up to a late word.
    const long = `${S2} ${S3}`;
    await startRead(page);
    await emit(page, "reading-segment", {
      read_id: READ,
      document_id: READ,
      segment: 0,
      display_text: long,
      spoken_from: 0,
      word_highlight: true,
    });
    await emit(page, "reading-chunk", {
      ...chunks("engine")[0],
      text_start: 0,
      text_end: long.length,
      sentences: [span(0, long.length, 0, null, "sentence")],
      words: words(long, 0, "engine"),
    });
    await emit(page, "reading-segment", {
      read_id: READ,
      document_id: READ,
      segment: 1,
      display_text: TEXT,
      spoken_from: 0,
      word_highlight: true,
    });
    await seek(page, 38.5);
    await expect(page.locator(".hl-word")).toHaveText("como");
    const transform = () =>
      page.evaluate(
        () =>
          document.querySelector<HTMLElement>(".reading-scroll")!.style
            .transform,
      );
    await expect.poll(transform).not.toContain("(0 *");
    // The continuation's first sentence, without word timings.
    await emit(page, "reading-chunk", {
      ...chunks("none")[1],
      segment: 1,
      text_start: 0,
      text_end: S1.length,
      sentences: [span(0, S1.length, 0, null, "sentence")],
    });
    await seek(page, 41);
    await expect(page.locator(".hl-sentence")).toHaveText(S1);
    await expect.poll(transform).toContain("(0 *");
  });
});
