import { afterAll, beforeAll, expect, test } from "bun:test";
import path from "node:path";
import { type Browser, chromium } from "playwright";

// The other tests run in a DOM without layout. This one measures the screen in the Chrome of the
// machine, which CI always has.
const browser: Browser | null = await chromium
  .launch({ channel: "chrome" })
  .catch((error) => {
    if (process.env.CI) throw error;
    return null;
  });

let server: Bun.Subprocess<"ignore", "pipe", "inherit">;
let url = "";
beforeAll(async () => {
  if (!browser) return;
  server = Bun.spawn(
    ["bun", path.join(import.meta.dir, "../../desktop/scripts/dev.ts")],
    {
      env: { ...process.env, AUDIE_UI_PORT: "0" },
      stdin: "ignore",
      stdout: "pipe",
      stderr: "inherit",
    },
  );
  const decoder = new TextDecoder();
  let output = "";
  for await (const chunk of server.stdout) {
    output += decoder.decode(chunk);
    url = output.match(/UI on (\S+)/)?.[1] ?? "";
    if (url) break;
  }
});
afterAll(async () => {
  server?.kill();
  // Chrome takes some seconds to leave after it opened a page.
  await browser?.close();
}, 30_000);

test.skipIf(!browser)(
  "the speed control fits the smallest window, and keeps its value beside it in a wider one",
  async () => {
    if (!browser) return;
    // min_inner_size in desktop/app/src/windows.rs.
    const page = await browser.newPage({
      viewport: { width: 640, height: 480 },
    });
    await page.goto(url);
    const numbers = page.getByRole("button", { name: /WPM$/ });
    await numbers.first().waitFor();
    const boxes = await numbers.evaluateAll((marks) =>
      marks.map((mark) => {
        const { left, right } = mark.getBoundingClientRect();
        return { left, right };
      }),
    );
    expect(boxes).toHaveLength(6);
    const gaps = boxes
      .slice(1)
      .map((box, i) => box.left - (boxes[i]?.right ?? 0));
    // The width of a space in this text is 3.2 px.
    expect(Math.min(...gaps)).toBeGreaterThan(8);

    // The first size of the window, in windows.rs. There is room for the value beside the control.
    await page.setViewportSize({ width: 900, height: 680 });
    const slider = await page.getByRole("slider").boundingBox();
    const value = await page.getByRole("status").first().boundingBox();
    if (!slider || !value) throw new Error("the control is not on the screen");
    expect(value.x).toBeGreaterThan(slider.x + slider.width);
  },
);
