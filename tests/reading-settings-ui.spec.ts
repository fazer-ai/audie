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
