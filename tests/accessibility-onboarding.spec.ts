import { test, expect, type Page } from "@playwright/test";
import { mockTauri, invokeCalls } from "./tauri-mock";

const CHECK = "plugin:macos-permissions|check_accessibility_permission";

const countCalls = async (page: Page, cmd: string) =>
  (await invokeCalls(page)).filter((call) => call.cmd === cmd).length;

const grant = (page: Page) =>
  page.evaluate((cmd) => {
    (window as any).__responses[cmd] = true;
  }, CHECK);

test.describe("Accessibility permission screen on macOS", () => {
  test.beforeEach(async ({ page }) => {
    await page.clock.install();
    await mockTauri(page, { [CHECK]: false }, "macos");
    await page.goto("/");
  });

  test("the click asks for the permission, and the wait keeps a way to System Settings", async ({
    page,
  }) => {
    await page.getByRole("button", { name: "Grant Permission" }).click();
    expect(await countCalls(page, "request_accessibility_access")).toBe(1);

    await expect(page.getByText(/Turn on the switch for/)).toBeVisible();
    await page.getByRole("button", { name: "Open System Settings" }).click();
    expect(await countCalls(page, "open_accessibility_settings")).toBe(1);
    expect(await countCalls(page, "request_accessibility_access")).toBe(1);
  });

  test("asking again is offered only after a while without an answer", async ({
    page,
  }) => {
    await page.getByRole("button", { name: "Grant Permission" }).click();
    await expect(page.getByText(/Turn on the switch for/)).toBeVisible();
    const retry = page.getByRole("button", { name: "Ask again" });
    await page.clock.runFor(10_000);
    await expect(retry).toBeHidden();
    await page.clock.runFor(6_000);
    await retry.click();
    expect(await countCalls(page, "request_accessibility_access")).toBe(2);
    await expect(retry).toBeHidden();
  });

  test("moves on when the switch is turned on, even without the click", async ({
    page,
  }) => {
    await expect(
      page.getByRole("button", { name: "Grant Permission" }),
    ).toBeVisible();
    await grant(page);
    await page.clock.runFor(3_000);
    await expect(page.getByText("Permissions Required")).toBeHidden();
    await expect(page.getByTitle("General")).toBeVisible();
    expect(await countCalls(page, "initialize_shortcuts")).toBeGreaterThan(0);
  });
});
