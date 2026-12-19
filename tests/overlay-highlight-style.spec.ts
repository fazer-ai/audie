import { test, expect, type Page } from "@playwright/test";
import { mockTauri, defaultSettings } from "./tauri-mock";

/**
 * The look of the lit word in the speaking overlay: the style and color
 * from the settings, changed live by settings-changed. Events are
 * simulated over mockTauri, as in overlay-highlight.spec.ts.
 */

const RATE = 24000;
const READ = 5;
const TEXT =
  "O destaque acompanha a leitura. Cada palavra falada aparece com a cor escolhida nas configurações, sublinhada ou com fundo de marca-texto.";
const S2 = TEXT.indexOf("Cada");

const shotsDir = process.env.READING_SHOTS_DIR;

async function mockEvents(page: Page, settings: Record<string, unknown>) {
  await mockTauri(page, {
    get_app_settings: { ...defaultSettings, ...settings },
  });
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
  source: "engine" | "estimated",
) => ({ text_start, text_end, start, end, source, granularity });

/** One chunk of the second sentence, one word a second. */
function chunk(source: "engine" | "estimated") {
  const sentence = TEXT.slice(S2);
  const words = [];
  const re = /\S+/g;
  let match: RegExpExecArray | null;
  let i = 0;
  while ((match = re.exec(sentence))) {
    const start = S2 + match.index;
    words.push(
      span(
        start,
        start + match[0].length,
        i * RATE,
        (i + 1) * RATE,
        "word",
        source,
      ),
    );
    i++;
  }
  return {
    read_id: READ,
    document_id: READ,
    segment: 0,
    chunk: 0,
    revision: 1,
    sample_rate: RATE,
    start: 0,
    end: 60 * RATE,
    text_start: S2,
    text_end: TEXT.length,
    sentences: [span(S2, TEXT.length, 0, null, "sentence", "engine")],
    words,
    fallback: null,
  };
}

/** Starts a read with the clock on "palavra", the second word. */
async function startRead(
  page: Page,
  source: "engine" | "estimated" = "engine",
) {
  await page.goto("/src/overlay/index.html");
  await page.waitForFunction(() =>
    (window as any).__listening?.("settings-changed"),
  );
  await emit(page, "show-overlay", { state: "processing", animate: false });
  await emit(page, "reading-segment", {
    read_id: READ,
    document_id: READ,
    segment: 0,
    display_text: TEXT,
    spoken_from: 0,
    word_highlight: true,
  });
  await emit(page, "show-overlay", { state: "speaking", animate: false });
  await emit(page, "reading-chunk", chunk(source));
  await emit(page, "reading-progress", {
    read_id: READ,
    played: Math.round(1.5 * RATE),
    sample_rate: RATE,
    state: "paused",
    latency_samples: 0,
  });
  await expect(page.locator(".hl-word")).toHaveText("palavra");
}

async function shot(page: Page, name: string) {
  if (!shotsDir) return;
  await page.waitForTimeout(400);
  await page
    .locator(".speaking-overlay")
    .screenshot({ path: `${shotsDir}/${name}.png` });
}

const css = (page: Page, prop: string) =>
  page
    .locator(".hl-word")
    .evaluate((el, p) => getComputedStyle(el).getPropertyValue(p), prop);

test.describe("Overlay highlight style (mocked Tauri backend)", () => {
  test.beforeEach(async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
  });

  test("the stored marker style fills the word behind its text", async ({
    page,
  }) => {
    await mockEvents(page, {
      word_highlight_style: "marker",
      word_highlight_color: "yellow",
    });
    await startRead(page);
    await expect(page.locator(".hl-root")).toHaveClass(/hl-style-marker/);
    const word = page.locator(".hl-word");
    await expect(word).toHaveCSS("background-color", "rgb(255, 214, 10)");
    await expect(word).toHaveCSS("color", "rgb(17, 17, 20)");
    await expect(word).toHaveCSS("text-decoration-line", "none");
    await expect(word).toHaveCSS("border-top-left-radius", "3px");
  });

  test("an estimated word gets a lighter fill and keeps light text", async ({
    page,
  }) => {
    await mockEvents(page, {
      word_highlight_style: "marker",
      word_highlight_color: "yellow",
    });
    await startRead(page, "estimated");
    const word = page.locator(".hl-word");
    await expect(word).toHaveClass(/hl-word-estimated/);
    const fill = await css(page, "background-color");
    expect(fill).not.toBe("rgb(255, 214, 10)");
    expect(fill).not.toBe("rgba(0, 0, 0, 0)");
    await expect(word).toHaveCSS("color", "rgb(255, 255, 255)");
  });

  test("a change in Settings restyles the read in progress", async ({
    page,
  }) => {
    await mockEvents(page, {});
    await startRead(page);
    const word = page.locator(".hl-word");
    await expect(word).toHaveCSS("text-decoration-color", "rgb(64, 156, 255)");
    await expect(word).toHaveCSS(
      "background-color",
      "rgba(255, 255, 255, 0.12)",
    );

    await emit(page, "settings-changed", {
      setting: "word_highlight_color",
      value: "green",
    });
    await expect(word).toHaveCSS("text-decoration-color", "rgb(48, 209, 88)");

    await emit(page, "settings-changed", {
      setting: "word_highlight_style",
      value: "marker",
    });
    await expect(word).toHaveCSS("background-color", "rgb(76, 217, 100)");
    await expect(word).toHaveCSS("text-decoration-line", "none");

    // An unknown value falls back to the default, never to no color.
    await emit(page, "settings-changed", {
      setting: "word_highlight_color",
      value: "#ff00ff",
    });
    await expect(word).toHaveCSS("background-color", "rgb(90, 169, 255)");
    // Other settings leave the look alone.
    await emit(page, "settings-changed", {
      setting: "debug_mode",
      value: true,
    });
    await expect(word).toHaveCSS("background-color", "rgb(90, 169, 255)");
  });

  test("screenshots of each style in several colors", async ({ page }) => {
    test.skip(!shotsDir, "set READING_SHOTS_DIR to save them");
    await mockEvents(page, {});
    await startRead(page);
    for (const style of ["underline", "marker"]) {
      await emit(page, "settings-changed", {
        setting: "word_highlight_style",
        value: style,
      });
      for (const color of [
        "blue",
        "yellow",
        "green",
        "pink",
        "orange",
        "purple",
      ]) {
        await emit(page, "settings-changed", {
          setting: "word_highlight_color",
          value: color,
        });
        await shot(page, `overlay-${style}-${color}`);
      }
    }
    await emit(page, "settings-changed", {
      setting: "word_highlight_color",
      value: "green",
    });
    await emit(page, "reading-chunk", { ...chunk("estimated"), revision: 2 });
    await expect(page.locator(".hl-word")).toHaveClass(/hl-word-estimated/);
    for (const style of ["underline", "marker"]) {
      await emit(page, "settings-changed", {
        setting: "word_highlight_style",
        value: style,
      });
      await shot(page, `overlay-${style}-green-estimated`);
    }
  });
});
