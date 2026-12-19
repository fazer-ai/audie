import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { SHORTCUT_IN_USE, shortcutError } from "../../src/lib/shortcutErrors";

const en = JSON.parse(
  readFileSync("src/i18n/locales/en/translation.json", "utf8"),
);
const lookup = (key: string): unknown =>
  key.split(".").reduce<any>((node, part) => node?.[part], en);

describe("shortcut errors", () => {
  test("the marker matches the one the backend sends", () => {
    const rust = readFileSync("src-tauri/src/shortcut/mod.rs", "utf8");
    expect(rust).toContain(
      `pub const SHORTCUT_IN_USE_ERROR: &str = "${SHORTCUT_IN_USE}";`,
    );
  });

  test("a shortcut in use gets its own message", () => {
    const message = shortcutError(new Error(SHORTCUT_IN_USE));
    expect(message.key).toBe("settings.general.shortcut.errors.inUse");
    expect(typeof lookup(message.key)).toBe("string");
  });

  test("any other error is shown as it comes", () => {
    const message = shortcutError(new Error("Invalid shortcut"));
    expect(message.key).toBe("settings.general.shortcut.errors.set");
    expect(message.params.error).toBe("Error: Invalid shortcut");
    expect(typeof lookup(message.key)).toBe("string");
  });
});
