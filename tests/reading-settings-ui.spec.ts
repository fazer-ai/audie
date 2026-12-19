import { test, expect, type Page } from "@playwright/test";
import { mockTauri, invokeCalls, defaultSettings } from "./tauri-mock";

async function openGeneral(page: Page) {
  await page.goto("/");
  await page.getByText("General", { exact: true }).first().click();
  await expect(page.getByText("Text on screen", { exact: true })).toBeVisible();
}

async function commandArgs(page: Page, cmd: string) {
  return (await invokeCalls(page))
    .filter((c) => c.cmd === cmd)
    .map((c) => c.args);
}

test.describe("Text on screen settings (mocked Tauri backend)", () => {
  test("the word highlight switch sends its new value", async ({ page }) => {
    await mockTauri(page);
    await openGeneral(page);

    const toggle = page.getByRole("checkbox", { name: "Highlight the word" });
    await expect(toggle).toBeChecked();
    await toggle.click({ force: true });

    await expect
      .poll(() => commandArgs(page, "change_word_highlight_setting"))
      .toEqual([{ enabled: false }]);
  });

  test("the reading window menu shows the stored mode and sends the chosen one", async ({
    page,
  }) => {
    await mockTauri(page, {
      get_app_settings: {
        ...defaultSettings,
        reading_window_mode: "keep_open",
      },
    });
    await openGeneral(page);

    const button = page.locator("#reading-window-mode");
    await expect(button).toHaveText("Keep it open between reads");
    await button.click();
    await page
      .getByRole("button", { name: "Open by itself for long texts" })
      .click();

    await expect
      .poll(() => commandArgs(page, "change_reading_window_mode_setting"))
      .toEqual([{ mode: "auto_long" }]);
  });

  test("on Windows, opening by itself for long texts cannot be chosen", async ({
    page,
  }) => {
    await mockTauri(page);
    await page.addInitScript(() => {
      (window as any).__TAURI_OS_PLUGIN_INTERNALS__.os_type = "windows";
      (window as any).__TAURI_OS_PLUGIN_INTERNALS__.platform = "windows";
    });
    await openGeneral(page);

    await page.locator("#reading-window-mode").click();
    await expect(
      page.getByRole("button", { name: "Open by itself for long texts" }),
    ).toBeDisabled();
    await page
      .getByRole("button", { name: "Keep it open between reads" })
      .click();

    await expect
      .poll(() => commandArgs(page, "change_reading_window_mode_setting"))
      .toEqual([{ mode: "keep_open" }]);
  });
});

test.describe("Word highlight look (mocked Tauri backend)", () => {
  const shotsDir = process.env.READING_SHOTS_DIR;

  test("the style selector sends the chosen style and the preview follows", async ({
    page,
  }) => {
    await mockTauri(page);
    await openGeneral(page);

    const group = page.getByRole("radiogroup", { name: "Highlight style" });
    const underline = group.getByRole("radio", { name: "Underline" });
    const marker = group.getByRole("radio", { name: "Highlighter" });
    await expect(underline).toHaveAttribute("aria-checked", "true");
    const preview = page.locator(".word-highlight-preview .hl-root");
    await expect(preview).toHaveClass(/hl-style-underline/);

    await marker.click();
    await expect
      .poll(() => commandArgs(page, "change_word_highlight_style_setting"))
      .toEqual([{ style: "marker" }]);
    await expect(marker).toHaveAttribute("aria-checked", "true");
    await expect(preview).toHaveClass(/hl-style-marker/);
    await expect(preview.locator(".hl-word")).toHaveCSS(
      "background-color",
      "rgb(255, 214, 10)",
    );
  });

  test("a swatch sends its color, and the arrow keys move through them", async ({
    page,
  }) => {
    await mockTauri(page);
    await openGeneral(page);

    const group = page.getByRole("radiogroup", { name: "Highlight color" });
    await expect(group.getByRole("radio")).toHaveCount(6);
    await expect(group.getByRole("radio", { name: "Yellow" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    // Only the checked swatch is a tab stop.
    await expect(group.locator('[tabindex="0"]')).toHaveCount(1);

    await group.getByRole("radio", { name: "Pink" }).click();
    const preview = page.locator(".word-highlight-preview .hl-word");
    await expect(preview).toHaveCSS(
      "text-decoration-color",
      "rgb(255, 110, 180)",
    );
    await page.keyboard.press("ArrowRight");
    await expect(group.getByRole("radio", { name: "Orange" })).toBeFocused();
    await expect
      .poll(() => commandArgs(page, "change_word_highlight_color_setting"))
      .toEqual([{ color: "pink" }, { color: "orange" }]);
    await expect(preview).toHaveCSS(
      "text-decoration-color",
      "rgb(255, 159, 10)",
    );
  });

  test("the arrow keys keep moving while a choice is still being saved", async ({
    page,
  }) => {
    await mockTauri(page);
    // Every save takes a second to answer.
    await page.addInitScript(() => {
      const internals = (window as any).__TAURI_INTERNALS__;
      const invoke = internals.invoke;
      internals.invoke = async (cmd: string, args: unknown) => {
        if (cmd === "change_word_highlight_color_setting") {
          await new Promise((resolve) => setTimeout(resolve, 1000));
        }
        return invoke(cmd, args);
      };
    });
    await openGeneral(page);

    const group = page.getByRole("radiogroup", { name: "Highlight color" });
    await group.getByRole("radio", { name: "Yellow" }).focus();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowRight");
    await expect(group.getByRole("radio", { name: "Orange" })).toBeFocused();
    await expect(group.getByRole("radio", { name: "Orange" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    await expect
      .poll(() => commandArgs(page, "change_word_highlight_color_setting"))
      .toEqual([{ color: "green" }, { color: "pink" }, { color: "orange" }]);
  });

  test("the preview moves the lit word through the sentence", async ({
    page,
  }) => {
    await mockTauri(page);
    await openGeneral(page);
    const word = page.locator(".word-highlight-preview .hl-word");
    await expect(word).toHaveCount(1);
    const first = await word.textContent();
    await expect(word).not.toHaveText(first ?? "", { timeout: 3000 });
  });

  test("in a right to left layout the right arrow goes to the previous swatch", async ({
    page,
  }) => {
    await mockTauri(page, {
      get_app_settings: { ...defaultSettings, word_highlight_color: "green" },
    });
    await openGeneral(page);
    const group = page.getByRole("radiogroup", { name: "Highlight color" });
    await group.evaluate((el) => el.setAttribute("dir", "rtl"));
    await group.getByRole("radio", { name: "Green" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(group.getByRole("radio", { name: "Yellow" })).toBeFocused();
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    await expect(group.getByRole("radio", { name: "Pink" })).toBeFocused();
    await expect
      .poll(() => commandArgs(page, "change_word_highlight_color_setting"))
      .toEqual([{ color: "yellow" }, { color: "green" }, { color: "pink" }]);
  });

  test("the preview stands still while the window is hidden", async ({
    page,
  }) => {
    await mockTauri(page);
    await openGeneral(page);
    const word = page.locator(".word-highlight-preview .hl-word");
    await expect(word).toHaveCount(1);
    await page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", {
        configurable: true,
        get: () => "hidden",
      });
      document.dispatchEvent(new Event("visibilitychange"));
    });
    const still = await word.textContent();
    await page.waitForTimeout(1500);
    await expect(word).toHaveText(still ?? "");
    await page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", {
        configurable: true,
        get: () => "visible",
      });
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await expect(word).not.toHaveText(still ?? "", { timeout: 3000 });
  });

  test("with word highlighting off, the look cannot be changed", async ({
    page,
  }) => {
    await mockTauri(page, {
      get_app_settings: { ...defaultSettings, word_highlight: false },
    });
    await openGeneral(page);
    for (const name of ["Highlight style", "Highlight color"]) {
      const radios = page.getByRole("radiogroup", { name }).getByRole("radio");
      for (const radio of await radios.all())
        await expect(radio).toBeDisabled();
    }
    await expect(page.locator(".word-highlight-preview .hl-word")).toHaveCount(
      0,
    );
    await expect(
      page.locator(".word-highlight-preview .hl-sentence"),
    ).toHaveCount(1);
  });

  test("screenshots of the settings group", async ({ page }) => {
    test.skip(!shotsDir, "set READING_SHOTS_DIR to save them");
    for (const [name, settings, scheme] of [
      ["settings-underline-yellow-light", {}, "light"],
      [
        "settings-marker-yellow-dark",
        { word_highlight_style: "marker", word_highlight_color: "yellow" },
        "dark",
      ],
      ["settings-word-highlight-off", { word_highlight: false }, "light"],
    ] as const) {
      await page.emulateMedia({ colorScheme: scheme });
      await mockTauri(page, {
        get_app_settings: { ...defaultSettings, ...settings },
      });
      await openGeneral(page);
      const group = page
        .locator("div.space-y-2")
        .filter({ hasText: "Text on screen" })
        .last();
      await group.screenshot({ path: `${shotsDir}/${name}.png` });
    }
  });
});
